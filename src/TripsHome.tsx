import { useCallback, useEffect, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { NewTripModal } from "./NewTripModal";
import {
  errorMessage,
  type LoadedTrip,
  type RootStatus,
  type TripSummary,
} from "./types";

export function TripsHome({ onOpen }: { onOpen: (trip: LoadedTrip) => void }) {
  const [root, setRoot] = useState<RootStatus | null>(null);
  const [trips, setTrips] = useState<TripSummary[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [rootInput, setRootInput] = useState("");
  const [editingRoot, setEditingRoot] = useState(false);
  const [showNewTrip, setShowNewTrip] = useState(false);
  /** The trip whose "Trip Settings" form is open. */
  const [settingsFor, setSettingsFor] = useState<TripSummary | null>(null);

  const fail = useCallback((e: unknown) => setError(errorMessage(e)), []);

  const applyRoot = useCallback(
    (status: RootStatus) => {
      setRoot(status);
      setError(null);
      if (status.exists)
        invoke<TripSummary[]>("list_trips").then(setTrips).catch(fail);
      else setTrips([]);
    },
    [fail],
  );

  useEffect(() => {
    invoke<RootStatus>("get_trips_root").then(applyRoot).catch(fail);
  }, [applyRoot, fail]);

  function saveRoot(event: FormEvent) {
    event.preventDefault();
    invoke<RootStatus>("set_trips_root", { path: rootInput })
      .then((status) => {
        setEditingRoot(false);
        applyRoot(status);
      })
      .catch(fail);
  }

  const choosingRoot = root !== null && (!root.path || editingRoot);

  return (
    <main className="home">
      <header className="topbar">
        <h1 className="text-page-title grow">TripTally</h1>
        {root?.exists && !choosingRoot && (
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => setShowNewTrip(true)}
          >
            + New Trip
          </button>
        )}
      </header>

      {error && (
        <p role="alert" className="banner banner-danger">
          {error}
        </p>
      )}

      {choosingRoot && (
        <form className="card" onSubmit={saveRoot}>
          <h2 className="text-page-title">Choose your trips folder</h2>
          <p>
            TripTally keeps each trip in its own folder inside one trips
            folder. Put that folder in Google Drive so your laptop and desktop
            see the same trips.
          </p>
          <div className="field">
            <div className="row">
              <label className="field block grow">
                <span className="text-label">Trips folder path</span>
                <input
                  className="input"
                  value={rootInput}
                  aria-describedby="root-hint"
                  onChange={(e) => setRootInput(e.target.value)}
                />
              </label>
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() =>
                  // Rust opens the system folder picker; null means it was cancelled.
                  invoke<string | null>("pick_folder")
                    .then((path) => path && setRootInput(path))
                    .catch(fail)
                }
              >
                Browse…
              </button>
            </div>
            <span id="root-hint" className="text-caption">
              Pick the folder with Browse, or paste its full path, for example
              G:\My Drive\Trips
            </span>
          </div>
          <div className="row">
            <button type="submit" className="btn btn-primary">
              Use this folder
            </button>
            {editingRoot && (
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => setEditingRoot(false)}
              >
                Cancel
              </button>
            )}
          </div>
        </form>
      )}

      {root?.path && !choosingRoot && (
        <>
          {/* One line on the desk, not a panel: the folder is where the trips are, not a thing to work on. */}
          <section className="row folder-line">
            <h2 className="text-section-heading">
              Google Drive trips folder
            </h2>
            <p className="text-figure grow">{root.path}</p>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => {
                setRootInput(root.path ?? "");
                setEditingRoot(true);
              }}
            >
              Change
            </button>
          </section>

          {!root.exists && (
            <p role="alert" className="banner banner-warning">
              <span aria-hidden="true">⚠ </span>
              Trips folder not found. Check that Google Drive is running, or
              choose a different folder.
            </p>
          )}

          <section className="card card-manila">
            <h2 className="text-section-heading">Trips</h2>
            {trips.length === 0 ? (
              <p>No trips yet.</p>
            ) : (
              <ul>
                {trips.map((trip, index) => (
                  <li key={trip.trip_path} className="row">
                    <button
                      type="button"
                      className="list-row"
                      onClick={() =>
                        invoke<LoadedTrip>("open_trip", {
                          tripPath: trip.trip_path,
                        })
                          .then(onOpen)
                          .catch(fail)
                      }
                    >
                      <span id={`trip-name-${index}`} className="grow">
                        {trip.name}
                      </span>
                      <span className="text-figure">
                        {trip.start_date} to {trip.end_date}
                      </span>
                      <span className="badge badge-ruleset">{trip.ruleset}</span>
                      <span className="text-caption">
                        {trip.receipt_count}{" "}
                        {trip.receipt_count === 1 ? "receipt" : "receipts"}
                      </span>
                    </button>
                    {/* Every row's button reads "Trip Settings"; the description says whose. */}
                    <button
                      type="button"
                      className="btn btn-ghost fixed"
                      aria-describedby={`trip-name-${index}`}
                      onClick={() => setSettingsFor(trip)}
                    >
                      Trip Settings
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}

      {showNewTrip && root && (
        <NewTripModal
          onClose={() => setShowNewTrip(false)}
          onCreated={() => {
            setShowNewTrip(false);
            applyRoot(root);
          }}
        />
      )}
      {settingsFor && root && (
        <NewTripModal
          onClose={() => setSettingsFor(null)}
          editing={{
            tripPath: settingsFor.trip_path,
            trip: {
              name: settingsFor.name,
              start_date: settingsFor.start_date,
              end_date: settingsFor.end_date,
              location: settingsFor.location,
              ruleset: settingsFor.ruleset,
              lodging_cap_cents: settingsFor.lodging_cap_cents,
              lodging_caps_by_month: settingsFor.lodging_caps_by_month,
              mie_cap_cents: settingsFor.mie_cap_cents,
              default_payment_method: settingsFor.default_payment_method,
            },
            onSaved: () => {
              setSettingsFor(null);
              applyRoot(root);
            },
          }}
        />
      )}
    </main>
  );
}
