import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { TripDashboard } from "./TripDashboard";
import { FlagsPanel } from "./Compliance";
import { backend, makeReceipt as receipt, makeReport } from "./test-setup";
import type {
  ComplianceFlag,
  FlagCode,
  LineItem,
  LoadedTrip,
  ReceiptItem,
  Severity,
} from "./types";

const loadedTrip = (receipts: ReceiptItem[]): LoadedTrip => ({
  trip_path: "X:\\Trips\\Winter Course",
  last_modified_ms: 1,
  trip: {
    id: "trip-1",
    name: "Winter Course",
    start_date: "2026-01-12",
    end_date: "2026-01-16",
    location: "Test City",
    ruleset: "FTR",
    lodging_cap_cents: 10000,
    mie_cap_cents: 5000,
    default_payment_method: "GTCC",
    receipts,
  },
});

/** Fires a backend event at the handler the dashboard registered for it. */
function emit(event: string, payload: unknown) {
  const call = vi.mocked(listen).mock.calls.find(([name]) => name === event);
  act(() => call![1]({ event, id: 0, payload }));
}

function renderDashboard(receipts: ReceiptItem[]) {
  const initial = loadedTrip(receipts);
  render(<TripDashboard initial={initial} onBack={() => {}} />);
  return initial;
}

/** Calls of one backend command; the dashboard also runs its compliance check. */
const callsOf = (command: string) =>
  vi.mocked(invoke).mock.calls.filter(([name]) => name === command);

const line = (id: string, extra: Partial<LineItem> = {}): LineItem => ({
  id,
  date: "2026-01-12",
  category: "Lodging",
  description: "Room",
  base_cents: 11000,
  tax_cents: 0,
  total_cents: 11000,
  payment_method: "GTCC",
  notes: null,
  ...extra,
});

const flag = (
  code: FlagCode,
  severity: Severity,
  message: string,
  receipt_id: string | null = null,
  line_item_id: string | null = null,
  line_index: number | null = null,
): ComplianceFlag => ({ code, severity, message, receipt_id, line_item_id, line_index });

test("Receipt Queue groups receipts by status, each with a worded badge", () => {
  renderDashboard([
    receipt("taxi.pdf", "Pending"),
    receipt("hotel.pdf", "Parsing"),
    receipt("dinner.jpg", "NeedsReview"),
    receipt("fuel.png", "Verified"),
    receipt("parking.heic", "Pending"),
  ]);
  const queue = within(screen.getByRole("complementary", { name: "Receipt Queue" }));

  expect(queue.getByText("Drop receipts here or sync via Drive folder")).toBeInTheDocument();
  for (const heading of ["Pending (2)", "Parsing (1)", "Needs Review (1)", "Verified (1)"]) {
    expect(queue.getByRole("heading", { name: heading })).toBeInTheDocument();
  }
  expect(queue.getByRole("button", { name: /dinner\.jpg/ })).toHaveTextContent("Needs Review");
  expect(queue.getByRole("button", { name: /fuel\.png/ })).toHaveTextContent("Verified");
  expect(screen.getByRole("status")).toHaveTextContent("In sync");
  expect(screen.getByText("FTR")).toBeInTheDocument();

  backend({ read_receipt_bytes: new ArrayBuffer(4) });
  fireEvent.click(queue.getByRole("button", { name: /dinner\.jpg/ }));

  // The receipt opens beside its line items.
  const viewer = within(screen.getByRole("region", { name: "Receipt Viewer" }));
  expect(viewer.getByRole("heading", { name: "dinner.jpg" })).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Itemized Line-Item Editor" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("read_receipt_bytes", {
    tripPath: "X:\\Trips\\Winter Course",
    relativePath: "raw/dinner.jpg",
  });
});

test("Receipt Queue says so when the trip has no receipts", () => {
  renderDashboard([]);

  expect(screen.getByText("No receipts yet.")).toBeInTheDocument();
  expect(screen.getByText("Select a receipt to see it beside its line items.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Parse All Pending" })).toBeDisabled();
});

test("a receipt the folder watcher found appears in the queue", () => {
  renderDashboard([]);

  emit("trip-updated", loadedTrip([receipt("from-phone.png", "Pending")]));

  expect(screen.getByRole("button", { name: /from-phone\.png/ })).toBeInTheDocument();
});

