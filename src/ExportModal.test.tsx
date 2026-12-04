import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ExportModal } from "./ExportModal";
import { backend, makeReceipt as receipt, makeReport } from "./test-setup";
import type {
  BundleReport,
  ComplianceFlag,
  ComplianceReport,
  FlagCode,
  ReceiptItem,
  Severity,
} from "./types";

const TRIP_PATH = "X:\\Trips\\Winter Course";
const EXPORTS = `${TRIP_PATH}\\exports`;
const XLSX = `${EXPORTS}\\Winter Course_DTS_Export_2026-12-02.xlsx`;
const CSV = `${EXPORTS}\\Winter Course_DTS_Export_2026-12-02.csv`;
const BUNDLE = `${TRIP_PATH}\\dts-upload`;

/** What Rust answers after a bundle: one hotel receipt copied, nothing to report. */
const bundleReport = (extra: Partial<BundleReport> = {}): BundleReport => ({
  output_dir: BUNDLE,
  bundled_files: [
    {
      source_file: "hotel.pdf",
      bundled_file: "2026-11-14_Lodging_Courtyard_Marriott_189.50.pdf",
      amount_cents: 18950,
      status: "Verified",
    },
  ],
  skipped_missing_file: [],
  unverified_warnings: [],
  other_files: [],
  ...extra,
});

const flag = (code: FlagCode, severity: Severity, message: string): ComplianceFlag => ({
  code,
  severity,
  message,
  receipt_id: null,
  line_item_id: null,
  line_index: null,
});

function renderModal(
  receipts: ReceiptItem[],
  report: ComplianceReport | null = makeReport(),
) {
  render(
    <ExportModal tripPath={TRIP_PATH} receipts={receipts} report={report} onClose={() => {}} />,
  );
  return within(screen.getByRole("dialog", { name: "Export & Bundle" }));
}

afterEach(() => {
  vi.useRealTimers();
  // One test stands in for the browser's scrollIntoView; the rest run without it, as the test DOM does.
  delete (Element.prototype as Partial<Element>).scrollIntoView;
});

test("the pre-flight check counts Verified receipts and lists the flags that are still open", () => {
  const modal = renderModal(
    [
      receipt("hotel.pdf", "Verified"),
      receipt("dinner.jpg", "NeedsReview"),
      receipt("taxi.pdf", "Pending"),
    ],
    makeReport({
      flag_count: 2,
      flags: [
        flag("MISSING_RECEIPT", "Flag", "The file hotel.pdf is missing from this trip's raw folder."),
        flag("OVER_LODGING_CAP", "Warning", "Lodging on 2026-01-13 is $150.00 before tax."),
        flag("COVERED_BY_MIE", "Info", "Meal of $25.00 is covered by the flat M&IE allowance."),
      ],
    }),
  );
  const check = within(modal.getByRole("region", { name: "Pre-Flight Check" }));

  // A count is a figure, and the badge says in words what its color means.
  expect(check.getByText("1 of 3")).toHaveClass("text-figure");
  expect(check.getByText("Not All Verified")).toHaveClass("badge-needs-review");
  expect(check.getByText("Compliance Flags (2)")).toBeInTheDocument();
  expect(check.getByText("Missing Receipt")).toHaveClass("badge-unallowable");
  expect(check.getByText(/hotel\.pdf is missing/)).toBeInTheDocument();
  expect(check.getByText("Over Lodging Cap")).toHaveClass("badge-needs-review");
  expect(check.getByText(/\$150\.00 before tax/)).toBeInTheDocument();
  // An Info note is not an open flag.
  expect(check.queryByText(/covered by the flat M&IE/)).not.toBeInTheDocument();
  // The warnings do not block the export.
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeEnabled();
});

test("the pre-flight check says so when every receipt is Verified and nothing is flagged", () => {
  const modal = renderModal([receipt("hotel.pdf", "Verified"), receipt("taxi.pdf", "Verified")]);
  const check = within(modal.getByRole("region", { name: "Pre-Flight Check" }));

  expect(check.getByText("2 of 2")).toHaveClass("text-figure");
  expect(check.getByText("All Verified")).toHaveClass("badge-verified");
  expect(check.getByText("Compliance Flags (0)")).toBeInTheDocument();
  expect(check.getByText("No compliance flags.")).toBeInTheDocument();
});

