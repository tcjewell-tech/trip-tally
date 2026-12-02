import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { ReceiptItem, ReceiptStatus } from "./types";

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

/** Answers each backend command from a table. An unlisted command fails the test. */
export function backend(answers: Record<string, unknown>) {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (!(command in answers)) throw new Error(`unexpected command ${command}`);
    return answers[command];
  });
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
