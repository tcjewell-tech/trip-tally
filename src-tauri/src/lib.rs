mod bundle;
mod export;
mod extract;
mod per_diem;
mod rules_engine;
mod trip;

use bundle::BundleReport;
use export::{ExportFormat, Exported};
use per_diem::PerDiemLookup;
use rules_engine::{ComplianceReport, RulesFile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use trip::{NewTrip, ReceiptItem, ReceiptStatus, TripError, TripSummary, TripWorkspace, invalid};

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
    /// Where the last export was written, for "Open Exports Folder".
    last_export_folder: Option<PathBuf>,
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

/// The open trip, if it is the one at `trip_path`.
fn open_at<'a>(inner: &'a mut Inner, trip_path: &str) -> Result<&'a mut OpenTrip, TripError> {
    inner
        .open
        .as_mut()
        .filter(|open| open.path == Path::new(trip_path))
        .ok_or_else(no_open_trip)
}

fn no_open_trip() -> TripError {
    invalid("No trip is open.")
}

/// A trip folder directly inside the trips folder: the only place the frontend may point at.
fn trip_dir(app: &AppHandle, trip_path: &str) -> Result<PathBuf, TripError> {
    let path = PathBuf::from(trip_path);
    if !trip::is_direct_child(&require_root(app)?, &path) {
        return Err(invalid("That trip is not in the trips folder."));
    }
    Ok(path)
}

#[tauri::command]
fn get_trips_root(app: AppHandle) -> Result<RootStatus, TripError> {
    Ok(root_status(trips_root(&app)?))
}

/// Opens the system folder picker over the app window. `None` if it is cancelled.
// async so it runs off the main thread, where a blocking dialog would freeze the window.
#[tauri::command]
async fn pick_folder(window: WebviewWindow, title: Option<String>) -> Option<String> {
    let folder = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(title.unwrap_or_else(|| "Choose your trips folder".to_string()))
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
    let path = trip_dir(&app, &trip_path)?;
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

/// Saves the Trip Settings form: for the open trip, or from Trips Home for one
/// that is not open. Either way a change synced from the other PC is not overwritten.
#[tauri::command]
fn update_trip_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    trip_path: String,
    trip_config: NewTrip,
) -> Result<LoadedTrip, TripError> {
    let path = trip_dir(&app, &trip_path)?;
    let mut inner = lock(&state);
    let mut open = inner.open.as_mut().filter(|open| open.path == path);
    let expected_ms = open.as_ref().map(|open| open.last_modified_ms);
    let (trip, last_modified_ms) = trip::update_trip_setup(&path, trip_config, expected_ms)?;
    if let Some(open) = open.as_mut() {
        open.last_modified_ms = last_modified_ms;
    }
    Ok(LoadedTrip {
        trip_path,
        trip,
        last_modified_ms,
    })
}

/// Checks the saved trip against its ruleset: compliance flags, split
/// disbursement and the M&IE allowance. Nothing is written.
// async so looking for each receipt file on a slow Drive folder happens off the main thread.
#[tauri::command]
async fn evaluate_trip_compliance(
    app: AppHandle,
    trip_path: String,
) -> Result<ComplianceReport, TripError> {
    let path = trip_dir(&app, &trip_path)?;
    Ok(checked_trip(&path)?.1)
}

/// The saved trip, the engine's check of it, and the rules the check used.
fn checked_trip(path: &Path) -> Result<(TripWorkspace, ComplianceReport, RulesFile), TripError> {
    let rules = rules_engine::parse_rules(rules_engine::DEFAULT_RULES).map_err(invalid)?;
    let (trip, _) = trip::load_trip(path)?;
    // The engine may not touch the disk, so the missing files are found here.
    let missing_files: Vec<String> = trip
        .receipts
        .iter()
        .filter(|receipt| trip::receipt_file_is_missing(path, &receipt.relative_path))
        .map(|receipt| receipt.id.clone())
        .collect();
    let report = rules_engine::evaluate(&trip, &rules, &missing_files);
    Ok((trip, report, rules))
}

