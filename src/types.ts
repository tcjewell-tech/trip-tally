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
  /** The owner's reason for claiming a line the rules mark unallowable. */
  override_note?: string | null;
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
  /** The owner ticked "Missing receipt memo" for a receipt whose file is gone. */
  missing_receipt_memo?: boolean;
}

export interface TripWorkspace {
  id: string;
  name: string;
  start_date: string;
  end_date: string;
  location: string;
  ruleset: Ruleset;
  lodging_cap_cents: number;
  /**
   * A daily lodging cap for each month of the trip ("2027-03" to whole cents),
   * for a trip whose rate changes on the way. Rust leaves it out of a trip with
   * one cap, and checks each lodging night against its month's cap.
   */
  lodging_caps_by_month?: Record<string, number>;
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
  location: string;
  lodging_cap_cents: number;
  lodging_caps_by_month: Record<string, number>;
  mie_cap_cents: number;
  default_payment_method: PaymentMethod;
}

/** GSA's rates for a ZIP code, as Rust read them (src-tauri/src/per_diem.rs). */
export interface PerDiemLookup {
  city: string;
  county: string;
  state: string;
  fiscal_year: number;
  lodging_cap_cents: number;
  mie_cap_cents: number;
  lodging_varies: boolean;
  standard_rate: boolean;
  /** Every month the trip touches; null where GSA had no rate to give for it. */
  lodging_by_month: { month: string; cap_cents: number | null }[];
  /** A later fiscal year of the trip has a different M&IE rate. */
  mie_varies: boolean;
}

// What Rust's rules engine returns (src-tauri/src/rules_engine.rs). The window
// shows these numbers and messages as they are; it never works them out itself.

export type Severity = "Info" | "Warning" | "Flag";
export type FlagCode =
  | "UNALLOWABLE_CHARGE"
  | "UNALLOWABLE_ALLOWED"
  | "COVERED_BY_MIE"
  | "OVER_LODGING_CAP"
  | "OVER_LODGING_CAP_TIER_2"
  | "OVER_LODGING_CAP_TIER_3"
  | "MISSING_RECEIPT"
  | "MISSING_RECEIPT_MEMO"
  | "UNVERIFIED_RECEIPTS"
  | "SINGLE_DAY_TRIP"
  | "TRIP_DATES_INVALID";

export interface ComplianceFlag {
  code: FlagCode;
  severity: Severity;
  message: string;
  receipt_id: string | null;
  line_item_id: string | null;
  /** The line's place in its receipt. Two lines can share an id in a hand-edited trip.json. */
  line_index: number | null;
}

export interface SplitDisbursement {
  total_claimed_cents: number;
  total_reimbursable_cents: number;
  total_non_reimbursable_cents: number;
  gtcc_reimbursement_cents: number;
  personal_reimbursement_cents: number;
  expected_mie_allowance_cents: number;
}

export interface ComplianceReport {
  ruleset: Ruleset;
  travel_days: number;
  flags: ComplianceFlag[];
  /** Flags and Warnings; Info notes are not counted. */
  flag_count: number;
  split: SplitDisbursement;
}

export type ExportFormat = "xlsx" | "csv" | "both";

/** What an export wrote (src-tauri/src/export.rs). */
export interface Exported {
  folder: string;
  /** Full path of each file written. */
  files: string[];
}

/** What a receipt bundle did (src-tauri/src/bundle.rs). */
export interface BundleReport {
  /** Full path of the trip's dts-upload folder. */
  output_dir: string;
  bundled_files: {
    /** The file's name in raw/. */
    source_file: string;
    /** Its name in the bundle folder. */
    bundled_file: string;
    amount_cents: number;
    status: ReceiptStatus;
  }[];
  /** Receipts meant for the bundle that had no file to copy. */
  skipped_missing_file: { source_file: string; reason: string }[];
  /** Receipts that are not Verified, or that have an open compliance flag. */
  unverified_warnings: { source_file: string; status: ReceiptStatus; message: string }[];
  /** Receipt files already in the folder that this bundle did not use. */
  other_files: string[];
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
  /** Only when a parse ended in the conflict: Rust kept Claude's reading and says what to do. */
  message?: string;
}

export function isSyncConflict(error: unknown): error is SyncConflict {
  const kind = (error as { kind?: unknown } | null)?.kind;
  return kind === "SyncConflict" || kind === "ParseKept";
}

export function errorMessage(error: unknown): string {
  const message = (error as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(error);
}

export function storedFileName(receipt: ReceiptItem): string {
  return receipt.relative_path.split("/").pop() ?? receipt.relative_path;
}
