import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { LineItemEditor } from "./LineItemEditor";
import { ReceiptQueue } from "./ReceiptQueue";
import { ReceiptViewer } from "./ReceiptViewer";
import {
  errorMessage,
  isSyncConflict,
  type LoadedTrip,
  type SyncConflict,
} from "./types";

export function TripDashboard({
  initial,
  onBack,
}: {
  initial: LoadedTrip;
  onBack: () => void;
}) {
  const [loaded, setLoaded] = useState(initial);
  const [conflict, setConflict] = useState<SyncConflict | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  /** Which receipt of a parse run is at Claude now; null when nothing is. */
  const [parsing, setParsing] = useState<{ done: number; total: number } | null>(null);
  const { trip } = loaded;
  const selected = trip.receipts.find((r) => r.id === selectedId);

  const fail = (e: unknown) =>
    isSyncConflict(e) ? setConflict(e) : setError(errorMessage(e));

  useEffect(() => {
    const subscriptions = [
      // The Rust folder watcher found a new receipt file in raw/.
      listen<LoadedTrip>("trip-updated", (event) => setLoaded(event.payload)),
      listen<SyncConflict>("trip-sync-conflict", (event) =>
        setConflict(event.payload),
      ),
      // Tauri reports file drops for the whole window and gives real paths.
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        setDragging(payload.type === "enter" || payload.type === "over");
        if (payload.type !== "drop") return;
        invoke<{ loaded: LoadedTrip; ignored: string[] }>(
          "ingest_receipt_files",
          { tripPath: initial.trip_path, sourcePaths: payload.paths },
        )
          .then((result) => {
            setLoaded(result.loaded);
            setError(null);
            setNotice(
              result.ignored.length > 0
                ? `Ignored ${result.ignored.join(", ")}: not a PDF, JPG, PNG, WEBP or HEIC file.`
                : null,
            );
          })
          .catch(fail);
      }),
    ];
    return () =>
      subscriptions.forEach((s) => void s.then((unlisten) => unlisten()));
    // fail only calls state setters, so the first render's copy stays valid.
  }, [initial.trip_path]);

  /** Sends receipts to Claude one at a time, so a batch cannot trip the API's rate limit. */
  async function parse(receiptIds: string[]) {
    setError(null);
    for (const [done, receiptId] of receiptIds.entries()) {
      setParsing({ done, total: receiptIds.length });
      try {
        setLoaded(
          await invoke<LoadedTrip>("extract_receipt", {
            tripPath: initial.trip_path,
            receiptId,
          }),
        );
      } catch (e) {
        // A missing API key or a sync conflict would fail every receipt: stop here.
        fail(e);
        break;
      }
    }
    setParsing(null);
  }

  function reloadLatest() {
    invoke<LoadedTrip>("reload_trip")
      .then((latest) => {
        setLoaded(latest);
        setConflict(null);
        setNotice(null);
      })
      .catch(fail);
  }

  function keepMine() {
    invoke<{ loaded: LoadedTrip; backup_file: string }>(
      "force_save_trip_with_backup",
      { trip },
    )
      .then((saved) => {
        setLoaded(saved.loaded);
        setConflict(null);
        setNotice(
          `Saved your version. The other version is kept as ${saved.backup_file} in the trip folder.`,
        );
      })
      .catch(fail);
  }

  return (
    <div className="dashboard">
      <header className="topbar">
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => void invoke("close_trip").finally(onBack)}
        >
          ← All Trips
        </button>
        <h1 className="text-page-title">{trip.name}</h1>
        <span className="text-figure">
          {trip.start_date} to {trip.end_date}
        </span>
        <span className="badge badge-ruleset">{trip.ruleset}</span>
        <span
          role="status"
          className={conflict ? "sync-status sync-conflict" : "sync-status"}
        >
          {conflict ? "⚠ Sync conflict" : "✓ In sync"}
        </span>
      </header>

      {conflict && (
        <div role="alert" className="banner banner-warning row">
          <p className="grow">
            This trip was changed outside this window, most likely on your
            other PC through Google Drive. Nothing has been overwritten.
          </p>
          <button type="button" className="btn btn-secondary" onClick={reloadLatest}>
            Reload Latest
          </button>
          <button type="button" className="btn btn-secondary" onClick={keepMine}>
            Keep Mine & Save Backup
          </button>
        </div>
      )}
      {error && (
        <p role="alert" className="banner banner-danger">
          {error}
        </p>
      )}
      {notice && (
        <p role="status" className="banner banner-info">
          {notice}
        </p>
      )}

      <div className="panes">
        <ReceiptQueue
          receipts={trip.receipts}
          selectedId={selectedId}
          dragging={dragging}
          parsing={parsing}
          onSelect={setSelectedId}
          onParseAll={() =>
            void parse(trip.receipts.filter((r) => r.status === "Pending").map((r) => r.id))
          }
        />
        {selected ? (
          <>
            <ReceiptViewer key={selected.id} tripPath={loaded.trip_path} receipt={selected} />
            <LineItemEditor
              tripPath={loaded.trip_path}
              receipt={selected}
              tripDefault={trip.default_payment_method}
              parsing={parsing !== null}
              onSaved={(saved) => {
                setLoaded(saved);
                setError(null);
              }}
              onParse={() => void parse([selected.id])}
              onError={fail}
            />
          </>
        ) : (
          <main className="workspace">
            <p className="muted">Select a receipt to see it beside its line items.</p>
          </main>
        )}
      </div>
    </div>
  );
}
