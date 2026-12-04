import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { StatusBadge } from "./StatusBadge";
import { errorMessage, storedFileName, type ReceiptItem } from "./types";

// What the window can show. A .heic photo is not in the list: WebView cannot draw it.
const MIME: Record<string, string> = {
  pdf: "application/pdf",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  png: "image/png",
  webp: "image/webp",
};

/** Shows one receipt file. Give it `key={receipt.id}` so zoom and rotation reset per receipt. */
export function ReceiptViewer({
  tripPath,
  receipt,
}: {
  tripPath: string;
  receipt: ReceiptItem;
}) {
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [zoom, setZoom] = useState(1);
  const [turns, setTurns] = useState(0);
  const [natural, setNatural] = useState<{ w: number; h: number } | null>(null);
  const name = storedFileName(receipt);
  const mime = MIME[name.split(".").pop()?.toLowerCase() ?? ""];
  const relativePath = receipt.relative_path;

  useEffect(() => {
    if (!mime) return;
    let objectUrl: string | undefined;
    let cancelled = false;
    // Rust reads the file and refuses any path outside the trip's raw folder.
    invoke<ArrayBuffer>("read_receipt_bytes", { tripPath, relativePath })
      .then((bytes) => {
        if (cancelled) return;
        objectUrl = URL.createObjectURL(new Blob([bytes], { type: mime }));
        setUrl(objectUrl);
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [tripPath, relativePath, mime]);

  const isImage = Boolean(mime) && mime !== "application/pdf";
  // A photo turned on its side swaps width and height, so its box must swap too.
  const sideways = turns % 2 === 1;

  return (
    <section className="viewer" aria-label="Receipt Viewer">
      <div className="row viewer-toolbar">
        {/* A file name is data, so it is set as typed, not as a printed heading. */}
        <h2 className="text-figure viewer-name" title={name}>
          {name}
        </h2>
        {/* Stamped in the header, never over the receipt: nothing on it may be covered. */}
        <StatusBadge status={receipt.status} large />
        <div className="row viewer-tools">
          {isImage && (
            <>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => setZoom((z) => Math.min(z * 1.25, 5))}
              >
                Zoom In
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => setZoom((z) => Math.max(z / 1.25, 0.25))}
              >
                Zoom Out
              </button>
              <button type="button" className="btn btn-ghost" onClick={() => setZoom(1)}>
                Fit
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => setTurns((t) => (t + 1) % 4)}
              >
                Rotate 90°
              </button>
            </>
          )}
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() =>
              invoke("open_receipt", { tripPath, relativePath }).catch((e) =>
                setError(errorMessage(e)),
              )
            }
          >
            Open in System Viewer
          </button>
        </div>
      </div>
      {error && (
        <p role="alert" className="banner banner-danger">
          {error}
        </p>
      )}
      <div className="viewer-viewport">
        {!mime ? (
          <p className="muted">
            This file type cannot be shown here. Use Open in System Viewer.
          </p>
        ) : !url ? (
          !error && <p className="muted">Loading…</p>
        ) : mime === "application/pdf" ? (
          <iframe className="viewer-pdf" src={url} title={`${name} preview`} />
        ) : (
          <div
            className="viewer-image"
            style={{
              width: `${zoom * 100}%`,
              aspectRatio: natural
                ? sideways
                  ? `${natural.h} / ${natural.w}`
                  : `${natural.w} / ${natural.h}`
                : undefined,
            }}
          >
            <img
              src={url}
              alt={`Receipt ${name}`}
              onLoad={(e) =>
                setNatural({
                  w: e.currentTarget.naturalWidth,
                  h: e.currentTarget.naturalHeight,
                })
              }
              style={{
                width: sideways && natural ? `${(natural.w / natural.h) * 100}%` : "100%",
                transform: `translate(-50%, -50%) rotate(${turns * 90}deg)`,
              }}
            />
          </div>
        )}
      </div>
    </section>
  );
}