test("the pre-flight check says what it cannot show: no receipts yet, or no finished check", () => {
  const modal = renderModal([], null);
  const check = within(modal.getByRole("region", { name: "Pre-Flight Check" }));

  expect(check.getByText(/This trip has no receipts yet/)).toBeInTheDocument();
  expect(check.getByText(/The compliance check has not finished/)).toBeInTheDocument();
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeEnabled();
});

test("Export DTS Sheet sends the format and this PC's date to Rust, then shows where the files went", async () => {
  // 11:30 at night: a date taken from UTC would already say 3 December on a PC west of it.
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 11, 2, 23, 30));
  backend({
    export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX, CSV] },
    open_exports_folder: null,
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  fireEvent.click(modal.getByLabelText("Both"));
  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));

  // The status region is always there, so the wait is for the file path inside it.
  expect(await modal.findByText(XLSX)).toBeInTheDocument();
  const saved = within(modal.getByRole("status"));
  expect(saved.getByText(CSV)).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("export_trip_spreadsheet", {
    tripPath: TRIP_PATH,
    format: "both",
    outputPath: null,
    exportDate: "2026-12-02",
  });

  fireEvent.click(saved.getByRole("button", { name: "Open Exports Folder" }));

  expect(invoke).toHaveBeenCalledWith("open_exports_folder");
});

test("the format starts as Excel and can be switched to CSV", async () => {
  backend({ export_trip_spreadsheet: { folder: EXPORTS, files: [CSV] } });
  const modal = renderModal([]);
  expect(modal.getByLabelText("Excel (.xlsx)")).toBeChecked();

  fireEvent.click(modal.getByLabelText("CSV (.csv)"));
  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));

  expect(await modal.findByText(CSV)).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "export_trip_spreadsheet",
    expect.objectContaining({ format: "csv" }),
  );
});

test("a file that is open in Excel shows Rust's message, and the export can be tried again", async () => {
  const locked =
    "Winter Course_DTS_Export_2026-12-02.xlsx is open in another program, most likely Excel. Close it there, then export again.";
  vi.mocked(invoke).mockRejectedValueOnce({ kind: "Io", message: locked });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);
  const button = modal.getByRole("button", { name: "Export DTS Sheet" });

  fireEvent.click(button);

  expect(await modal.findByRole("alert")).toHaveTextContent(locked);
  expect(modal.getByRole("status")).toBeEmptyDOMElement();
  expect(invoke).toHaveBeenCalledWith(
    "export_trip_spreadsheet",
    expect.objectContaining({ format: "xlsx", outputPath: null }),
  );

  backend({ export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX] } });
  fireEvent.click(button);

  expect(await modal.findByText(XLSX)).toBeInTheDocument();
  expect(modal.queryByRole("alert")).not.toBeInTheDocument();
});

test("Choose Folder… sends the picked folder to Rust, and Use Exports Folder goes back to the trip's own", async () => {
  backend({
    pick_folder: "D:\\Vouchers",
    export_trip_spreadsheet: {
      folder: "D:\\Vouchers",
      files: ["D:\\Vouchers\\Winter Course_DTS_Export_2026-12-02.xlsx"],
    },
  });
  const modal = renderModal([]);
  expect(modal.getByText("The exports folder inside this trip")).toBeInTheDocument();

  fireEvent.click(modal.getByRole("button", { name: "Choose Folder…" }));

  expect(await modal.findByText("D:\\Vouchers")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("pick_folder", {
    title: "Choose where to save the export",
  });

  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));

  const saved = "D:\\Vouchers\\Winter Course_DTS_Export_2026-12-02.xlsx";
  expect(await modal.findByText(saved)).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "export_trip_spreadsheet",
    expect.objectContaining({ outputPath: "D:\\Vouchers" }),
  );

  fireEvent.click(modal.getByRole("button", { name: "Use Exports Folder" }));

  expect(modal.getByText("The exports folder inside this trip")).toBeInTheDocument();
  // The banner described the picked folder, so it goes when the choice changes.
  expect(modal.queryByText(saved)).not.toBeInTheDocument();
});

