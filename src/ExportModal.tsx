import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SEVERITIES, TITLES } from "./Compliance";
import { StatusBadge } from "./StatusBadge";
import {
  errorMessage,
  storedFileName,
  type BundleReport,
  type ComplianceReport,
  type Exported,
  type ExportFormat,
  type ReceiptItem,
} from "./types";

// Rust builds and writes the files (src-tauri/src/export.rs) and copies the
// receipts (src-tauri/src/bundle.rs). This window only shows what is about to
// go out, asks where and in which format, and reports what Rust did.

const FORMATS: { format: ExportFormat; label: string }[] = [
  { format: "xlsx", label: "Excel (.xlsx)" },
  { format: "csv", label: "CSV (.csv)" },
  { format: "both", label: "Both" },
];

/** What a job's button says while Rust works on it. */
const BUSY_LABEL = { export: "Exporting…", bundle: "Bundling…" } as const;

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
  /** Which of the two jobs Rust is doing now; one at a time. */
  const [busy, setBusy] = useState<"export" | "bundle" | null>(null);
  const [exported, setExported] = useState<Exported | null>(null);
  const [includeUnverified, setIncludeUnverified] = useState(false);
  const [bundled, setBundled] = useState<BundleReport | null>(null);
  /** Why the export or the folder picker failed. The bundle keeps its own message. */
  const [error, setError] = useState<string | null>(null);
  const [bundleError, setBundleError] = useState<string | null>(null);
  /** The receipts and Rust's check of them as they are now, as text: what a result is held against. */
  const snapshot = JSON.stringify([receipts, report]);
  /** What each result on screen was built from. */
  const [builtFrom, setBuiltFrom] = useState<{ export?: string; bundle?: string }>({});
  // Rust built each result from the saved trip and the files in raw/. If a
  // receipt arrived or changed since (the folder watcher reports it while this
  // window is open), or a receipt file went missing, the result on screen no
  // longer describes the trip. This only compares; nothing is worked out here.
  const stale =
    (exported !== null && builtFrom.export !== snapshot) ||
    (bundled !== null && builtFrom.bundle !== snapshot);
  /** The button that started the job running now. */
  const pressed = useRef<HTMLButtonElement | null>(null);
  /** The job that ran last, and where each job's result or error is on screen. */
  const lastJob = useRef<"export" | "bundle" | null>(null);
  const exportResult = useRef<HTMLDivElement>(null);
  const bundleResult = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    // showModal traps focus and closes on Escape. The test DOM may not have it.
    if (element.showModal) element.showModal();
    else element.setAttribute("open", "");
  }, []);

  // A button that is disabled while its job runs drops the keyboard focus.
  // Giving it back when the job ends keeps a keyboard user where they were.
  useEffect(() => {
    if (busy !== null || !pressed.current) return;
    pressed.current.focus();
    // The window's body scrolls, so a result can land below what is in view, and with both
    // results on screen the newest may be under the older one. The job that just ended
    // brings its own result or error into view. The test DOM has no scrollIntoView.
    const result = lastJob.current === "bundle" ? bundleResult : exportResult;
    result.current?.scrollIntoView?.({ block: "nearest" });
  }, [busy]);

  const unverified = receipts.filter((receipt) => receipt.status !== "Verified");
  const verified = receipts.length - unverified.length;
  const allVerified = unverified.length === 0;
  // The same flags Rust counts in flag_count: an Info note is not an open flag.
  const openFlags = report?.flags.filter((flag) => flag.severity !== "Info") ?? [];

  const fail = (e: unknown) => setError(errorMessage(e));
  /** A banner describes the choices it was made with, so a new choice takes it down. */
  const clearResult = () => {
    setExported(null);
    setError(null);
  };

  function exportSheet() {
    // The receipts at the press; a change while Rust works leaves the result marked out of date.
    const from = snapshot;
    lastJob.current = "export";
    setBusy("export");
    clearResult();
    invoke<Exported>("export_trip_spreadsheet", {
      tripPath,
      format,
      outputPath: folder,
      exportDate: localDate(),
    })
      .then((result) => {
        setExported(result);
        setBuiltFrom((built) => ({ ...built, export: from }));
        setError(null);
        setBusy(null);
      })
      .catch((e) => {
        setExported(null);
        fail(e);
        setBusy(null);
      });
  }

  const failBundle = (e: unknown) => setBundleError(errorMessage(e));

  function buildBundle() {
    const from = snapshot;
    lastJob.current = "bundle";
    setBusy("bundle");
    setBundled(null);
    setBundleError(null);
    invoke<BundleReport>("build_receipt_bundle", { tripPath, includeUnverified })
      .then((result) => {
        setBundled(result);
        setBuiltFrom((built) => ({ ...built, bundle: from }));
        setBusy(null);
      })
      .catch((e) => {
        failBundle(e);
        setBusy(null);
      });
  }

  const openBundleFolder = () => void invoke("open_bundle_folder", { tripPath }).catch(failBundle);

  const bundledCount = bundled?.bundled_files.length ?? 0;
  /** What a bundle found that the owner should look at, as worded lists. */
  const bundleLists = bundled
    ? [
        {
          title: "Skipped: No File to Copy",
          rows: bundled.skipped_missing_file.map((file) => `${file.source_file}: ${file.reason}`),
          note: null,
        },
        {
          title: "Check Before You Upload",
          rows: bundled.unverified_warnings.map((file) => `${file.source_file}: ${file.message}`),
          note: null,
        },
        {
          title: "Already in the Folder",
          rows: bundled.other_files,
          note: "These are not part of this bundle. TripTally never deletes a file: remove old copies yourself so they are not uploaded.",
        },
      ].filter((list) => list.rows.length > 0)
    : [];

  return (
    <dialog
      ref={dialog}
      className="modal"
      aria-labelledby="export-title"
      onClose={onClose}
      // Escape must not close the window while Rust is still writing or copying a file.
      onCancel={(event) => busy !== null && event.preventDefault()}
    >
      {/* The title and the buttons stay in view; what is between them scrolls. */}
      <div className="modal-frame">
        <h2 id="export-title" className="text-page-title">
          Export & Bundle
        </h2>

        <div className="form modal-body">
          <section className="field" aria-label="Pre-Flight Check">
            <h3 className="text-section-heading">Pre-Flight Check</h3>
            {receipts.length === 0 ? (
              <p>
                This trip has no receipts yet, so the sheet will have no expense rows and the bundle
                no files.
              </p>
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
                    " The sheet lists the rest with their status in the Receipt Status column. The bundle leaves them out unless Include Unverified Receipts is ticked."}
                </span>
              </p>
            )}
            {!allVerified && (
              <>
                <p className="text-label">Not Verified ({unverified.length})</p>
                <ul className="flags-list" aria-label="Not Verified">
                  {unverified.map((receipt) => (
                    <li key={receipt.id} className="flag-row">
                      <StatusBadge status={receipt.status} />
                      <span className="grow">{storedFileName(receipt)}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
            {report === null ? (
              <p className="muted">
                The compliance check has not finished, so flags are not listed here.
              </p>
            ) : (
              <>
                <p className="text-label">Compliance Flags ({report.flag_count})</p>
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
              None of this stops the export or the bundle. The sheet notes each flag on the line it
              is about, and the bundle lists the flagged receipts when it is built.
            </p>
          </section>

          {/* A choice changed while Rust works would not be the one the files were made with. */}
          <fieldset className="field" disabled={busy !== null}>
            <legend className="text-label">Format</legend>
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
            <span className="text-label">Save To</span>
            <div className="row">
              <span className="grow">{folder ?? "The exports folder inside this trip"}</span>
              <button
                type="button"
                className="btn btn-secondary"
                disabled={busy !== null}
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
                  disabled={busy !== null}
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

          <fieldset className="field">
            <legend className="text-label">Receipt Bundle</legend>
            <p>
              Copies each receipt into the dts-upload folder inside this trip, renamed
              Date_Category_Merchant_Amount for upload. The files in the raw folder are not changed.
            </p>
            <label className="row">
              <input
                type="checkbox"
                checked={includeUnverified}
                disabled={busy !== null}
                onChange={(event) => {
                  setIncludeUnverified(event.target.checked);
                  // The banner described a bundle made with the other choice.
                  setBundled(null);
                  setBundleError(null);
                }}
              />
              Include Unverified Receipts
            </label>
          </fieldset>

          {error && (
            <div role="alert" ref={exportResult} className="banner banner-danger">
              {error}
            </div>
          )}
          {bundleError && (
            <div role="alert" ref={bundleResult} className="banner banner-danger field">
              <p>{bundleError}</p>
              {/* Receipts bundled before the failure are already in the folder. */}
              <div className="row">
                <button type="button" className="btn btn-secondary" onClick={openBundleFolder}>
                  Open Bundle Folder
                </button>
              </div>
            </div>
          )}
          {/* Always in the page: a screen reader announces what appears inside a
              status region, and may skip one that arrives already filled. */}
          <div role="status" className="form">
            {/* The pressed button is disabled while it works, so a screen reader would
                not read its new label. Said here, it is announced. */}
            {busy && <p className="visually-hidden">{BUSY_LABEL[busy]}</p>}
            {stale && (
              <p className="banner banner-warning">
                <span aria-hidden="true">⚠ </span>
                Receipts changed since this report was built — run again to refresh
              </p>
            )}
            {exported && (
              <div ref={exportResult} className="banner banner-success field">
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
            {bundled && (
              // Nothing copied is a warning, said by the glyph and the count as well as the color.
              <div
                ref={bundleResult}
                className={`banner ${bundledCount > 0 ? "banner-success" : "banner-warning"} field`}
              >
                <p>
                  <span aria-hidden="true">{bundledCount > 0 ? "✓ " : "⚠ "}</span>
                  <span className="text-figure">{bundledCount}</span>{" "}
                  {/* Not "copied": a receipt already there from an earlier build is used as it is. */}
                  {bundledCount === 1 ? "receipt" : "receipts"} bundled and renamed in:
                </p>
                <p>{bundled.output_dir}</p>
                <div className="row">
                  <button type="button" className="btn btn-secondary" onClick={openBundleFolder}>
                    Open Bundle Folder
                  </button>
                </div>
              </div>
            )}
            {bundleLists.length > 0 && (
              <div className="banner banner-warning field">
                {bundleLists.map((list) => (
                  <div key={list.title} className="field">
                    <p>
                      <span aria-hidden="true">⚠ </span>
                      {list.title} (<span className="text-figure">{list.rows.length}</span>)
                    </p>
                    <ul aria-label={list.title}>
                      {list.rows.map((row, index) => (
                        <li key={index}>{row}</li>
                      ))}
                    </ul>
                    {list.note && <p>{list.note}</p>}
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>

        <div className="row row-end">
          <button type="button" className="btn btn-ghost" disabled={busy !== null} onClick={onClose}>
            Close
          </button>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy !== null}
            onClick={(event) => {
              pressed.current = event.currentTarget;
              buildBundle();
            }}
          >
            {busy === "bundle" ? BUSY_LABEL.bundle : "Build Receipt Bundle"}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy !== null}
            onClick={(event) => {
              pressed.current = event.currentTarget;
              exportSheet();
            }}
          >
            {busy === "export" ? BUSY_LABEL.export : "Export DTS Sheet"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
