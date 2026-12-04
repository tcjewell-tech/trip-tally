import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { centsToDollars, dollarsToCents } from "./money";
import {
  LINE_CATEGORIES,
  type LineCategory,
  type LineItem,
  type LoadedTrip,
  type PaymentMethod,
  type ReceiptItem,
} from "./types";

/** One row while it is being edited: amounts stay as typed text until saved. */
interface DraftLine {
  /** This row's own name in the editor. Ids can repeat in a hand-edited trip.json; this cannot. */
  key: string;
  id: string;
  date: string;
  category: LineCategory;
  description: string;
  base: string;
  tax: string;
  payment_method: PaymentMethod;
  notes: string | null;
}

interface Draft {
  merchant: string;
  receipt_date: string;
  default_payment_method: PaymentMethod;
  lines: DraftLine[];
}

function draftOf(receipt: ReceiptItem, tripDefault: PaymentMethod): Draft {
  return {
    merchant: receipt.merchant ?? "",
    receipt_date: receipt.receipt_date ?? "",
    default_payment_method: receipt.default_payment_method ?? tripDefault,
    lines: receipt.line_items.map((line, index) => ({
      key: `${index}:${line.id}`,
      id: line.id,
      date: line.date,
      category: line.category,
      description: line.description,
      base: centsToDollars(line.base_cents),
      tax: centsToDollars(line.tax_cents),
      payment_method: line.payment_method,
      notes: line.notes,
    })),
  };
}

// "LodgingTax" reads as "Lodging Tax", "LDW_CDW" as "LDW/CDW".
const categoryLabel = (category: LineCategory) =>
  category.replace("_", "/").replace(/([a-z])([A-Z])/g, "$1 $2");

// A blank tax box means no tax; a blank base is a mistake.
const taxCents = (text: string) => (text.trim() === "" ? 0 : dollarsToCents(text));