test("changing the format clears the last result, so an old banner never describes a new choice", async () => {
  backend({ export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX] } });
  const modal = renderModal([]);
  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));
  expect(await modal.findByText(XLSX)).toBeInTheDocument();

  fireEvent.click(modal.getByLabelText("CSV (.csv)"));

  expect(modal.queryByText(XLSX)).not.toBeInTheDocument();
  expect(modal.getByRole("status")).toBeEmptyDOMElement();
});

test("cancelling the folder picker changes nothing, and a picker that fails says why until the next choice", async () => {
  backend({ pick_folder: null });
  const modal = renderModal([]);

  fireEvent.click(modal.getByRole("button", { name: "Choose Folder…" }));

  await waitFor(() => expect(invoke).toHaveBeenCalledWith("pick_folder", expect.anything()));
  expect(modal.getByText("The exports folder inside this trip")).toBeInTheDocument();
  expect(modal.queryByRole("button", { name: "Use Exports Folder" })).not.toBeInTheDocument();

  vi.mocked(invoke).mockRejectedValueOnce({
    kind: "Io",
    message: "The folder picker could not be opened.",
  });
  fireEvent.click(modal.getByRole("button", { name: "Choose Folder…" }));

  expect(await modal.findByRole("alert")).toHaveTextContent("The folder picker could not be opened.");

  fireEvent.click(modal.getByLabelText("Both"));

  expect(modal.queryByRole("alert")).not.toBeInTheDocument();
});

test("while an export is running the button says so, and the window cannot be closed under it", async () => {
  let finish: (value: unknown) => void = () => {};
  vi.mocked(invoke).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const onClose = vi.fn();
  render(
    <ExportModal tripPath={TRIP_PATH} receipts={[]} report={makeReport()} onClose={onClose} />,
  );
  const dialog = screen.getByRole("dialog", { name: "Export & Bundle" });
  const modal = within(dialog);

  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));

  expect(modal.getByRole("button", { name: "Exporting…" })).toBeDisabled();
  expect(modal.getByRole("button", { name: "Close" })).toBeDisabled();
  // A choice changed now would not be the one the files on their way were made with.
  expect(modal.getByRole("button", { name: "Build Receipt Bundle" })).toBeDisabled();
  expect(modal.getByLabelText("CSV (.csv)")).toBeDisabled();
  expect(modal.getByRole("button", { name: "Choose Folder…" })).toBeDisabled();
  expect(modal.getByRole("checkbox", { name: "Include Unverified Receipts" })).toBeDisabled();
  // Escape asks the dialog to cancel. While a file is being written, that is refused.
  expect(fireEvent(dialog, new Event("cancel", { cancelable: true }))).toBe(false);

  await act(async () => finish({ folder: EXPORTS, files: [XLSX] }));

  expect(modal.getByText(XLSX)).toBeInTheDocument();
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeEnabled();
  // A disabled button drops the keyboard focus; it comes back when the job ends.
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toHaveFocus();
  expect(modal.getByLabelText("CSV (.csv)")).toBeEnabled();
  expect(fireEvent(dialog, new Event("cancel", { cancelable: true }))).toBe(true);
  fireEvent(dialog, new Event("close"));
  expect(onClose).toHaveBeenCalled();
});

const STALE = "Receipts changed since this report was built — run again to refresh";

test("a bundle built before the receipts changed says so, and building again clears the notice", async () => {
  backend({ build_receipt_bundle: bundleReport() });
  const hotel = receipt("hotel.pdf", "Verified");
  const modalWith = (receipts: ReceiptItem[]) => (
    <ExportModal tripPath={TRIP_PATH} receipts={receipts} report={makeReport()} onClose={() => {}} />
  );
  const { rerender } = render(modalWith([hotel]));
  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));
  const build = () => fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  // Nothing has been built yet, so nothing can be out of date.
  rerender(modalWith([hotel, receipt("early.pdf", "Pending")]));
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();

  rerender(modalWith([hotel]));
  build();
  await modal.findByText(/bundled and renamed in/);
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();

  // The same receipts sent again are not a change.
  rerender(modalWith([{ ...hotel }]));
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();

  // The folder watcher registers a receipt while the window is open.
  rerender(modalWith([hotel, receipt("from-phone.png", "Pending")]));
  expect(within(modal.getByRole("status")).getByText(STALE)).toBeInTheDocument();
  // The result it describes is still there to read.
  expect(modal.getByText(/bundled and renamed in/)).toBeInTheDocument();

  build();
  await waitFor(() => expect(modal.queryByText(STALE)).not.toBeInTheDocument());
  expect(modal.getByText(/bundled and renamed in/)).toBeInTheDocument();
});