test("Sync Conflict banner offers both choices and Reload Latest clears it", async () => {
  backend({ reload_trip: loadedTrip([receipt("other-pc.pdf", "Pending")]) });
  renderDashboard([]);

  emit("trip-sync-conflict", { kind: "SyncConflict", expected_ms: 1, found_ms: 2 });

  const banner = within(screen.getByRole("alert"));
  expect(banner.getByText(/changed outside this window/)).toBeInTheDocument();
  expect(banner.getByRole("button", { name: "Keep Mine & Save Backup" })).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("Sync conflict");

  fireEvent.click(banner.getByRole("button", { name: "Reload Latest" }));

  expect(await screen.findByRole("button", { name: /other-pc\.pdf/ })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("reload_trip");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

test("Keep Mine & Save Backup sends this window's trip and names the backup file", async () => {
  const initial = loadedTrip([receipt("mine.pdf", "Pending")]);
  backend({
    force_save_trip_with_backup: { loaded: initial, backup_file: "trip.backup-99.json" },
  });
  render(<TripDashboard initial={initial} onBack={() => {}} />);
  emit("trip-sync-conflict", { kind: "SyncConflict", expected_ms: 1, found_ms: 2 });

  fireEvent.click(screen.getByRole("button", { name: "Keep Mine & Save Backup" }));

  expect(await screen.findByText(/trip\.backup-99\.json/)).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("force_save_trip_with_backup", { trip: initial.trip });
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

test("dropped files go to Rust, and a conflict it reports raises the banner", async () => {
  const initial = renderDashboard([]);
  const drop = vi.mocked(getCurrentWebview().onDragDropEvent).mock.calls[0][0];
  const dropFiles = (paths: string[]) =>
    act(() =>
      drop({
        event: "tauri://drag-drop",
        id: 0,
        payload: { type: "drop", paths, position: { x: 0, y: 0 } as never },
      }),
    );

  backend({
    ingest_receipt_files: {
      loaded: loadedTrip([receipt("taxi.pdf", "Pending")]),
      ignored: ["notes.txt"],
    },
  });
  dropFiles(["C:\\in\\taxi.pdf", "C:\\in\\notes.txt"]);

  expect(await screen.findByRole("button", { name: /taxi\.pdf/ })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("ingest_receipt_files", {
    tripPath: initial.trip_path,
    sourcePaths: ["C:\\in\\taxi.pdf", "C:\\in\\notes.txt"],
  });
  expect(screen.getByText(/Ignored notes\.txt/)).toBeInTheDocument();

  vi.mocked(invoke).mockRejectedValue({ kind: "SyncConflict", expected_ms: 1, found_ms: 2 });
  dropFiles(["C:\\in\\hotel.pdf"]);

  expect(await screen.findByRole("alert")).toHaveTextContent("changed outside this window");
});

test("Parse All Pending sends the pending receipts to Rust one at a time", async () => {
  const initial = renderDashboard([
    receipt("taxi.pdf", "Pending"),
    receipt("done.pdf", "Verified"),
    receipt("hotel.pdf", "Pending"),
  ]);
  const release: (() => void)[] = [];
  vi.mocked(invoke).mockImplementation(
    () => new Promise((resolve) => release.push(() => resolve(initial))),
  );

  fireEvent.click(screen.getByRole("button", { name: "Parse All Pending" }));

  // The second receipt waits for the first to finish.
  expect(await screen.findByText(/Parsing receipt 1 of 2/)).toBeInTheDocument();
  expect(callsOf("extract_receipt")).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Parse All Pending" })).toBeDisabled();
  act(() => release[0]());
  expect(await screen.findByText(/Parsing receipt 2 of 2/)).toBeInTheDocument();
  act(() => release[1]());

  await waitFor(() => expect(screen.queryByText(/Parsing receipt/)).not.toBeInTheDocument());
  expect(callsOf("extract_receipt")).toEqual([
    ["extract_receipt", { tripPath: initial.trip_path, receiptId: "r-taxi.pdf" }],
    ["extract_receipt", { tripPath: initial.trip_path, receiptId: "r-hotel.pdf" }],
  ]);
});

test("a missing API key stops the run and says what to do", async () => {
  renderDashboard([receipt("taxi.pdf", "Pending"), receipt("hotel.pdf", "Pending")]);
  vi.mocked(invoke).mockRejectedValue({
    kind: "MissingApiKey",
    message: "No Anthropic API key was found. Copy .env.example to .env.",
  });

  fireEvent.click(screen.getByRole("button", { name: "Parse All Pending" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("No Anthropic API key was found");
  expect(callsOf("extract_receipt")).toHaveLength(1);
  expect(screen.queryByText(/Parsing receipt/)).not.toBeInTheDocument();
});

test("the summary bar shows the split, the M&IE allowance and the flag count in tabular figures", async () => {
  backend({
    evaluate_trip_compliance: makeReport({
      flag_count: 2,
      split: {
        total_claimed_cents: 18932,
        total_reimbursable_cents: 14433,
        total_non_reimbursable_cents: 4499,
        gtcc_reimbursement_cents: 12433,
        personal_reimbursement_cents: 2000,
        expected_mie_allowance_cents: 22500,
      },
    }),
  });
  const initial = renderDashboard([]);

  const summary = within(screen.getByRole("region", { name: "Trip Summary" }));
  for (const [label, figure] of [
    ["Reimbursable", "$144.33"],
    ["GTCC Split", "$124.33"],
    ["Personal Split", "$20.00"],
    ["M&IE Allowance", "$225.00"],
    ["Compliance Flags", "⚠ 2"],
  ]) {
    const value = await summary.findByText(figure);
    expect(value).toHaveClass("text-figure-lg");
    expect(summary.getByText(label).parentElement).toContainElement(value);
  }
  expect(invoke).toHaveBeenCalledWith("evaluate_trip_compliance", {
    tripPath: initial.trip_path,
  });
});

test("the two splits share a bar drawn to the exact ratio of Rust's two amounts", async () => {
  backend({
    evaluate_trip_compliance: makeReport({
      split: {
        ...makeReport().split,
        gtcc_reimbursement_cents: 30000,
        personal_reimbursement_cents: 10000,
      },
    }),
  });
  renderDashboard([]);
  const summary = screen.getByRole("region", { name: "Trip Summary" });

  await within(summary).findByText("$300.00");
  // The figures above it say the amounts; the bar only repeats them as a picture.
  const bar = summary.querySelector(".split-bar")!;
  expect(bar).toHaveAttribute("aria-hidden", "true");
  expect([...bar.children].map((part) => (part as HTMLElement).style.flexGrow)).toEqual([
    "30000",
    "10000",
  ]);
});

test("the summary bar draws no split bar while there is nothing to split", async () => {
  renderDashboard([]);
  const summary = screen.getByRole("region", { name: "Trip Summary" });

  await within(summary).findByText("✓ 0");
  expect(summary.querySelector(".split-bar")).not.toBeInTheDocument();
});

test("the Compliance Flags panel words each flag, and Go to Receipt opens that receipt", async () => {
  const hotel = receipt("hotel.pdf", "Verified", {
    line_items: [line("room", { base_cents: 13000, total_cents: 13000 })],
  });
  const taxi = receipt("taxi.pdf", "Pending");
  backend({
    read_receipt_bytes: new ArrayBuffer(4),
    evaluate_trip_compliance: makeReport({
      flag_count: 2,
      flags: [
        flag("MISSING_RECEIPT", "Flag", "The file taxi.pdf is missing from this trip's raw folder.", taxi.id),
        flag(
          "OVER_LODGING_CAP",
          "Warning",
          "Lodging on 2026-01-12 is $130.00 before tax, $30.00 over the $100.00 Daily Lodging Cap.",
          hotel.id,
          "room",
        ),
        flag("UNVERIFIED_RECEIPTS", "Info", "1 of 2 receipts are not Verified yet."),
      ],
    }),
  });
  renderDashboard([hotel, taxi]);

  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  const rows = panel.getAllByRole("listitem");
  expect(rows).toHaveLength(3);
  // The heading's count is the summary bar's count; Info notes are named apart.
  expect(panel.getByText("Compliance Flags (2), 1 note")).toBeInTheDocument();
  // Each severity has its own color, glyph and words (DESIGN.md section 5).
  expect(within(rows[0]).getByText("Missing Receipt")).toHaveClass("badge-unallowable");
  expect(rows[0]).toHaveTextContent("✕");
  expect(within(rows[1]).getByText("Over Lodging Cap")).toHaveClass("badge-needs-review");
  expect(rows[1]).toHaveTextContent("⚠");
  expect(rows[1]).toHaveTextContent("$30.00 over the $100.00 Daily Lodging Cap.");
  expect(within(rows[2]).getByText("Receipts Not Verified")).toHaveClass("badge-pending");
  // A note about the whole trip has no receipt to jump to.
  expect(within(rows[2]).queryByRole("button")).not.toBeInTheDocument();

  fireEvent.click(within(rows[1]).getByRole("button", { name: "Go to Receipt" }));

  const viewer = within(screen.getByRole("region", { name: "Receipt Viewer" }));
  expect(viewer.getByRole("heading", { name: "hotel.pdf" })).toBeInTheDocument();
});

test("a long Compliance Flags list shows three whole rows, says how many more, and expands", async () => {
  const taxi = receipt("taxi.pdf", "Pending");
  const flags = [1, 2, 3, 4, 5].map((n) =>
    flag("MISSING_RECEIPT", "Flag", `The file taxi-${n}.pdf is missing.`, taxi.id),
  );
  backend({ evaluate_trip_compliance: makeReport({ flag_count: 5, flags }) });
  renderDashboard([taxi]);

  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  // Whole rows only: the hidden ones are named, never cut off mid-row in a box.
  expect(panel.getAllByRole("listitem")).toHaveLength(3);
  expect(panel.getByText("Showing 3 of 5 rows.")).toBeInTheDocument();
  const toggle = panel.getByRole("button", { name: "Expand All" });
  expect(toggle).toHaveAttribute("aria-expanded", "false");

  fireEvent.click(toggle);

  expect(panel.getAllByRole("listitem")).toHaveLength(5);
  expect(panel.getByText("Showing all 5 rows.")).toBeInTheDocument();
  expect(panel.getByRole("button", { name: "Collapse" })).toHaveAttribute("aria-expanded", "true");

  fireEvent.click(panel.getByRole("button", { name: "Collapse" }));

  expect(panel.getAllByRole("listitem")).toHaveLength(3);
});

test("a list that shrinks to three rows while expanded starts short when it grows again", () => {
  const rows = (count: number) =>
    Array.from({ length: count }, (_, n) => flag("MISSING_RECEIPT", "Flag", `taxi-${n}.pdf is missing.`, "r"));
  const panel = (count: number) => (
    <FlagsPanel flags={rows(count)} flagCount={count} onGoToReceipt={() => {}} onOverride={() => {}} onMemo={() => {}} />
  );
  const { rerender } = render(panel(5));
  fireEvent.click(screen.getByRole("button", { name: "Expand All" }));
  expect(screen.getAllByRole("listitem")).toHaveLength(5);

  rerender(panel(3));
  rerender(panel(5));

  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(screen.getByRole("button", { name: "Expand All" })).toHaveAttribute(
    "aria-controls",
    screen.getByRole("list").id,
  );
});

test("a short Compliance Flags list has no Expand All", async () => {
  const taxi = receipt("taxi.pdf", "Pending");
  backend({
    evaluate_trip_compliance: makeReport({
      flag_count: 3,
      flags: [1, 2, 3].map((n) => flag("MISSING_RECEIPT", "Flag", `taxi-${n}.pdf is missing.`, taxi.id)),
    }),
  });
  renderDashboard([taxi]);

  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  expect(panel.getAllByRole("listitem")).toHaveLength(3);
  expect(panel.queryByRole("button", { name: "Expand All" })).not.toBeInTheDocument();
  expect(panel.queryByText(/^Showing/)).not.toBeInTheDocument();
});

test("the Compliance Flags panel says so when there is nothing to check", async () => {
  renderDashboard([]);

  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  expect(panel.getByText("No compliance flags.")).toBeInTheDocument();
  expect(panel.getByText("Compliance Flags (0)")).toBeInTheDocument();
  const summary = within(screen.getByRole("region", { name: "Trip Summary" }));
  expect(summary.getByText("✓ 0")).toBeInTheDocument();
});

test("switching the ruleset saves it and checks the trip again", async () => {
  const initial = loadedTrip([]);
  const asJtr: LoadedTrip = {
    ...initial,
    last_modified_ms: 2,
    trip: { ...initial.trip, ruleset: "JTR" },
  };
  const report = (reimbursable: number) =>
    makeReport({ split: { ...makeReport().split, total_reimbursable_cents: reimbursable } });
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "update_trip_setup") return asJtr;
    if (command === "evaluate_trip_compliance")
      return report(callsOf("evaluate_trip_compliance").length === 1 ? 10000 : 5000);
    throw new Error(`unexpected command ${command}`);
  });
  render(<TripDashboard initial={initial} onBack={() => {}} />);
  const ruleset = within(screen.getByRole("group", { name: "Ruleset" }));

  expect(await screen.findByText("$100.00")).toBeInTheDocument();
  expect(ruleset.getByRole("button", { name: "FTR" })).toHaveAttribute("aria-pressed", "true");

  fireEvent.click(ruleset.getByRole("button", { name: "JTR" }));

  // The numbers on screen are the second check's, made under the new ruleset.
  expect(await screen.findByText("$50.00")).toBeInTheDocument();
  expect(ruleset.getByRole("button", { name: "JTR" })).toHaveAttribute("aria-pressed", "true");
  expect(ruleset.getByRole("button", { name: "FTR" })).toHaveAttribute("aria-pressed", "false");
  expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
    tripPath: initial.trip_path,
    tripConfig: {
      name: "Winter Course",
      start_date: "2026-01-12",
      end_date: "2026-01-16",
      location: "Test City",
      ruleset: "JTR",
      lodging_cap_cents: 10000,
      lodging_caps_by_month: {},
      mie_cap_cents: 5000,
      default_payment_method: "GTCC",
    },
  });
  expect(callsOf("evaluate_trip_compliance")).toHaveLength(2);
});

test("switching the ruleset sends the trip's monthly lodging caps back unchanged", async () => {
  const base = loadedTrip([]);
  const caps = { "2027-02": 18800, "2027-03": 25800 };
  const initial: LoadedTrip = { ...base, trip: { ...base.trip, lodging_caps_by_month: caps } };
  backend({ update_trip_setup: { ...initial, trip: { ...initial.trip, ruleset: "JTR" } } });
  render(<TripDashboard initial={initial} onBack={() => {}} />);

  fireEvent.click(screen.getByRole("button", { name: "JTR" }));

  // A save that left them out would put every night back on the one cap.
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
      tripPath: initial.trip_path,
      tripConfig: expect.objectContaining({ ruleset: "JTR", lodging_caps_by_month: caps }),
    }),
  );
});

test("Trip Settings on the dashboard saves new caps and shows the saved trip", async () => {
  const initial = loadedTrip([]);
  const saved: LoadedTrip = {
    ...initial,
    last_modified_ms: 2,
    trip: { ...initial.trip, name: "Winter Course II", lodging_cap_cents: 15000, mie_cap_cents: 6025 },
  };
  backend({ update_trip_setup: saved });
  render(<TripDashboard initial={initial} onBack={() => {}} />);

  fireEvent.click(screen.getByRole("button", { name: "Trip Settings" }));
  expect(screen.getByRole("heading", { name: "Trip Settings" })).toBeInTheDocument();
  expect(screen.getByLabelText("Daily Lodging Cap ($)")).toHaveValue(100);
  fireEvent.change(screen.getByLabelText("Trip Name"), { target: { value: "Winter Course II" } });
  fireEvent.change(screen.getByLabelText("Daily Lodging Cap ($)"), { target: { value: "150" } });
  fireEvent.change(screen.getByLabelText("Daily M&IE Cap ($)"), { target: { value: "60.25" } });
  fireEvent.click(screen.getByRole("button", { name: "Save Changes" }));

  expect(await screen.findByRole("heading", { name: "Winter Course II" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Trip Settings" })).not.toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("update_trip_setup", {
    tripPath: initial.trip_path,
    tripConfig: {
      name: "Winter Course II",
      start_date: "2026-01-12",
      end_date: "2026-01-16",
      location: "Test City",
      ruleset: "FTR",
      lodging_cap_cents: 15000,
      lodging_caps_by_month: {},
      mie_cap_cents: 6025,
      default_payment_method: "GTCC",
    },
  });
  // The saved trip is checked again.
  await waitFor(() => expect(callsOf("evaluate_trip_compliance")).toHaveLength(2));
});

test("Allow with Note saves the reason on that line, and Remove Override clears it", async () => {
  const room = line("room");
  const wine = line("wine", {
    category: "Alcohol",
    description: "Wine",
    base_cents: 1450,
    total_cents: 1450,
  });
  const hotel = receipt("hotel.pdf", "Verified", { line_items: [room, wine] });
  const allowed = { ...hotel, line_items: [room, { ...wine, override_note: "Client dinner, approved." }] };
  // What Rust answers: the first check flags the wine, later ones see the override.
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "set_line_override") return loadedTrip([allowed]);
    if (command === "evaluate_trip_compliance")
      return callsOf("evaluate_trip_compliance").length === 1
        ? makeReport({
            flag_count: 1,
            flags: [flag("UNALLOWABLE_CHARGE", "Flag", "Alcohol of $14.50 (Wine) is not reimbursable.", hotel.id, "wine", 1)],
          })
        : makeReport({
            flags: [flag("UNALLOWABLE_ALLOWED", "Info", "Alcohol of $14.50 is counted as reimbursable.", hotel.id, "wine", 1)],
          });
    if (command === "stuck_parses") return [];
    throw new Error(`unexpected command ${command}`);
  });
  const initial = renderDashboard([hotel]);
  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));

  fireEvent.click(panel.getByRole("button", { name: "Allow with Note…" }));
  // A reason is required: an override with no note is not offered.
  expect(panel.getByRole("button", { name: "Save Override" })).toBeDisabled();
  fireEvent.change(panel.getByLabelText("Reason for allowing this charge"), {
    target: { value: " Client dinner, approved. " },
  });
  fireEvent.click(panel.getByRole("button", { name: "Save Override" }));

  fireEvent.click(await panel.findByRole("button", { name: "Remove Override" }));

  // Only the note is sent, for that one line: the rest of the receipt is not rewritten.
  // The line is named by its id and by its place in the receipt, as the flag gave them.
  const target = {
    tripPath: initial.trip_path,
    receiptId: hotel.id,
    lineItemId: "wine",
    lineIndex: 1,
  };
  await waitFor(() => expect(callsOf("set_line_override")).toHaveLength(2));
  expect(callsOf("set_line_override").map(([, args]) => args)).toEqual([
    { ...target, note: "Client dinner, approved." },
    { ...target, note: null },
  ]);
  expect(callsOf("save_receipt_edits")).toHaveLength(0);
});

