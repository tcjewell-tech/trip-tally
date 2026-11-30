import type { ReceiptStatus } from "./types";

// DESIGN.md section 5: a status is never color alone, so each one carries a glyph and a word.
export const STATUSES: {
  status: ReceiptStatus;
  label: string;
  glyph: string;
  className: string;
}[] = [
  { status: "Pending", label: "Pending", glyph: "○", className: "badge-pending" },
  { status: "Parsing", label: "Parsing", glyph: "⟳", className: "badge-parsing" },
  { status: "NeedsReview", label: "Needs Review", glyph: "⚠", className: "badge-needs-review" },
  { status: "Verified", label: "Verified", glyph: "✓", className: "badge-verified" },
];

export function StatusBadge({ status }: { status: ReceiptStatus }) {
  const { label, glyph, className } = STATUSES.find((s) => s.status === status)!;
  return (
    <span className={`badge ${className}`}>
      <span aria-hidden="true">{glyph}</span>
      {label}
    </span>
  );
}