test("a result is marked when the receipts changed while it was being built", async () => {
  let finish: (report: BundleReport) => void = () => {};
  vi.mocked(invoke).mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
  const hotel = receipt("hotel.pdf", "Verified");
  const modalWith = (receipts: ReceiptItem[]) => (
    <ExportModal tripPath={TRIP_PATH} receipts={receipts} report={makeReport()} onClose={() => {}} />
  );
  const { rerender } = render(modalWith([hotel]));
  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  // A receipt arrives while Rust is still copying: the bundle may or may not hold it.
  rerender(modalWith([hotel, receipt("from-phone.png", "Verified")]));
  await act(async () => finish(bundleReport()));

  expect(modal.getByText(/bundled and renamed in/)).toBeInTheDocument();
  expect(modal.getByText(STALE)).toBeInTheDocument();
});

test("a result is marked when Rust's check of the trip changed, though no receipt did", async () => {
  backend({ build_receipt_bundle: bundleReport() });
  const receipts = [receipt("hotel.pdf", "Verified")];
  const modalWith = (report: ComplianceReport) => (
    <ExportModal tripPath={TRIP_PATH} receipts={receipts} report={report} onClose={() => {}} />
  );
  const { rerender } = render(modalWith(makeReport()));
  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));
  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  await modal.findByText(/bundled and renamed in/);

  // The same check sent again is not a change.
  rerender(modalWith(makeReport()));
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();

  // hotel.pdf was deleted from the raw folder: the bundle's lists no longer describe the trip.
  rerender(
    modalWith(
      makeReport({
        flag_count: 1,
        flags: [flag("MISSING_RECEIPT", "Flag", "The file hotel.pdf is missing from this trip's raw folder.")],
      }),
    ),
  );

  expect(modal.getByText(STALE)).toBeInTheDocument();
});

test("an export made before a receipt was verified says the receipts changed", async () => {
  backend({ export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX] } });
  const taxi = receipt("taxi.pdf", "NeedsReview");
  const modalWith = (receipts: ReceiptItem[]) => (
    <ExportModal tripPath={TRIP_PATH} receipts={receipts} report={makeReport()} onClose={() => {}} />
  );
  const { rerender } = render(modalWith([taxi]));
  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));

  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));
  await modal.findByText(XLSX);
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();

  rerender(modalWith([{ ...taxi, status: "Verified" }]));

  expect(modal.getByText(STALE)).toBeInTheDocument();
  // Changing a choice takes the old result down, and the notice with it.
  fireEvent.click(modal.getByLabelText("CSV (.csv)"));
  expect(modal.queryByText(STALE)).not.toBeInTheDocument();
});

test("the pre-flight check names each receipt that is not Verified, with its status in words", () => {
  const modal = renderModal([
    receipt("hotel.pdf", "Verified"),
    receipt("dinner.jpg", "NeedsReview"),
    receipt("taxi.pdf", "Pending"),
  ]);
  const check = within(modal.getByRole("region", { name: "Pre-Flight Check" }));

  const rows = within(check.getByRole("list", { name: "Not Verified" })).getAllByRole("listitem");
  expect(rows).toHaveLength(2);
  expect(rows[0]).toHaveTextContent("dinner.jpg");
  expect(within(rows[0]).getByText("Needs Review")).toHaveClass("badge-needs-review");
  expect(rows[1]).toHaveTextContent("taxi.pdf");
  expect(within(rows[1]).getByText("Pending")).toHaveClass("badge-pending");
  // The bundle is not blocked either: the owner chooses what goes in it.
  expect(modal.getByRole("button", { name: "Build Receipt Bundle" })).toBeEnabled();
});

test("the pre-flight check has no Not Verified list when every receipt is Verified", () => {
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  expect(modal.queryByRole("list", { name: "Not Verified" })).not.toBeInTheDocument();
});

