import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SEVERITIES, TITLES } from "./Compliance";
import {
  errorMessage,
  type ComplianceReport,
  type Exported,
  type ExportFormat,
  type ReceiptItem,
} from "./types";

// Rust builds and writes the files (src-tauri/src/export.rs). This window only
// shows what is about to be exported, asks where and in which format, and
// reports what Rust wrote.

const FORMATS: { format: ExportFormat; label: string }[] = [
  { format: "xlsx", label: "Excel (.xlsx)" },
  { format: "csv", label: "CSV (.csv)" },
  { format: "both", label: "Both" },
];

/** Today on this PC as YYYY-MM-DD, for the export's file name. */
// Not toISOString: that is the date in UTC, which is already tomorrow on a US evening.
function localDate(): string {
  const now = new Date();
  const two = (part: number) => String(part).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

export function ExportModal({
  tripPath,
  receipts,
  report,
  onClose,
}: {
  tripPath: string;
  receipts: ReceiptItem[];
  /** Null until the first compliance check comes back. */
  report: ComplianceReport | null;
  onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [format, setFormat] = useState<ExportFormat>("xlsx");
  /** A folder the owner picked; null means the trip's own exports folder. */
  const [folder, setFolder] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [exported, setExported] = useState<Exported | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    // showModal traps focus and closes on Escape. The test DOM may not have it.
    if (element.showModal) element.showModal();
    else element.setAttribute("open", "");
  }, []);

  const verified = receipts.filter((receipt) => receipt.status === "Verified").length;
  const allVerified = verified === receipts.length;
  // The same flags Rust counts in flag_count: an Info note is not an open flag.
  const openFlags = report?.flags.filter((flag) => flag.severity !== "Info") ?? [];

  const fail = (e: unknown) => setError(errorMessage(e));
  /** A banner describes the choices it was made with, so a new choice takes it down. */
  const clearResult = () => {
    setExported(null);
    setError(null);
  };

  function exportSheet() {
    setBusy(true);
    clearResult();
    invoke<Exported>("export_trip_spreadsheet", {
      tripPath,
      format,
      outputPath: folder,
      exportDate: localDate(),
    })
      .then((result) => {
        setExported(result);
        setError(null);
        setBusy(false);
      })
      .catch((e) => {
        setExported(null);
        fail(e);
        setBusy(false);
      });
  }

  return (
    <dialog
      ref={dialog}
      className="modal"
      aria-labelledby="export-title"
      onClose={onClose}
      // Escape must not close the window while Rust is still writing a file.
      onCancel={(event) => busy && event.preventDefault()}
    >
      <div className="form">
        <h2 id="export-title" className="text-page-title">
          Export & Bundle
        </h2>

        <section className="field" aria-label="Pre-Flight Check">
          <h3 className="text-section-heading muted">Pre-Flight Check</h3>
          {receipts.length === 0 ? (
            <p>This trip has no receipts yet, so the sheet will have no expense rows.</p>
          ) : (
            <p className="row">
              {/* The glyph and the words say it, so the badge never relies on its color. */}
              <span className={`badge ${allVerified ? "badge-verified" : "badge-needs-review"}`}>
                <span aria-hidden="true">{allVerified ? "✓" : "⚠"}</span>
                {allVerified ? "All Verified" : "Not All Verified"}
              </span>
              <span className="grow">
                <span className="text-figure">
                  {verified} of {receipts.length}
                </span>{" "}
                receipts are Verified.
                {!allVerified &&
                  " The rest are exported as they are, with their status in the Receipt Status column."}
              </span>
            </p>
          )}
          {report === null ? (
            <p className="muted">
              The compliance check has not finished, so flags are not listed here.
            </p>
          ) : (
            <>
              <p className="text-caption">Compliance Flags ({report.flag_count})</p>
              {openFlags.length === 0 ? (
                <p className="muted">No compliance flags.</p>
              ) : (
                <ul className="flags-list">
                  {openFlags.map((flag, index) => {
                    const { glyph, className } = SEVERITIES[flag.severity];
                    return (
                      <li key={index} className="flag-row">
                        <span className={`badge ${className}`}>
                          <span aria-hidden="true">{glyph}</span>
                          {TITLES[flag.code]}
                        </span>
                        <span className="grow">{flag.message}</span>
                      </li>
                    );
                  })}
                </ul>
              )}
            </>
          )}
          <p className="text-caption">
            None of this stops the export. The sheet notes each flag on the line it is about.
          </p>
        </section>

        <fieldset className="field">
          <legend className="text-caption">Format</legend>
          <div className="row">
            {FORMATS.map((option) => (
              <label key={option.format} className="row">
                <input
                  type="radio"
                  name="export-format"
                  checked={format === option.format}
                  onChange={() => {
                    setFormat(option.format);
                    clearResult();
                  }}
                />
                {option.label}
              </label>
            ))}
          </div>
        </fieldset>

        <div className="field">
          <span className="text-caption">Save To</span>
          <div className="row">
            <span className="grow">{folder ?? "The exports folder inside this trip"}</span>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() =>
                // Rust opens the system folder picker; null means it was cancelled.
                invoke<string | null>("pick_folder", { title: "Choose where to save the export" })
                  .then((path) => {
                    if (!path) return;
                    setFolder(path);
                    clearResult();
                  })
                  .catch(fail)
              }
            >
              Choose Folder…
            </button>
            {folder && (
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  setFolder(null);
                  clearResult();
                }}
              >
                Use Exports Folder
              </button>
            )}
          </div>
        </div>

        {error && (
          <p role="alert" className="banner banner-danger">
            {error}
          </p>
        )}
        {/* Always in the page: a screen reader announces what appears inside a
            status region, and may skip one that arrives already filled. */}
        <div role="status">
          {exported && (
            <div className="banner banner-success field">
              <p>
                <span aria-hidden="true">✓ </span>
                Export saved:
              </p>
              <ul>
                {exported.files.map((file) => (
                  <li key={file}>{file}</li>
                ))}
              </ul>
              <div className="row">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => void invoke("open_exports_folder").catch(fail)}
                >
                  Open Exports Folder
                </button>
              </div>
            </div>
          )}
        </div>

        <p className="text-caption">Receipt bundling for DTS upload is not built yet.</p>
        <div className="row row-end">
          <button type="button" className="btn btn-ghost" disabled={busy} onClick={onClose}>
            Close
          </button>
          <button type="button" className="btn btn-primary" disabled={busy} onClick={exportSheet}>
            {busy ? "Exporting…" : "Export DTS Sheet"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