/// Writes the DTS spreadsheet for the saved trip: an `.xlsx` file, a `.csv`
/// file, or both. They go into the trip's `exports/` folder unless
/// `output_path` names another folder. `export_date` is today on this PC as
/// `YYYY-MM-DD`, for the file name; the window sends it because Rust's
/// standard library only knows the date in UTC. The trip itself is not changed.
// async so building the files and writing to a slow Drive folder happen off the main thread.
#[tauri::command]
async fn export_trip_spreadsheet(
    app: AppHandle,
    state: State<'_, AppState>,
    trip_path: String,
    format: ExportFormat,
    output_path: Option<String>,
    export_date: String,
) -> Result<Exported, TripError> {
    let path = trip_dir(&app, &trip_path)?;
    let (trip, report, rules) = checked_trip(&path)?;
    let sheets = export::build(&trip, &report, rules.for_ruleset(trip.ruleset));
    let exported = export::save(
        &path,
        &trip.name,
        &sheets,
        format,
        output_path.as_deref().map(Path::new),
        &export_date,
    )?;
    lock(&state).last_export_folder = Some(PathBuf::from(&exported.folder));
    Ok(exported)
}

/// Opens the folder the last export went to in File Explorer. It takes no path
/// from the window, so it can only ever open a folder this app just wrote to.
#[tauri::command]
fn open_exports_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), TripError> {
    let folder = lock(&state)
        .last_export_folder
        .clone()
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| invalid("The exports folder was not found. Export again to make it."))?;
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(|e| TripError::Io {
            message: e.to_string(),
        })
}

/// Copies the saved trip's receipts into its `dts-upload/` folder under
/// upload-ready names. Verified receipts always go in; the rest only with
/// `include_unverified`. Nothing in `raw/` and nothing in `trip.json` changes.
// async so copying on a slow Drive folder happens off the main thread.
#[tauri::command]
async fn build_receipt_bundle(
    app: AppHandle,
    trip_path: String,
    include_unverified: bool,
) -> Result<BundleReport, TripError> {
    let path = trip_dir(&app, &trip_path)?;
    let (trip, report, _) = checked_trip(&path)?;
    bundle::write(&path, bundle::plan(&trip, &report, include_unverified))
}

/// Opens a trip's `dts-upload/` folder in File Explorer. The window names the
/// trip, never the folder, so this can only open that one folder of a real trip.
#[tauri::command]
fn open_bundle_folder(app: AppHandle, trip_path: String) -> Result<(), TripError> {
    let folder = trip_dir(&app, &trip_path)?.join(bundle::BUNDLE_DIR);
    if !folder.is_dir() {
        return Err(invalid(
            "The dts-upload folder was not found. Build the bundle again to make it.",
        ));
    }
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(|e| TripError::Io {
            message: e.to_string(),
        })
}