test("Build Receipt Bundle sends the trip to Rust, then shows how many receipts went where", async () => {
  const taxi = {
    source_file: "taxi.pdf",
    bundled_file: "2026-01-12_Transit_City_Cab_12.00.pdf",
    amount_cents: 1200,
    status: "Verified" as const,
  };
  backend({
    build_receipt_bundle: bundleReport({
      bundled_files: [...bundleReport().bundled_files, taxi],
    }),
    open_bundle_folder: null,
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified"), receipt("taxi.pdf", "Verified")]);

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  expect(await modal.findByText(BUNDLE)).toBeInTheDocument();
  const built = within(modal.getByRole("status"));
  // A count is a figure, and the banner says in a glyph and words what its color means.
  expect(built.getByText("2")).toHaveClass("text-figure");
  const banner = built.getByText(/receipts bundled and renamed in/).closest(".banner");
  expect(banner).toHaveClass("banner-success");
  expect(banner).toHaveTextContent("✓");
  // Unverified receipts stay out unless the owner asks for them.
  expect(invoke).toHaveBeenCalledWith("build_receipt_bundle", {
    tripPath: TRIP_PATH,
    includeUnverified: false,
  });

  fireEvent.click(built.getByRole("button", { name: "Open Bundle Folder" }));

  expect(invoke).toHaveBeenCalledWith("open_bundle_folder", { tripPath: TRIP_PATH });
});

test("Include Unverified Receipts starts unticked, is sent to Rust when ticked, and takes the last result down", async () => {
  backend({ build_receipt_bundle: bundleReport() });
  const modal = renderModal([receipt("hotel.pdf", "Verified"), receipt("taxi.pdf", "Pending")]);
  const box = modal.getByRole("checkbox", { name: "Include Unverified Receipts" });
  expect(box).not.toBeChecked();
  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  expect(await modal.findByText(BUNDLE)).toBeInTheDocument();

  fireEvent.click(box);

  // The banner described a bundle of Verified receipts only.
  expect(box).toBeChecked();
  expect(modal.getByRole("status")).toBeEmptyDOMElement();

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  expect(await modal.findByText(BUNDLE)).toBeInTheDocument();
  expect(invoke).toHaveBeenLastCalledWith("build_receipt_bundle", {
    tripPath: TRIP_PATH,
    includeUnverified: true,
  });
});

test("a bundle says in words what was skipped, what to check, and what was already in the folder", async () => {
  backend({
    build_receipt_bundle: bundleReport({
      bundled_files: [],
      skipped_missing_file: [
        { source_file: "hotel.pdf", reason: "That receipt file is missing from the raw folder." },
      ],
      unverified_warnings: [
        {
          source_file: "dinner.jpg",
          status: "NeedsReview",
          message: "Needs Review: left out of the bundle. Verify it, or tick Include Unverified Receipts.",
        },
        {
          source_file: "bar.pdf",
          status: "Verified",
          message: "Alcohol of $18.00 is not reimbursable under the JTR rules.",
        },
      ],
      other_files: ["2026-11-14_Lodging_Old_Name_189.50.pdf"],
    }),
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  const built = within(modal.getByRole("status"));
  // Nothing was copied: the banner is a warning, in a glyph and words as well as color.
  const summary = (await built.findByText(/receipts bundled and renamed in/)).closest(".banner");
  expect(summary).toHaveClass("banner-warning");
  expect(summary).toHaveTextContent("⚠");
  expect(within(summary as HTMLElement).getByText("0")).toHaveClass("text-figure");

  const skipped = within(built.getByRole("list", { name: "Skipped: No File to Copy" }));
  expect(skipped.getByRole("listitem")).toHaveTextContent(
    "hotel.pdf: That receipt file is missing from the raw folder.",
  );
  const toCheck = within(built.getByRole("list", { name: "Check Before You Upload" }));
  const warnings = toCheck.getAllByRole("listitem");
  expect(warnings).toHaveLength(2);
  expect(warnings[0]).toHaveTextContent("dinner.jpg: Needs Review: left out of the bundle.");
  expect(warnings[1]).toHaveTextContent("bar.pdf: Alcohol of $18.00 is not reimbursable");
  const others = within(built.getByRole("list", { name: "Already in the Folder" }));
  expect(others.getByRole("listitem")).toHaveTextContent("2026-11-14_Lodging_Old_Name_189.50.pdf");
  expect(built.getByText(/not part of this bundle/)).toBeInTheDocument();
  // Each heading carries its count as a figure.
  for (const heading of ["Skipped: No File to Copy", "Check Before You Upload", "Already in the Folder"]) {
    const count = built.getByText(new RegExp(`^${heading}`)).querySelector(".text-figure");
    expect(count).toHaveTextContent(heading === "Check Before You Upload" ? "2" : "1");
  }
});

test("a bundle that fails shows Rust's message, and it can be tried again", async () => {
  const locked =
    "hotel.pdf could not be copied into the dts-upload folder: the file is in use. 1 receipt was copied before it.";
  vi.mocked(invoke).mockRejectedValueOnce({ kind: "Io", message: locked });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);
  const button = modal.getByRole("button", { name: "Build Receipt Bundle" });

  fireEvent.click(button);

  expect(await modal.findByRole("alert")).toHaveTextContent(locked);
  expect(modal.getByRole("alert")).toHaveClass("banner-danger");
  expect(modal.getByRole("status")).toBeEmptyDOMElement();

  backend({ build_receipt_bundle: bundleReport(), open_bundle_folder: null });
  // The message says a receipt is already in the folder, so the folder can be opened from here.
  fireEvent.click(
    within(modal.getByRole("alert")).getByRole("button", { name: "Open Bundle Folder" }),
  );
  expect(invoke).toHaveBeenCalledWith("open_bundle_folder", { tripPath: TRIP_PATH });
  fireEvent.click(button);

  expect(await modal.findByText(BUNDLE)).toBeInTheDocument();
  expect(modal.queryByRole("alert")).not.toBeInTheDocument();
});

test("while a bundle is being built the button says so, and nothing else can be started or closed", async () => {
  let finish: (value: unknown) => void = () => {};
  vi.mocked(invoke).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  render(
    <ExportModal tripPath={TRIP_PATH} receipts={[]} report={makeReport()} onClose={() => {}} />,
  );
  const dialog = screen.getByRole("dialog", { name: "Export & Bundle" });
  const modal = within(dialog);

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  expect(modal.getByRole("button", { name: "Bundling…" })).toBeDisabled();
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeDisabled();
  expect(modal.getByRole("button", { name: "Close" })).toBeDisabled();
  expect(modal.getByRole("checkbox", { name: "Include Unverified Receipts" })).toBeDisabled();
  expect(modal.getByLabelText("CSV (.csv)")).toBeDisabled();
  expect(modal.getByRole("button", { name: "Choose Folder…" })).toBeDisabled();
  // Escape must not close the window while Rust is still copying files.
  expect(fireEvent(dialog, new Event("cancel", { cancelable: true }))).toBe(false);

  await act(async () => finish(bundleReport()));

  expect(modal.getByText(BUNDLE)).toBeInTheDocument();
  expect(modal.getByRole("button", { name: "Build Receipt Bundle" })).toBeEnabled();
  expect(modal.getByRole("button", { name: "Build Receipt Bundle" })).toHaveFocus();
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeEnabled();
});

test.each([
  { job: "export", button: "Export DTS Sheet", label: "Exporting…", result: { folder: EXPORTS, files: [XLSX] }, shown: XLSX },
  { job: "bundle", button: "Build Receipt Bundle", label: "Bundling…", result: bundleReport(), shown: BUNDLE },
])(
  "a running $job is announced to a screen reader, then its result takes the label's place",
  async ({ button, label, result, shown }) => {
    let finish: (value: unknown) => void = () => {};
    vi.mocked(invoke).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const modal = renderModal([receipt("hotel.pdf", "Verified")]);

    fireEvent.click(modal.getByRole("button", { name: button }));

    // The pressed button is disabled while it works, so its new label is not read out.
    // The status region is: a screen reader announces what appears inside it.
    expect(modal.getByRole("status")).toHaveTextContent(label);

    await act(async () => finish(result));

    expect(modal.getByRole("status")).toHaveTextContent(shown);
    expect(modal.getByRole("status")).not.toHaveTextContent(label);
  },
);

test("a finished job's result is scrolled into view, once, and opening the window scrolls nothing", async () => {
  // The test DOM has no scrollIntoView, so this stands in for the browser's.
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  backend({ build_receipt_bundle: bundleReport() });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  expect(scroll).not.toHaveBeenCalled();

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  await modal.findByText(BUNDLE);

  // The window's body scrolls, so a result would otherwise land below what is in view.
  expect(scroll.mock.contexts).toHaveLength(1);
  expect(scroll.mock.contexts[0]).toHaveTextContent(BUNDLE);
});

test("with both results on screen, the job that just finished scrolls its own result into view", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  backend({
    export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX] },
    build_receipt_bundle: bundleReport(),
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);
  const exportButton = modal.getByRole("button", { name: "Export DTS Sheet" });
  const bundleButton = modal.getByRole("button", { name: "Build Receipt Bundle" });

  fireEvent.click(exportButton);
  await modal.findByText(XLSX);
  fireEvent.click(bundleButton);
  await modal.findByText(BUNDLE);
  fireEvent.click(exportButton);
  await waitFor(() => expect(scroll).toHaveBeenCalledTimes(3));

  // Each scroll lands on the result of the job that just ended, never the other one.
  const [first, second, third] = scroll.mock.contexts as Element[];
  expect(first).toHaveTextContent(XLSX);
  expect(first).not.toHaveTextContent(BUNDLE);
  expect(second).toHaveTextContent(BUNDLE);
  expect(second).not.toHaveTextContent(XLSX);
  expect(third).toHaveTextContent(XLSX);
  // Focus goes back to the button that was pressed.
  expect(exportButton).toHaveFocus();
});

test("a failed job scrolls its own error into view", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  const failed = "the disk is full.";
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "build_receipt_bundle") throw { kind: "Io", message: failed };
    throw new Error(`unexpected command ${command}`);
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  await modal.findByText(failed);

  expect(scroll.mock.contexts).toHaveLength(1);
  expect(scroll.mock.contexts[0]).toHaveTextContent(failed);
});

