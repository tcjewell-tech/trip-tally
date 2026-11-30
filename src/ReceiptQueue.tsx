import { STATUSES, StatusBadge } from "./StatusBadge";
import { storedFileName, type ReceiptItem } from "./types";

export function ReceiptQueue({
  receipts,
  selectedId,
  dragging,
  onSelect,
}: {
  receipts: ReceiptItem[];
  selectedId: string | null;
  dragging: boolean;
  onSelect: (id: string) => void;
}) {
  return (
    <aside className="rail" aria-label="Receipt Queue">
      <h2 className="text-section-heading muted">Receipt Queue</h2>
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
              <h3 className="text-caption">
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
