import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { ComplianceReport, ReceiptItem, ReceiptStatus } from "./types";

// There is no Tauri runtime in tests: backend commands, backend events, and
// file drops all go through these mocks.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
vi.mock("@tauri-apps/api/webview", () => {
  const onDragDropEvent = vi.fn(async () => () => {});
  return { getCurrentWebview: () => ({ onDragDropEvent }) };
});

// The test DOM cannot make blob URLs for the receipt viewer.
URL.createObjectURL = vi.fn(() => "blob:test-receipt");
URL.revokeObjectURL = vi.fn();

/** A receipt as Rust sends it, with nothing parsed yet unless `extra` says so. */
export function makeReceipt(
  name: string,
  status: ReceiptStatus,
  extra: Partial<ReceiptItem> = {},
): ReceiptItem {
  return {
    id: `r-${name}`,
    original_filename: name,
    relative_path: `raw/${name}`,
    status,
    ingested_at_ms: 1767268800000,
    merchant: null,
    receipt_date: null,
    receipt_type: null,
    detected_payment_method: null,
    card_last4: null,
    overall_confidence: null,
    default_payment_method: null,
    line_items: [],
    extraction_error: null,
    ...extra,
  };
}

/** A compliance report as Rust sends it: no flags and zero totals unless `extra` says so. */
export function makeReport(extra: Partial<ComplianceReport> = {}): ComplianceReport {
  return {
    ruleset: "JTR",
    travel_days: 5,
    flags: [],
    flag_count: 0,
    split: {
      total_claimed_cents: 0,
      total_reimbursable_cents: 0,
      total_non_reimbursable_cents: 0,
      gtcc_reimbursement_cents: 0,
      personal_reimbursement_cents: 0,
      expected_mie_allowance_cents: 0,
    },
    ...extra,
  };
}

/**
 * Answers each backend command from a table. An unlisted command fails the
 * test, except the two checks every Trip Dashboard runs when it opens: the
 * compliance check and the look for receipts left mid-parse.
 */
export function backend(answers: Record<string, unknown>) {
  const table: Record<string, unknown> = {
    evaluate_trip_compliance: makeReport(),
    stuck_parses: [],
    ...answers,
  };
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (!(command in table)) throw new Error(`unexpected command ${command}`);
    return table[command];
  });
}

// A mock keeps its answers between tests, so each test starts from the bare table.
beforeEach(() => backend({}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