/// Looks up the lodging and M&IE rates for a ZIP code from GSA, for the trip
/// form to fill in. Lower 48 states and DC only. Nothing is saved.
#[tauri::command]
async fn lookup_per_diem(
    zip: String,
    start_date: String,
    end_date: String,
) -> Result<PerDiemLookup, TripError> {
    let zip = zip.trim();
    if !per_diem::is_zip(zip) {
        return Err(invalid("Enter a 5-digit ZIP code."));
    }
    let year = per_diem::fiscal_year(&start_date)
        .ok_or_else(|| invalid("Enter the trip's start date first."))?;
    let api_key = extract::key_named("GSA_API_KEY").ok_or_else(|| TripError::MissingApiKey {
        message: "No GSA API key was found. Add a line GSA_API_KEY=your key to the .env file in the project folder, then restart TripTally. You can still type the caps in by hand.".to_string(),
    })?;
    let body = per_diem::fetch(&api_key, zip, year)
        .await
        .map_err(invalid)?;
    per_diem::lookup_from_response(&body, &start_date, &end_date).map_err(invalid)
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
    let open = open_at(&mut inner, &trip_path)?;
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

/// Sends one receipt to Claude and stores what it read. A failed parse is kept
/// on the receipt as `extraction_error`, so manual entry still works; only a
/// missing API key, a sync conflict, or a disk error comes back as `Err`.
#[tauri::command]
async fn extract_receipt(
    app: AppHandle,
    state: State<'_, AppState>,
    trip_path: String,
    receipt_id: String,
) -> Result<LoadedTrip, TripError> {
    // Checked first, so a missing key leaves the receipt as it was.
    let api_key = extract::api_key().map_err(|e| TripError::MissingApiKey {
        message: e.to_string(),
    })?;

    // The lock is released before the network call: parsing takes many seconds.
    let (file, trip_default) = {
        let mut inner = lock(&state);
        let open = open_at(&mut inner, &trip_path)?;
        let mut job = None;
        let trip = trip::update_receipt(
            &open.path,
            &mut open.last_modified_ms,
            &receipt_id,
            |receipt, trip_default| {
                let file = trip::receipt_file(&open.path, &receipt.relative_path)?;
                job = Some((file, trip_default));
                receipt.status = ReceiptStatus::Parsing;
                Ok(())
            },
        )?;
        let _ = app.emit("trip-updated", loaded(open, trip));
        job.ok_or_else(no_open_trip)?
    };

    let outcome = extract::extract(&api_key, &file, trip_default).await;

    let mut inner = lock(&state);
    let open = open_at(&mut inner, &trip_path)?;
    let trip = trip::update_receipt(
        &open.path,
        &mut open.last_modified_ms,
        &receipt_id,
        |receipt, trip_default| {
            match outcome {
                Ok(extraction) => extraction.apply_to(receipt, trip_default, now_ms()),
                Err(error) => extract::record_error(receipt, &error),
            }
            Ok(())
        },
    )?;
    Ok(loaded(open, trip))
}

#[tauri::command]
fn save_receipt_edits(
    state: State<'_, AppState>,
    trip_path: String,
    receipt_id: String,
    updated_receipt: ReceiptItem,
) -> Result<LoadedTrip, TripError> {
    let mut inner = lock(&state);
    let open = open_at(&mut inner, &trip_path)?;
    let trip = trip::update_receipt(
        &open.path,
        &mut open.last_modified_ms,
        &receipt_id,
        |receipt, _| trip::apply_edits(receipt, updated_receipt),
    )?;
    Ok(loaded(open, trip))
}

/// Writes or clears the owner's reason for claiming one unallowable line. Only
/// that line's note changes, so unsaved work in the line-item editor is not touched.
#[tauri::command]
fn set_line_override(
    state: State<'_, AppState>,
    trip_path: String,
    receipt_id: String,
    line_item_id: String,
    note: Option<String>,
) -> Result<LoadedTrip, TripError> {
    let mut inner = lock(&state);
    let open = open_at(&mut inner, &trip_path)?;
    let trip = trip::update_receipt(
        &open.path,
        &mut open.last_modified_ms,
        &receipt_id,
        |receipt, _| trip::set_override_note(receipt, &line_item_id, note),
    )?;
    Ok(loaded(open, trip))
}

/// Records that a memo will stand in for a receipt whose file is gone, or takes that back.
#[tauri::command]
fn set_missing_receipt_memo(
    state: State<'_, AppState>,
    trip_path: String,
    receipt_id: String,
    memo: bool,
) -> Result<LoadedTrip, TripError> {
    let mut inner = lock(&state);
    let open = open_at(&mut inner, &trip_path)?;
    let trip = trip::update_receipt(
        &open.path,
        &mut open.last_modified_ms,
        &receipt_id,
        |receipt, _| {
            receipt.missing_receipt_memo = memo;
            Ok(())
        },
    )?;
    Ok(loaded(open, trip))
}

/// A receipt's file in the open trip. `receipt_file` keeps it inside `raw/`.
fn open_receipt_file(
    state: &State<'_, AppState>,
    trip_path: &str,
    relative_path: &str,
) -> Result<PathBuf, TripError> {
    let mut inner = lock(state);
    let open = open_at(&mut inner, trip_path)?;
    trip::receipt_file(&open.path, relative_path)
}

/// The bytes of one receipt file, for the viewer. Sent as raw bytes, not JSON.
// async so a large file on a slow Drive folder is read off the main thread.
#[tauri::command]
async fn read_receipt_bytes(
    state: State<'_, AppState>,
    trip_path: String,
    relative_path: String,
) -> Result<tauri::ipc::Response, TripError> {
    let file = open_receipt_file(&state, &trip_path, &relative_path)?;
    let bytes = trip::read_capped(&file, extract::MAX_FILE_BYTES)?.ok_or_else(|| {
        invalid("This file is over 20 MB, too large to show here. Use Open in System Viewer.")
    })?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Opens one receipt file in the program Windows uses for that file type.
#[tauri::command]
fn open_receipt(
    app: AppHandle,
    state: State<'_, AppState>,
    trip_path: String,
    relative_path: String,
) -> Result<(), TripError> {
    let file = open_receipt_file(&state, &trip_path, &relative_path)?;
    app.opener()
        .open_path(file.to_string_lossy(), None::<&str>)
        .map_err(|e| TripError::Io {
            message: e.to_string(),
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
            update_trip_setup,
            lookup_per_diem,
            evaluate_trip_compliance,
            export_trip_spreadsheet,
            open_exports_folder,
            build_receipt_bundle,
            open_bundle_folder,
            close_trip,
            reload_trip,
            save_trip,
            force_save_trip_with_backup,
            ingest_receipt_files,
            extract_receipt,
            save_receipt_edits,
            set_line_override,
            set_missing_receipt_memo,
            read_receipt_bytes,
            open_receipt,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
