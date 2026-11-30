// Shapes shared with the Rust backend (src-tauri/src/trip.rs and lib.rs).
// Field names match trip.json, so they stay snake_case.

export type Ruleset = "JTR" | "FTR";
export type PaymentMethod = "Gtcc" | "Personal";
export type ReceiptStatus = "Pending" | "Parsing" | "NeedsReview" | "Verified";

export interface ReceiptItem {
  id: string;
  original_filename: string;
  relative_path: string;
  status: ReceiptStatus;
  ingested_at_ms: number;
}

export interface TripWorkspace {
  id: string;
  name: string;
  start_date: string;
  end_date: string;
  location: string;
  ruleset: Ruleset;
  lodging_cap_cents: number;
  mie_cap_cents: number;
  default_payment_method: PaymentMethod;
  receipts: ReceiptItem[];
}

export type NewTrip = Omit<TripWorkspace, "id" | "receipts">;

export interface TripSummary {
  trip_path: string;
  name: string;
  start_date: string;
  end_date: string;
  ruleset: Ruleset;
  receipt_count: number;
}

export interface LoadedTrip {
  trip_path: string;
  trip: TripWorkspace;
  last_modified_ms: number;
}

export interface RootStatus {
  path: string | null;
  exists: boolean;
}

export interface SyncConflict {
  expected_ms: number;
  found_ms: number;
}

export function isSyncConflict(error: unknown): error is SyncConflict {
  return (error as { kind?: unknown } | null)?.kind === "SyncConflict";
}

export function errorMessage(error: unknown): string {
  const message = (error as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(error);
}

export function storedFileName(receipt: ReceiptItem): string {
  return receipt.relative_path.split("/").pop() ?? receipt.relative_path;
}