test("two flagged lines that share an id are told apart by their place in the receipt", async () => {
  // A hand-edited or merged trip.json can repeat a line id.
  const hotel = receipt("hotel.pdf", "Verified", {
    line_items: [line("dup", { category: "Alcohol" }), line("dup", { category: "Valet" })],
  });
  backend({
    evaluate_trip_compliance: makeReport({
      flag_count: 2,
      flags: [
        flag("UNALLOWABLE_CHARGE", "Flag", "Alcohol of $14.50 is not reimbursable.", hotel.id, "dup", 0),
        flag("UNALLOWABLE_CHARGE", "Flag", "Valet of $35.00 is not reimbursable.", hotel.id, "dup", 1),
      ],
    }),
    set_line_override: loadedTrip([hotel]),
  });
  const initial = renderDashboard([hotel]);
  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  const rows = () => panel.getAllByRole("listitem");

  fireEvent.click(within(rows()[1]).getByRole("button", { name: "Allow with Note…" }));

  // One reason box, on the row that was pressed; its twin still offers the button.
  expect(panel.getAllByLabelText("Reason for allowing this charge")).toHaveLength(1);
  expect(within(rows()[0]).getByRole("button", { name: "Allow with Note…" })).toBeInTheDocument();
  fireEvent.change(within(rows()[1]).getByLabelText("Reason for allowing this charge"), {
    target: { value: "Only parking at the hotel." },
  });
  fireEvent.click(panel.getByRole("button", { name: "Save Override" }));

  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("set_line_override", {
      tripPath: initial.trip_path,
      receiptId: hotel.id,
      lineItemId: "dup",
      lineIndex: 1,
      note: "Only parking at the hotel.",
    }),
  );
});