test("an export and a bundle each keep their own result on screen", async () => {
  backend({
    export_trip_spreadsheet: { folder: EXPORTS, files: [XLSX] },
    build_receipt_bundle: bundleReport(),
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));
  expect(await modal.findByText(XLSX)).toBeInTheDocument();
  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));

  expect(await modal.findByText(BUNDLE)).toBeInTheDocument();
  expect(modal.getByText(XLSX)).toBeInTheDocument();

  // A new format is a new export; the bundle it has nothing to do with stays.
  fireEvent.click(modal.getByLabelText("CSV (.csv)"));

  expect(modal.queryByText(XLSX)).not.toBeInTheDocument();
  expect(modal.getByText(BUNDLE)).toBeInTheDocument();
});

test("each job keeps its own error: a choice that belongs to the other job does not take it down", async () => {
  const bundleFailed =
    "hotel.pdf could not be copied into the dts-upload folder: the disk is full. 2 receipts were bundled before it.";
  const exportFailed =
    "Winter Course_DTS_Export_2026-12-02.csv is open in another program, most likely Excel. Close it there, then export again.";
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "build_receipt_bundle") throw { kind: "Io", message: bundleFailed };
    if (command === "export_trip_spreadsheet") throw { kind: "Io", message: exportFailed };
    throw new Error(`unexpected command ${command}`);
  });
  const modal = renderModal([receipt("hotel.pdf", "Verified")]);

  fireEvent.click(modal.getByRole("button", { name: "Build Receipt Bundle" }));
  expect(await modal.findByText(bundleFailed)).toBeInTheDocument();
  fireEvent.click(modal.getByLabelText("CSV (.csv)"));

  // The format has nothing to do with the bundle that was left part built.
  expect(modal.getByText(bundleFailed)).toBeInTheDocument();

  fireEvent.click(modal.getByRole("button", { name: "Export DTS Sheet" }));
  expect(await modal.findByText(exportFailed)).toBeInTheDocument();
  expect(modal.getByText(bundleFailed)).toBeInTheDocument();
  fireEvent.click(modal.getByRole("checkbox", { name: "Include Unverified Receipts" }));

  // The tick box is the bundle's choice: its message goes, the export's stays.
  expect(modal.queryByText(bundleFailed)).not.toBeInTheDocument();
  expect(modal.getByText(exportFailed)).toBeInTheDocument();
});