export function LineItemEditor({
  tripPath,
  receipt,
  tripDefault,
  parsing,
  stuck,
  onSaved,
  onParse,
  onReset,
  onError,
}: {
  tripPath: string;
  receipt: ReceiptItem;
  tripDefault: PaymentMethod;
  /** True while any receipt is being parsed; the parse buttons wait. */
  parsing: boolean;
  /** Rust says this receipt is marked Parsing with no parse running for it. */
  stuck: boolean;
  onSaved: (loaded: LoadedTrip) => void;
  onParse: () => void;
  /** Takes a stuck receipt out of Parsing without sending it to Claude. */
  onReset: () => void;
  onError: (error: unknown) => void;
}) {
  // The draft restarts when what Rust has stored for this receipt changes (a
  // save, a parse, another receipt), not when an unrelated receipt arrives.
  // An override note is written from the Compliance Flags panel and kept by
  // Rust; it is not shown or sent here, so it must not restart the draft either.
  const stored = JSON.stringify(
    [
      receipt.id,
      receipt.merchant,
      receipt.receipt_date,
      receipt.default_payment_method,
      receipt.line_items,
      receipt.extraction_error,
    ],
    (key, value) => (key === "override_note" ? undefined : value),
  );
  const [seen, setSeen] = useState(stored);
  const [draft, setDraft] = useState(() => draftOf(receipt, tripDefault));
  const [problem, setProblem] = useState<string | null>(null);
  const [confirmingReparse, setConfirmingReparse] = useState(false);
  if (seen !== stored) {
    setSeen(stored);
    setDraft(draftOf(receipt, tripDefault));
    setProblem(null);
    setConfirmingReparse(false);
  }

  const setLine = (key: string, change: Partial<DraftLine>) =>
    setDraft({
      ...draft,
      lines: draft.lines.map((line) => (line.key === key ? { ...line, ...change } : line)),
    });

  /** A parse replaces the saved line items, so it asks first when there are any. */
  const reparse = () =>
    receipt.line_items.length > 0 ? setConfirmingReparse(true) : onParse();

  function save(status: "NeedsReview" | "Verified") {
    const line_items: LineItem[] = [];
    for (const line of draft.lines) {
      const base_cents = dollarsToCents(line.base);
      const tax_cents = taxCents(line.tax);
      if (base_cents === null || tax_cents === null) {
        setProblem("Fix the highlighted amounts first. Use numbers like 129.50.");
        return;
      }
      line_items.push({
        id: line.id,
        date: line.date,
        category: line.category,
        description: line.description.trim(),
        base_cents,
        tax_cents,
        // Shown as a convenience; Rust recomputes the total it stores.
        total_cents: base_cents + tax_cents,
        payment_method: line.payment_method,
        notes: line.notes,
      });
    }
    setProblem(null);
    const updatedReceipt: ReceiptItem = {
      ...receipt,
      merchant: draft.merchant,
      receipt_date: draft.receipt_date,
      default_payment_method: draft.default_payment_method,
      line_items,
      status,
    };
    invoke<LoadedTrip>("save_receipt_edits", {
      tripPath,
      receiptId: receipt.id,
      updatedReceipt,
    })
      .then(onSaved)
      .catch(onError);
  }

  const paymentSelect = (
    label: string,
    value: PaymentMethod,
    onChange: (value: PaymentMethod) => void,
  ) => (
    <select
      className="input"
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value as PaymentMethod)}
    >
      <option value="GTCC">GTCC</option>
      <option value="Personal">Personal</option>
    </select>
  );

  return (
    <section className="editor" aria-label="Itemized Line-Item Editor">
      <div className="editor-body">
        <h2 className="text-section-heading">Line Items</h2>

        {stuck && (
          <div role="alert" className="banner banner-warning row">
            <p className="grow">
              <span aria-hidden="true">⚠ </span>
              This receipt says Parsing, but TripTally is not parsing it on this PC. Its parse
              stopped before Claude answered (the trip or TripTally was closed), unless your other
              PC is parsing it right now. Nothing was lost. Retry Parse reads it again; Reset Stuck
              Parse puts it back without reading it.
            </p>
            <button type="button" className="btn btn-secondary" disabled={parsing} onClick={reparse}>
              Retry Parse
            </button>
            <button type="button" className="btn btn-secondary" disabled={parsing} onClick={onReset}>
              Reset Stuck Parse
            </button>
          </div>
        )}
        {/* A stuck receipt's banner already offers Retry Parse; an older error does not add a second. */}
        {receipt.extraction_error && !stuck && (
          <div role="alert" className="banner banner-warning row">
            <p className="grow">
              <span aria-hidden="true">⚠ </span>
              {receipt.extraction_error} You can still enter the line items by hand.
            </p>
            <button type="button" className="btn btn-secondary" disabled={parsing} onClick={onParse}>
              Retry Parse
            </button>
          </div>
        )}
        {receipt.overall_confidence && (
          <p className="text-caption">
            Claude's confidence: {receipt.overall_confidence}
            {receipt.card_last4 && ` · card ending ${receipt.card_last4}`}. Check every line
            against the receipt.
          </p>
        )}

        <div className="form-row">
          <label className="field block">
            <span className="text-label">Merchant</span>
            <input
              className="input"
              value={draft.merchant}
              onChange={(e) => setDraft({ ...draft, merchant: e.target.value })}
            />
          </label>
          <label className="field block">
            <span className="text-label">Receipt Date</span>
            <input
              className="input text-figure"
              type="date"
              value={draft.receipt_date}
              onChange={(e) => setDraft({ ...draft, receipt_date: e.target.value })}
            />
          </label>
        </div>
        <label className="field block">
          <span className="text-label">Default Payment Method</span>
          {paymentSelect("Default Payment Method", draft.default_payment_method, (value) =>
            setDraft({ ...draft, default_payment_method: value }),
          )}
        </label>

        {/* Each line item takes two rows, so the table fits the pane without scrolling sideways. */}
        <table className="line-table">
          <colgroup>
            <col className="col-date" />
            <col />
            <col className="col-amount" />
            <col className="col-amount" />
            <col className="col-card" />
            <col className="col-delete" />
          </colgroup>
          <thead>
            <tr>
              <th scope="col" id="line-col-date">
                Date
              </th>
              <th scope="col" id="line-col-description" colSpan={3}>
                Description
              </th>
              <th scope="col" id="line-col-total" colSpan={2} className="amount">
                Total ($)
              </th>
            </tr>
            <tr>
              <th scope="col" id="line-col-category" colSpan={2}>
                DTS Category
              </th>
              <th scope="col" id="line-col-base" className="amount">
                Base ($)
              </th>
              <th scope="col" id="line-col-tax" className="amount">
                Tax ($)
              </th>
              <th scope="col" id="line-col-card">
                Card
              </th>
              <th scope="col" id="line-col-delete">
                <span className="visually-hidden">Delete</span>
              </th>
            </tr>
          </thead>
          {draft.lines.length === 0 && (
            <tbody>
              <tr>
                <td colSpan={6} className="muted">
                  No line items yet.
                </td>
              </tr>
            </tbody>
          )}
          {draft.lines.map((line, index) => {
            const n = index + 1;
            const base = dollarsToCents(line.base);
            const tax = taxCents(line.tax);
            const flagged = problem !== null;
            return (
              // Two rows of fields under two rows of headers: each cell names its own header,
              // or a screen reader would read every header above a cell that spans columns.
              <tbody key={line.key}>
                <tr>
                  <td headers="line-col-date">
                    <input
                      className="input text-figure"
                      type="date"
                      aria-label={`Line ${n} date`}
                      value={line.date}
                      onChange={(e) => setLine(line.key, { date: e.target.value })}
                    />
                  </td>
                  <td colSpan={3} headers="line-col-description">
                    <input
                      className="input"
                      aria-label={`Line ${n} description`}
                      value={line.description}
                      onChange={(e) => setLine(line.key, { description: e.target.value })}
                    />
                  </td>
                  <td
                    colSpan={2}
                    headers="line-col-total"
                    className="text-figure amount"
                    aria-label={`Line ${n} total`}
                  >
                    {base !== null && tax !== null ? centsToDollars(base + tax) : "—"}
                  </td>
                </tr>
                <tr>
                  <td colSpan={2} headers="line-col-category">
                    <select
                      className="input"
                      aria-label={`Line ${n} DTS category`}
                      value={line.category}
                      onChange={(e) =>
                        setLine(line.key, { category: e.target.value as LineCategory })
                      }
                    >
                      {LINE_CATEGORIES.map((category) => (
                        <option key={category} value={category}>
                          {categoryLabel(category)}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td headers="line-col-base">
                    <input
                      className="input text-figure amount"
                      inputMode="decimal"
                      aria-label={`Line ${n} base`}
                      aria-invalid={flagged && base === null ? true : undefined}
                      value={line.base}
                      onChange={(e) => setLine(line.key, { base: e.target.value })}
                    />
                  </td>
                  <td headers="line-col-tax">
                    <input
                      className="input text-figure amount"
                      inputMode="decimal"
                      aria-label={`Line ${n} tax`}
                      aria-invalid={flagged && tax === null ? true : undefined}
                      value={line.tax}
                      onChange={(e) => setLine(line.key, { tax: e.target.value })}
                    />
                  </td>
                  <td headers="line-col-card">
                    {paymentSelect(`Line ${n} card`, line.payment_method, (value) =>
                      setLine(line.key, { payment_method: value }),
                    )}
                  </td>
                  <td headers="line-col-delete">
                    <button
                      type="button"
                      className="btn btn-ghost"
                      aria-label={`Delete line ${n}`}
                      onClick={() =>
                        setDraft({
                          ...draft,
                          lines: draft.lines.filter((other) => other.key !== line.key),
                        })
                      }
                    >
                      ×
                    </button>
                  </td>
                </tr>
                {line.notes && (
                  <tr>
                    <td colSpan={6} className="text-caption">
                      <span aria-hidden="true">⚠ </span>
                      Line {n}: {line.notes}
                    </td>
                  </tr>
                )}
              </tbody>
            );
          })}
        </table>

        <div className="row">
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => {
              const id = crypto.randomUUID();
              setDraft({
                ...draft,
                lines: [
                  ...draft.lines,
                  {
                    key: id,
                    id,
                    date: draft.receipt_date,
                    category: "Other",
                    description: "",
                    base: "",
                    tax: "",
                    payment_method: draft.default_payment_method,
                    notes: null,
                  },
                ],
              });
            }}
          >
            + Add Line Item
          </button>
        </div>
      </div>

      <div className="editor-actions">
        {problem && (
          <p role="alert" className="banner banner-danger">
            {problem}
          </p>
        )}
        {confirmingReparse && (
          <div role="alert" className="banner banner-warning row">
            <p className="grow">
              Parsing again replaces the {receipt.line_items.length} saved line items with
              Claude's new reading.
            </p>
            <button type="button" className="btn btn-secondary" onClick={onParse}>
              Replace
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => setConfirmingReparse(false)}
            >
              Keep
            </button>
          </div>
        )}

        <div className="row row-end">
          <button
            type="button"
            className="btn btn-ghost"
            disabled={parsing}
            onClick={reparse}
          >
            Re-Parse
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => save("NeedsReview")}>
            Save Draft
          </button>
          <button type="button" className="btn btn-primary" onClick={() => save("Verified")}>
            Mark Verified
          </button>
        </div>
      </div>
    </section>
  );
}