test("a receipt left mid-parse is offered Retry Parse and Reset Stuck Parse", async () => {
  const hotel = receipt("hotel.pdf", "Parsing");
  const done = receipt("done.pdf", "Verified");
  backend({
    // Rust: this receipt says Parsing on disk and no parse is running for it.
    stuck_parses: [hotel.id],
    read_receipt_bytes: new ArrayBuffer(4),
    reset_stuck_parse: loadedTrip([{ ...hotel, status: "Pending" }, done]),
  });
  const initial = renderDashboard([hotel, done]);
  const queue = within(screen.getByRole("complementary", { name: "Receipt Queue" }));

  expect(await queue.findByText(/1 receipt stopped mid-parse/)).toBeInTheDocument();
  // Nothing is Pending, yet the button is live: it parses the stuck receipt again.
  expect(queue.getByRole("button", { name: "Parse All Pending" })).toBeEnabled();

  fireEvent.click(queue.getByRole("button", { name: /hotel\.pdf/ }));
  const editor = within(screen.getByRole("region", { name: "Itemized Line-Item Editor" }));
  expect(editor.getByRole("alert")).toHaveTextContent("stopped before Claude answered");
  expect(editor.getByRole("button", { name: "Retry Parse" })).toBeEnabled();

  fireEvent.click(editor.getByRole("button", { name: "Reset Stuck Parse" }));

  // Rust puts it back; the queue then shows it as Pending and the warning goes.
  expect(await queue.findByRole("heading", { name: "Pending (1)" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("reset_stuck_parse", {
    tripPath: initial.trip_path,
    receiptId: hotel.id,
  });
  expect(queue.queryByText(/stopped mid-parse/)).not.toBeInTheDocument();
  expect(editor.queryByRole("button", { name: "Reset Stuck Parse" })).not.toBeInTheDocument();
});

test("Parse All Pending also parses a stuck receipt, unless it has saved line items", async () => {
  const hotel = receipt("hotel.pdf", "Parsing");
  const taxi = receipt("taxi.pdf", "Pending");
  // A Re-Parse was cut off here: its saved lines are only replaced from the editor, which asks first.
  const car = receipt("car.pdf", "Parsing", { line_items: [line("kept")] });
  const parsed = loadedTrip([
    { ...hotel, status: "NeedsReview" },
    { ...taxi, status: "NeedsReview" },
    car,
  ]);
  backend({ stuck_parses: [hotel.id, car.id], extract_receipt: parsed });
  const initial = renderDashboard([hotel, taxi, car]);
  await screen.findByText(/2 receipts stopped mid-parse/);

  fireEvent.click(screen.getByRole("button", { name: "Parse All Pending" }));

  await waitFor(() => expect(callsOf("extract_receipt")).toHaveLength(2));
  expect(callsOf("extract_receipt").map(([, args]) => args)).toEqual([
    { tripPath: initial.trip_path, receiptId: hotel.id },
    { tripPath: initial.trip_path, receiptId: taxi.id },
  ]);
});

test("Retry Parse takes the recovery banner down while the receipt is read again", async () => {
  const hotel = receipt("hotel.pdf", "Parsing");
  let finish: (loaded: LoadedTrip) => void = () => {};
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "stuck_parses") return [hotel.id];
    if (command === "evaluate_trip_compliance") return makeReport();
    if (command === "read_receipt_bytes") return new ArrayBuffer(4);
    if (command === "extract_receipt") return new Promise((resolve) => (finish = resolve));
    throw new Error(`unexpected command ${command}`);
  });
  renderDashboard([hotel]);
  await screen.findByText(/1 receipt stopped mid-parse/);
  fireEvent.click(screen.getByRole("button", { name: /hotel\.pdf/ }));

  fireEvent.click(screen.getByRole("button", { name: "Retry Parse" }));

  // It is being read now: saying its parse stopped would no longer be true.
  expect(await screen.findByText(/Parsing receipt 1 of 1/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Reset Stuck Parse" })).not.toBeInTheDocument();
  expect(screen.queryByText(/stopped mid-parse/)).not.toBeInTheDocument();
  await act(async () => finish(loadedTrip([{ ...hotel, status: "NeedsReview" }])));
});

test("a note being typed keeps its box when a new flag arrives above it", async () => {
  const hotel = receipt("hotel.pdf", "Verified", { line_items: [line("wine", { category: "Alcohol" })] });
  const wine = flag("UNALLOWABLE_CHARGE", "Flag", "Alcohol of $14.50 is not reimbursable.", hotel.id, "wine", 0);
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "stuck_parses") return [];
    if (command === "evaluate_trip_compliance")
      return callsOf("evaluate_trip_compliance").length === 1
        ? makeReport({ flag_count: 1, flags: [wine] })
        : makeReport({
            flag_count: 2,
            flags: [flag("MISSING_RECEIPT", "Flag", "The file hotel.pdf is missing.", hotel.id), wine],
          });
    throw new Error(`unexpected command ${command}`);
  });
  renderDashboard([hotel]);
  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  fireEvent.click(panel.getByRole("button", { name: "Allow with Note…" }));
  const box = panel.getByLabelText("Reason for allowing this charge");
  fireEvent.change(box, { target: { value: "Client din" } });

  // The owner glances at File Explorer and comes back: Rust reports a flag that sorts first.
  act(() => void window.dispatchEvent(new Event("focus")));
  await panel.findByText("The file hotel.pdf is missing.");

  // The same box, not a new one in its place: the keyboard focus and the typing stay.
  expect(panel.getByLabelText("Reason for allowing this charge")).toBe(box);
  expect(box).toHaveValue("Client din");
});

