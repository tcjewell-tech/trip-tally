import { useId, useState } from "react";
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
  const kpi = (label: string, cents: number | undefined, className = "kpi") => (
    <div className={className}>
      <dt className="text-label">{label}</dt>
      <dd className="text-figure-lg">{money(cents)}</dd>
    </div>
  );
  const gtcc = split?.gtcc_reimbursement_cents ?? 0;
  const personal = split?.personal_reimbursement_cents ?? 0;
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
      <dl className="kpis">{kpi("Reimbursable", split?.total_reimbursable_cents)}</dl>
      {/* Two colored copies of one form: the card's share and the traveler's. */}
      <div className="split">
        <dl className="kpis">
          {kpi("GTCC Split", split?.gtcc_reimbursement_cents, "kpi copy-canary")}
          {kpi("Personal Split", split?.personal_reimbursement_cents, "kpi copy-pink")}
        </dl>
        {/* Rust's two amounts drawn to scale. The figures above say them; this is only a picture. */}
        {gtcc >= 0 && personal >= 0 && (gtcc > 0 || personal > 0) && (
          <div className="split-bar" aria-hidden="true">
            <span style={{ flexGrow: gtcc }} />
            <span style={{ flexGrow: personal }} />
          </div>
        )}
      </div>
      <dl className="kpis">
        {kpi("M&IE Allowance", split?.expected_mie_allowance_cents)}
        <div className="kpi">
          <dt className="text-label">Compliance Flags</dt>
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

/** A longer list shows this many whole rows until Expand All (DESIGN.md section 3). */
const COMPACT_ROWS = 3;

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
  /** The flag whose override reason is being typed. */
  const [noting, setNoting] = useState<{ flag: string; note: string } | null>(null);
  // Two lines can share an id in a hand-edited trip.json, so a flag is told by
  // its receipt and the line's place there as well.
  const keyOf = (flag: ComplianceFlag) =>
    [flag.code, flag.receipt_id, flag.line_item_id, flag.line_index].join("|");
  // The rows that are not counted as flags are Info notes; say so beside the count.
  const notes = flags.length - flagCount;
  const noteCount = notes > 0 ? `, ${notes} ${notes === 1 ? "note" : "notes"}` : "";
  const [expandAll, setExpandAll] = useState(false);
  const long = flags.length > COMPACT_ROWS;
  // A list that shrinks to three rows drops the choice, so a longer one starts short again.
  if (expandAll && !long) setExpandAll(false);
  const expanded = expandAll && long;
  const listId = useId();
  // A row whose override reason is being typed stays on screen even past the first three.
  const shown =
    !long || expandAll
      ? flags
      : flags.filter((flag, index) => index < COMPACT_ROWS || noting?.flag === keyOf(flag));
  return (
    <section className="flags-panel" aria-label="Compliance Flags">
      <details open>
        <summary className="text-section-heading">
          {`Compliance Flags (${flagCount})${noteCount}`}
        </summary>
        {flags.length === 0 ? (
          <p className="muted">No compliance flags.</p>
        ) : (
          <ul id={listId} className={expanded ? "flags-list flags-list-expanded" : "flags-list"}>
            {shown.map((flag) => {
              const { glyph, className } = SEVERITIES[flag.severity];
              const { receipt_id, line_item_id } = flag;
              const typing = noting !== null && noting.flag === keyOf(flag);
              return (
                // Keyed by what the flag is about, not by its place in the list: a flag
                // that arrives above this one must not take over its row and its typing.
                <li key={`${keyOf(flag)}|${flag.message}`} className="flag-row">
                  <span className={`badge ${className}`}>
                    <span aria-hidden="true">{glyph}</span>
                    {TITLES[flag.code]}
                  </span>
                  <span className="grow">{flag.message}</span>
                  {receipt_id && (
                    <button
                      type="button"
                      className="btn btn-ghost flag-go"
                      onClick={() => onGoToReceipt(receipt_id)}
                    >
                      Go to Receipt
                    </button>
                  )}
                  {receipt_id &&
                    (flag.code === "MISSING_RECEIPT" || flag.code === "MISSING_RECEIPT_MEMO") && (
                      <label className="row flag-act">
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
                      className="btn btn-secondary flag-act"
                      onClick={() => setNoting({ flag: keyOf(flag), note: "" })}
                    >
                      Allow with Note…
                    </button>
                  )}
                  {flag.code === "UNALLOWABLE_ALLOWED" && (
                    <button
                      type="button"
                      className="btn btn-secondary flag-act"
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
                      <label className="field block grow">
                        <span className="text-label">Reason for allowing this charge</span>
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
        {long && (
          <div className="row flags-more">
            <p className="text-caption grow">
              {expanded
                ? `Showing all ${flags.length} rows.`
                : `Showing ${shown.length} of ${flags.length} rows.`}
            </p>
            <button
              type="button"
              className="btn btn-ghost"
              aria-expanded={expanded}
              aria-controls={listId}
              onClick={() => setExpandAll(!expanded)}
            >
              {expanded ? "Collapse" : "Expand All"}
            </button>
          </div>
        )}
      </details>
    </section>
  );
}
