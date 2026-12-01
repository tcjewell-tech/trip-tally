// Shapes shared with the Rust backend (src-tauri/src/trip.rs and lib.rs).
// Field names match trip.json, so they stay snake_case.

export type Ruleset = "JTR" | "FTR";
export type PaymentMethod = "GTCC" | "Personal";
export type DetectedPaymentMethod = "GTCC" | "Personal" | "Unknown";
export type Confidence = "High" | "Medium" | "Low";
export type ReceiptType =
  | "Lodging"
  | "RentalCar"
  | "Airfare"
  | "Parking"
  | "Tolls"
  | "Fuel"
  | "Meal"
  | "Transit"
  | "Baggage"
  | "Other";

export const LINE_CATEGORIES = [
  "Lodging",
  "LodgingTax",
  "RentalCar",
  "RentalCarTax",
  "Airfare",
  "Parking",
  "Tolls",
  "Fuel",
  "Baggage",
  "Transit",
  "Meal",
  "Alcohol",
  "RoomService",
  "Valet",
  "LDW_CDW",
  "Other",
] as const;
export type LineCategory = (typeof LINE_CATEGORIES)[number];

/** One charge on a receipt. Money is whole cents; Rust sets total_cents to base plus tax. */
export interface LineItem {
  id: string;
  date: string;
  category: LineCategory;
  description: string;
  base_cents: number;
  tax_cents: number;
  total_cents: number;
  payment_method: PaymentMethod;
  notes: string | null;
}
export type ReceiptStatus = "Pending" | "Parsing" | "NeedsReview" | "Verified";

export interface ReceiptItem {
  id: string;
  original_filename: string;
  relative_path: string;
  status: ReceiptStatus;
  ingested_at_ms: number;
  merchant: string | null;
  receipt_date: string | null;
  receipt_type: ReceiptType | null;
  detected_payment_method: DetectedPaymentMethod | null;
  card_last4: string | null;
  overall_confidence: Confidence | null;
  default_payment_method: PaymentMethod | null;
  line_items: LineItem[];
  extraction_error: string | null;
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