test("a Parsing receipt that Rust does not report as stuck is not offered recovery", async () => {
  backend({ stuck_parses: [], read_receipt_bytes: new ArrayBuffer(4) });
  renderDashboard([receipt("hotel.pdf", "Parsing")]);
  await screen.findByText("✓ 0");

  fireEvent.click(screen.getByRole("button", { name: /hotel\.pdf/ }));

  expect(screen.queryByText(/stopped mid-parse/)).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Reset Stuck Parse" })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Parse All Pending" })).toBeDisabled();
});

test("a reading kept after a sync conflict raises the banner and shows Rust's message", async () => {
  renderDashboard([receipt("taxi.pdf", "Pending")]);
  vi.mocked(invoke).mockRejectedValue({
    kind: "ParseKept",
    message: "The reading is kept until you close TripTally.",
    expected_ms: 1,
    found_ms: 2,
  });

  fireEvent.click(screen.getByRole("button", { name: "Parse All Pending" }));

  expect(await screen.findByText("The reading is kept until you close TripTally.")).toBeInTheDocument();
  // It is a sync conflict too: the same two choices are offered.
  expect(screen.getByRole("button", { name: "Reload Latest" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Keep Mine & Save Backup" })).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("Sync conflict");
});

test("coming back to the window, or a change from the watcher, checks the receipt files again", async () => {
  const taxi = receipt("taxi.pdf", "Verified");
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "stuck_parses") return [];
    if (command === "evaluate_trip_compliance")
      return callsOf("evaluate_trip_compliance").length === 1
        ? makeReport()
        : makeReport({
            flag_count: 1,
            flags: [flag("MISSING_RECEIPT", "Flag", "The file taxi.pdf is missing.", taxi.id)],
          });
    throw new Error(`unexpected command ${command}`);
  });
  renderDashboard([taxi]);
  await screen.findByText("✓ 0");

  // The owner deleted taxi.pdf in File Explorer, then clicked back into TripTally.
  act(() => void window.dispatchEvent(new Event("focus")));

  // The flag is Rust's: the window only asked again.
  expect(await screen.findByText("⚠ 1")).toBeInTheDocument();
  expect(screen.getByText("The file taxi.pdf is missing.")).toBeInTheDocument();
  expect(callsOf("evaluate_trip_compliance")).toHaveLength(2);

  emit("trip-updated", loadedTrip([taxi, receipt("from-phone.png", "Pending")]));

  await waitFor(() => expect(callsOf("evaluate_trip_compliance")).toHaveLength(3));
});

