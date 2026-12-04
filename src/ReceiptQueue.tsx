import { STATUSES, StatusBadge } from "./StatusBadge";
import { storedFileName, type ReceiptItem } from "./types";

export function ReceiptQueue({
  receipts,
  selectedId,
  dragging,
  parsing,
  stuck,
  toParse,
  onSelect,
  onParseAll,
}: {
  receipts: ReceiptItem[];
  selectedId: string | null;
  dragging: boolean;
  parsing: { done: number; total: number } | null;
  /** How many receipts say Parsing with no parse running, as Rust reported them. */
  stuck: number;
  /** How many receipts Parse All Pending would send. */
  toParse: number;
  onSelect: (id: string) => void;
  onParseAll: () => void;
}) {
  return (
    <aside className="rail" aria-label="Receipt Queue">
      <div className="row">
        <h2 className="text-section-heading grow">Receipt Queue</h2>
        <button
          type="button"
          className="btn btn-secondary"
          disabled={toParse === 0 || parsing !== null}
          onClick={onParseAll}
        >
          Parse All Pending
        </button>
      </div>
      {parsing && (
        <p role="status" className="text-caption">
          <span aria-hidden="true">⟳ </span>
          Parsing receipt {parsing.done + 1} of {parsing.total}…
        </p>
      )}
      {stuck > 0 && !parsing && (
        <p className="text-caption">
          <span aria-hidden="true">⚠ </span>
          {stuck} {stuck === 1 ? "receipt" : "receipts"} stopped mid-parse. Select{" "}
          {stuck === 1 ? "it" : "one"} to retry or reset it. Parse All Pending also retries a
          stopped receipt that has no saved line items.
        </p>
      )}
      <p className={dragging ? "dropzone dropzone-active" : "dropzone"}>
        Drop receipts here or sync via Drive folder
      </p>
      <div className="rail-list">
        {receipts.length === 0 && <p className="text-caption">No receipts yet.</p>}
        {STATUSES.map(({ status, label }) => {
          const group = receipts.filter((r) => r.status === status);
          if (group.length === 0) return null;
          return (
            <section key={status}>
              <h3 className="text-label">
                {label} ({group.length})
              </h3>
              <ul>
                {group.map((receipt) => (
                  <li key={receipt.id}>
                    <button
                      type="button"
                      className="list-row"
                      aria-current={receipt.id === selectedId ? "true" : undefined}
                      onClick={() => onSelect(receipt.id)}
                    >
                      <span className="grow">{storedFileName(receipt)}</span>
                      <StatusBadge status={receipt.status} />
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
    </aside>
  );
}
