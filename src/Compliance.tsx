import { useState } from "react";
import { formatMoney } from "./money";
import type {
  ComplianceFlag,
  ComplianceReport,
  FlagCode,
  Ruleset,
  Severity,
} from "./types";

// Everything shown here was worked out by Rust (src-tauri/src/rules_engine.rs).
// These two pieces only lay the report out.

const RULESETS: Ruleset[] = ["JTR", "FTR"];

/** The ruleset switch and the engine's totals, across the top of the Trip Dashboard. */
export function SummaryBar({
  ruleset,
  report,
  onSwitch,
}: {
  ruleset: Ruleset;
  /** Null until the first check comes back. */
  report: ComplianceReport | null;
  onSwitch: (ruleset: Ruleset) => void;
}) {
  const money = (cents: number | undefined) =>
    cents === undefined ? "—" : formatMoney(cents);
  const split = report?.split;
  const flagCount = report?.flag_count;
  return (
    <section className="summary-bar" aria-label="Trip Summary">
      <div className="segmented" role="group" aria-label="Ruleset">
        {RULESETS.map((option) => (
          <button
            key={option}
            type="button"
            className="segment"
            aria-pressed={option === ruleset}
            onClick={() => option !== ruleset && onSwitch(option)}
          >
            {option}
          </button>
        ))}
      </div>
      <dl className="kpis">
        {[
          ["Reimbursable", money(split?.total_reimbursable_cents)],
          ["GTCC Split", money(split?.gtcc_reimbursement_cents)],
          ["Personal Split", money(split?.personal_reimbursement_cents)],
          ["M&IE Allowance", money(split?.expected_mie_allowance_cents)],
        ].map(([label, value]) => (
          <div key={label} className="kpi">
            <dt className="text-caption">{label}</dt>
            <dd className="text-figure-lg">{value}</dd>
          </div>
        ))}
        <div className="kpi">
          <dt className="text-caption">Compliance Flags</dt>
          {/* The glyph says clear or not, so the count never relies on its color. */}
          {flagCount === undefined ? (
            <dd className="text-figure-lg">—</dd>
          ) : (
            <dd className={`text-figure-lg ${flagCount > 0 ? "kpi-alert" : "kpi-clear"}`}>
              {flagCount > 0 ? `⚠ ${flagCount}` : `✓ ${flagCount}`}
            </dd>
          )}
        </div>
      </dl>
    </section>
  );
}

// DESIGN.md section 5: a flag is never color alone, so each severity has a glyph and words.
export const SEVERITIES: Record<Severity, { glyph: string; className: string }> = {
  Flag: { glyph: "✕", className: "badge-unallowable" },
  Warning: { glyph: "⚠", className: "badge-needs-review" },
  Info: { glyph: "ℹ", className: "badge-pending" },
};

export const TITLES: Record<FlagCode, string> = {
  UNALLOWABLE_CHARGE: "Unallowable Charge",
  UNALLOWABLE_ALLOWED: "Allowed by Override",
  COVERED_BY_MIE: "Covered by M&IE",
  OVER_LODGING_CAP: "Over Lodging Cap",
  // The percents are the rules file's defaults; each message states the real one.
  OVER_LODGING_CAP_TIER_2: "Lodging Over 200% Tier",
  OVER_LODGING_CAP_TIER_3: "Lodging Over 300% Tier",
  MISSING_RECEIPT: "Missing Receipt",
  MISSING_RECEIPT_MEMO: "Missing Receipt Memo",
  UNVERIFIED_RECEIPTS: "Receipts Not Verified",
  SINGLE_DAY_TRIP: "Single-Day Trip",
  TRIP_DATES_INVALID: "Trip Dates",
};

/** The engine's flags, each with its explanation and a jump to the receipt it is about. */
export function FlagsPanel({
  flags,
  flagCount,
  onGoToReceipt,
  onOverride,
  onMemo,
}: {
  flags: ComplianceFlag[];
  /** Rust's count of Flags and Warnings, the same number the summary bar shows. */
  flagCount: number;
  onGoToReceipt: (receiptId: string) => void;
  /** A note allows an unallowable line; null takes the override away. */
  onOverride: (flag: ComplianceFlag, note: string | null) => void;
  /** Ticked: a memo will stand in for this receipt's missing file. */
  onMemo: (receiptId: string, memo: boolean) => void;
}) {
  /** The line whose override reason is being typed. */
  const [noting, setNoting] = useState<{ lineId: string; note: string } | null>(null);
  // The rows that are not counted as flags are Info notes; say so beside the count.
  const notes = flags.length - flagCount;
  const noteCount = notes > 0 ? `, ${notes} ${notes === 1 ? "note" : "notes"}` : "";
  return (
    <section className="flags-panel" aria-label="Compliance Flags">
      <details open>
        <summary className="text-section-heading muted">
          {`Compliance Flags (${flagCount})${noteCount}`}
        </summary>
        {flags.length === 0 ? (
          <p className="muted">No compliance flags.</p>
        ) : (
          <ul className="flags-list">
            {flags.map((flag, index) => {
              const { glyph, className } = SEVERITIES[flag.severity];
              const { receipt_id, line_item_id } = flag;
              const typing = noting !== null && noting.lineId === line_item_id;
              return (
                <li key={index} className="flag-row">
                  <span className={`badge ${className}`}>
                    <span aria-hidden="true">{glyph}</span>
                    {TITLES[flag.code]}
                  </span>
                  <span className="grow">{flag.message}</span>
                  {receipt_id && (
                    <button
                      type="button"
                      className="btn btn-ghost"
                      onClick={() => onGoToReceipt(receipt_id)}
                    >
                      Go to Receipt
                    </button>
                  )}
                  {receipt_id &&
                    (flag.code === "MISSING_RECEIPT" || flag.code === "MISSING_RECEIPT_MEMO") && (
                      <label className="row">
                        <input
                          type="checkbox"
                          checked={flag.code === "MISSING_RECEIPT_MEMO"}
                          onChange={(e) => onMemo(receipt_id, e.target.checked)}
                        />
                        Missing receipt memo
                      </label>
                    )}
                  {(flag.code === "UNALLOWABLE_CHARGE" || flag.code === "COVERED_BY_MIE") &&
                    line_item_id &&
                    !typing && (
                    <button
                      type="button"
                      className="btn btn-secondary"
                      onClick={() => setNoting({ lineId: line_item_id, note: "" })}
                    >
                      Allow with Note…
                    </button>
                  )}
                  {flag.code === "UNALLOWABLE_ALLOWED" && (
                    <button
                      type="button"
                      className="btn btn-secondary"
                      onClick={() => onOverride(flag, null)}
                    >
                      Remove Override
                    </button>
                  )}
                  {typing && (
                    <form
                      className="row flag-note"
                      onSubmit={(event) => {
                        event.preventDefault();
                        onOverride(flag, noting.note.trim());
                        setNoting(null);
                      }}
                    >
                      <label className="field grow">
                        <span className="text-caption">Reason for allowing this charge</span>
                        <input
                          className="input"
                          value={noting.note}
                          onChange={(e) => setNoting({ ...noting, note: e.target.value })}
                        />
                      </label>
                      <button
                        type="submit"
                        className="btn btn-primary"
                        disabled={noting.note.trim() === ""}
                      >
                        Save Override
                      </button>
                      <button
                        type="button"
                        className="btn btn-ghost"
                        onClick={() => setNoting(null)}
                      >
                        Cancel
                      </button>
                    </form>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </details>
    </section>
  );
}