test("a check that fails clears the totals instead of leaving old ones on screen", async () => {
  const initial = loadedTrip([]);
  const asJtr: LoadedTrip = {
    ...initial,
    last_modified_ms: 2,
    trip: { ...initial.trip, ruleset: "JTR" },
  };
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "update_trip_setup") return asJtr;
    if (command === "evaluate_trip_compliance") {
      if (callsOf("evaluate_trip_compliance").length > 1)
        throw { kind: "Io", message: "trip.json could not be read." };
      return makeReport({ split: { ...makeReport().split, total_reimbursable_cents: 10000 } });
    }
    throw new Error(`unexpected command ${command}`);
  });
  render(<TripDashboard initial={initial} onBack={() => {}} />);
  expect(await screen.findByText("$100.00")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "JTR" }));

  expect(await screen.findByRole("alert")).toHaveTextContent("trip.json could not be read.");
  // $100.00 was worked out under FTR; it must not sit beside a JTR trip.
  expect(screen.queryByText("$100.00")).not.toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Compliance Flags" })).not.toBeInTheDocument();
});

test("a missing receipt has a Missing receipt memo tick box, and ticking it tells Rust", async () => {
  const taxi = receipt("taxi.pdf", "Verified");
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "set_missing_receipt_memo")
      return loadedTrip([{ ...taxi, missing_receipt_memo: true }]);
    if (command === "evaluate_trip_compliance")
      return callsOf("evaluate_trip_compliance").length === 1
        ? makeReport({
            flag_count: 1,
            flags: [flag("MISSING_RECEIPT", "Flag", "The file taxi.pdf is missing.", taxi.id)],
          })
        : makeReport({
            flags: [flag("MISSING_RECEIPT_MEMO", "Info", "Write the memo for taxi.pdf.", taxi.id)],
          });
    throw new Error(`unexpected command ${command}`);
  });
  const initial = renderDashboard([taxi]);
  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  const box = panel.getByRole("checkbox", { name: "Missing receipt memo" });
  expect(box).not.toBeChecked();

  fireEvent.click(box);

  // The flag becomes a reminder, and the box stays there, ticked, to take it back.
  expect(await panel.findByText("Missing Receipt Memo")).toHaveClass("badge-pending");
  expect(panel.getByRole("checkbox", { name: "Missing receipt memo" })).toBeChecked();
  expect(invoke).toHaveBeenCalledWith("set_missing_receipt_memo", {
    tripPath: initial.trip_path,
    receiptId: taxi.id,
    memo: true,
  });
});

