mod trip;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use trip::{NewTrip, TripError, TripSummary, TripWorkspace, invalid};

/// How often the folder watcher looks at the open trip's `raw/` folder.
// shortcut: polling, because it needs no new crate and its two-look rule is the
// debounce; switch to the `notify` crate if a 2 to 4 second delay ever matters.
const POLL_INTERVAL: Duration = Duration::from_secs(2);

struct OpenTrip {
    path: PathBuf,
    last_modified_ms: u64,
    /// Changes every time a trip is opened, so an old watcher thread knows to stop.
    session: u64,
}

#[derive(Default)]
struct Inner {
    open: Option<OpenTrip>,
    sessions: u64,
}

#[derive(Default)]
struct AppState(Mutex<Inner>);

fn lock<'a>(state: &'a State<'_, AppState>) -> MutexGuard<'a, Inner> {
    state.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Per-machine settings. They live in the OS app-config folder, never in the repo.
#[derive(Default, Serialize, Deserialize)]
struct Settings {
    trips_root: Option<PathBuf>,
}

#[derive(Serialize)]
struct RootStatus {
    path: Option<String>,
    exists: bool,
}

#[derive(Clone, Serialize)]
struct LoadedTrip {
    trip_path: String,
    trip: TripWorkspace,
    last_modified_ms: u64,
}

#[derive(Serialize)]
struct IngestResult {
    loaded: LoadedTrip,
    ignored: Vec<String>,
}

#[derive(Serialize)]
struct ForceSaved {
    loaded: LoadedTrip,
    backup_file: String,
}

fn settings_file(app: &AppHandle) -> Result<PathBuf, TripError> {
    let dir = app.path().app_config_dir().map_err(|e| TripError::Io {
        message: e.to_string(),
    })?;
    Ok(dir.join("settings.json"))
}

fn trips_root(app: &AppHandle) -> Result<Option<PathBuf>, TripError> {
    // A missing or unreadable settings file just means no folder is chosen yet.
    let text = fs::read_to_string(settings_file(app)?).unwrap_or_default();
    Ok(serde_json::from_str::<Settings>(&text)
        .unwrap_or_default()
        .trips_root)
}

fn require_root(app: &AppHandle) -> Result<PathBuf, TripError> {
    trips_root(app)?.ok_or_else(|| invalid("Choose a trips folder first."))
}

fn root_status(root: Option<PathBuf>) -> RootStatus {
    RootStatus {
        exists: root.as_deref().is_some_and(|r| r.is_dir()),
        path: root.map(|r| r.to_string_lossy().into_owned()),
    }
}

fn loaded(open: &OpenTrip, trip: TripWorkspace) -> LoadedTrip {
    LoadedTrip {
        trip_path: open.path.to_string_lossy().into_owned(),
        trip,
        last_modified_ms: open.last_modified_ms,
    }
}

fn no_open_trip() -> TripError {
    invalid("No trip is open.")
}

#[tauri::command]
fn get_trips_root(app: AppHandle) -> Result<RootStatus, TripError> {
    Ok(root_status(trips_root(&app)?))
}

/// Opens the system folder picker over the app window. `None` if it is cancelled.
// async so it runs off the main thread, where a blocking dialog would freeze the window.
#[tauri::command]
async fn pick_folder(window: WebviewWindow) -> Option<String> {
    let folder = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose your trips folder")
        .blocking_pick_folder()?;
    Some(folder.into_path().ok()?.to_string_lossy().into_owned())
}

#[tauri::command]
fn set_trips_root(app: AppHandle, path: String) -> Result<RootStatus, TripError> {
    let root = PathBuf::from(path.trim());
    if !root.is_absolute() || !root.is_dir() {
        return Err(invalid(
            "That folder was not found. Paste the full path, for example G:\\My Drive\\Trips.",
        ));
    }
    let file = settings_file(&app)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let settings = Settings {
        trips_root: Some(root.clone()),
    };
    fs::write(file, serde_json::to_string_pretty(&settings)?)?;
    Ok(root_status(Some(root)))
}

#[tauri::command]
fn list_trips(app: AppHandle) -> Result<Vec<TripSummary>, TripError> {
    trip::list_trips(&require_root(&app)?)
}

/// Returns the new trip's folder path.
#[tauri::command]
fn create_trip(app: AppHandle, new_trip: NewTrip) -> Result<String, TripError> {
    let trip_path = trip::create_trip(&require_root(&app)?, new_trip, now_ms())?;
    Ok(trip_path.to_string_lossy().into_owned())
}

#[tauri::command]
fn open_trip(
    app: AppHandle,
    state: State<'_, AppState>,
    trip_path: String,
) -> Result<LoadedTrip, TripError> {
    let path = PathBuf::from(trip_path);
    if path.parent() != Some(require_root(&app)?.as_path()) {
        return Err(invalid("That trip is not in the trips folder."));
    }
    let (trip, last_modified_ms) = trip::load_trip(&path)?;

    let mut inner = lock(&state);
    inner.sessions += 1;
    let session = inner.sessions;
    let open = OpenTrip {
        path,
        last_modified_ms,
        session,
    };
    let result = loaded(&open, trip);
    inner.open = Some(open);
    drop(inner);

    std::thread::spawn(move || watch(app, session));
    Ok(result)
}

#[tauri::command]
fn close_trip(state: State<'_, AppState>) {
    lock(&state).open = None;
}

#[tauri::command]
fn reload_trip(state: State<'_, AppState>) -> Result<LoadedTrip, TripError> {
    let mut inner = lock(&state);
    let open = inner.open.as_mut().ok_or_else(no_open_trip)?;
    let (trip, last_modified_ms) = trip::load_trip(&open.path)?;
    open.last_modified_ms = last_modified_ms;
    Ok(loaded(open, trip))
}

#[tauri::command]
fn save_trip(state: State<'_, AppState>, trip: TripWorkspace) -> Result<LoadedTrip, TripError> {
    let mut inner = lock(&state);
    let open = inner.open.as_mut().ok_or_else(no_open_trip)?;
    open.last_modified_ms = trip::save_trip(&open.path, &trip, open.last_modified_ms)?;
    Ok(loaded(open, trip))
}

#[tauri::command]
fn force_save_trip_with_backup(
    state: State<'_, AppState>,
    trip: TripWorkspace,
) -> Result<ForceSaved, TripError> {
    let mut inner = lock(&state);
    let open = inner.open.as_mut().ok_or_else(no_open_trip)?;
    let (last_modified_ms, backup_file) =
        trip::force_save_trip_with_backup(&open.path, &trip, now_ms())?;
    open.last_modified_ms = last_modified_ms;
    Ok(ForceSaved {
        loaded: loaded(open, trip),
        backup_file,
    })
}

#[tauri::command]
fn ingest_receipt_files(
    state: State<'_, AppState>,
    trip_path: String,
    source_paths: Vec<PathBuf>,
) -> Result<IngestResult, TripError> {
    let mut inner = lock(&state);
    let open = inner
        .open
        .as_mut()
        .filter(|open| open.path == Path::new(&trip_path))
        .ok_or_else(no_open_trip)?;
    let (trip, ignored) = trip::ingest_receipt_files(
        &open.path,
        &source_paths,
        &mut open.last_modified_ms,
        now_ms(),
    )?;
    Ok(IngestResult {
        loaded: loaded(open, trip),
        ignored,
    })
}

/// Folder watcher for one opened trip. Tells the frontend when a receipt file
/// shows up in `raw/` (`trip-updated`) or when `trip.json` itself changed on
/// disk (`trip-sync-conflict`). Stops once that trip is closed or replaced.
fn watch(app: AppHandle, session: u64) {
    let mut seen = trip::Seen::new();
    let mut reported_conflict = None;
    loop {
        std::thread::sleep(POLL_INTERVAL);
        let state = app.state::<AppState>();
        let mut inner = lock(&state);
        let Some(open) = inner.open.as_mut().filter(|open| open.session == session) else {
            return;
        };
        match trip::poll_once(&open.path, &mut open.last_modified_ms, &mut seen, now_ms()) {
            Ok(Some(trip)) => {
                let _ = app.emit("trip-updated", loaded(open, trip));
            }
            Err(conflict @ TripError::SyncConflict { found_ms, .. })
                if reported_conflict != Some(found_ms) =>
            {
                reported_conflict = Some(found_ms);
                let _ = app.emit("trip-sync-conflict", conflict);
            }
            // Nothing new, a conflict already reported, or the Drive folder is
            // unreachable right now: look again on the next poll.
            _ => {}
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_trips_root,
            pick_folder,
            set_trips_root,
            list_trips,
            create_trip,
            open_trip,
            close_trip,
            reload_trip,
            save_trip,
            force_save_trip_with_backup,
            ingest_receipt_files,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
