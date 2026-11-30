import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { TripDashboard } from "./TripDashboard";
import { backend } from "./test-setup";
import type { LoadedTrip, ReceiptItem, ReceiptStatus } from "./types";

const receipt = (name: string, status: ReceiptStatus): ReceiptItem => ({
  id: `r-${name}`,
  original_filename: name,
  relative_path: `raw/${name}`,
  status,
  ingested_at_ms: 1767268800000,
});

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
    default_payment_method: "Gtcc",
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

  fireEvent.click(queue.getByRole("button", { name: /dinner\.jpg/ }));

  expect(screen.getByRole("heading", { name: "dinner.jpg" })).toBeInTheDocument();
  expect(screen.getByText("raw/dinner.jpg")).toBeInTheDocument();
});

test("Receipt Queue says so when the trip has no receipts", () => {
  renderDashboard([]);

  expect(screen.getByText("No receipts yet.")).toBeInTheDocument();
  expect(screen.getByText("Select a receipt to see its details.")).toBeInTheDocument();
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