test("meals and nights far over the cap have their own words, and a meal can be allowed with a note", async () => {
  const hotel = receipt("hotel.pdf", "Verified", { line_items: [line("dinner", { category: "Meal" })] });
  backend({
    evaluate_trip_compliance: makeReport({
      flag_count: 2,
      flags: [
        flag("OVER_LODGING_CAP_TIER_3", "Flag", "More than 300% of the cap.", hotel.id),
        flag("OVER_LODGING_CAP_TIER_2", "Flag", "More than 200% of the cap.", hotel.id),
        flag("COVERED_BY_MIE", "Info", "Meal of $20.00 is covered by M&IE.", hotel.id, "dinner"),
      ],
    }),
  });
  renderDashboard([hotel]);

  const panel = within(await screen.findByRole("region", { name: "Compliance Flags" }));
  const rows = panel.getAllByRole("listitem");
  expect(within(rows[0]).getByText("Lodging Over 300% Tier")).toHaveClass("badge-unallowable");
  expect(within(rows[1]).getByText("Lodging Over 200% Tier")).toHaveClass("badge-unallowable");
  expect(within(rows[2]).getByText("Covered by M&IE")).toHaveClass("badge-pending");
  expect(within(rows[2]).getByRole("button", { name: "Allow with Note…" })).toBeInTheDocument();
  expect(within(rows[0]).queryByRole("button", { name: "Allow with Note…" })).not.toBeInTheDocument();
});

