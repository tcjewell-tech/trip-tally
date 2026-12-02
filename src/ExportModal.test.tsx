import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ExportModal } from "./ExportModal";
import { backend, makeReceipt as receipt, makeReport } from "./test-setup";
import type {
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

const flag = (code: FlagCode, severity: Severity, message: string): ComplianceFlag => ({
  code,
  severity,
  message,
  receipt_id: null,
  line_item_id: null,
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
  // Escape asks the dialog to cancel. While a file is being written, that is refused.
  expect(fireEvent(dialog, new Event("cancel", { cancelable: true }))).toBe(false);

  await act(async () => finish({ folder: EXPORTS, files: [XLSX] }));

  expect(modal.getByText(XLSX)).toBeInTheDocument();
  expect(modal.getByRole("button", { name: "Export DTS Sheet" })).toBeEnabled();
  expect(fireEvent(dialog, new Event("cancel", { cancelable: true }))).toBe(true);
  fireEvent(dialog, new Event("close"));
  expect(onClose).toHaveBeenCalled();
});