test("Export DTS Sheet in the top bar opens Export & Bundle for this trip", async () => {
  backend({
    evaluate_trip_compliance: makeReport({
      flag_count: 1,
      flags: [flag("UNALLOWABLE_CHARGE", "Flag", "Alcohol of $18.00 is not reimbursable.")],
    }),
  });
  renderDashboard([receipt("hotel.pdf", "Verified"), receipt("taxi.pdf", "Pending")]);
  // The check has come back once the summary bar shows its count.
  await screen.findByText("⚠ 1");

  fireEvent.click(screen.getByRole("button", { name: "Export DTS Sheet" }));

  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));
  const check = within(modal.getByRole("region", { name: "Pre-Flight Check" }));
  expect(check.getByText("1 of 2")).toBeInTheDocument();
  expect(check.getByText(/Alcohol of \$18\.00/)).toBeInTheDocument();

  fireEvent.click(modal.getByRole("button", { name: "Close" }));

  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

test("Build Receipt Bundle in the top bar opens Export & Bundle for this trip", async () => {
  renderDashboard([receipt("hotel.pdf", "Verified"), receipt("taxi.pdf", "Pending")]);
  await screen.findByText("✓ 0");

  fireEvent.click(screen.getByRole("button", { name: "Build Receipt Bundle" }));

  // The pre-flight check comes first: nothing is copied until the button in the window is pressed.
  const modal = within(screen.getByRole("dialog", { name: "Export & Bundle" }));
  expect(modal.getByRole("region", { name: "Pre-Flight Check" })).toHaveTextContent("1 of 2");
  expect(modal.getByRole("button", { name: "Build Receipt Bundle" })).toBeEnabled();
  expect(vi.mocked(invoke).mock.calls.some(([name]) => name === "build_receipt_bundle")).toBe(false);
});
