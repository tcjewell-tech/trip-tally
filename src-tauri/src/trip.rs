//! Trip workspaces on disk: `trip.json`, receipt ingestion into `raw/`, and the
//! check that stops one PC from overwriting a change synced from the other.
//! No Tauri types here; `lib.rs` wraps these functions in commands.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const TRIP_FILE: &str = "trip.json";
pub const RAW_DIR: &str = "raw";
const RECEIPT_EXTENSIONS: [&str; 5] = ["pdf", "jpg", "jpeg", "png", "heic"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Ruleset {
    Jtr,
    Ftr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentMethod {
    Gtcc,
    Personal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptStatus {
    Pending,
    Parsing,
    NeedsReview,
    Verified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptItem {
    pub id: String,
    pub original_filename: String,
    /// Relative to the trip folder, always with a forward slash: `raw/taxi.pdf`.
    pub relative_path: String,
    pub status: ReceiptStatus,
    pub ingested_at_ms: u64,
}

/// The contents of `trip.json`. Money is whole cents so it never passes through a float.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TripWorkspace {
    pub id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub location: String,
    pub ruleset: Ruleset,
    pub lodging_cap_cents: u64,
    pub mie_cap_cents: u64,
    pub default_payment_method: PaymentMethod,
    pub receipts: Vec<ReceiptItem>,
}

/// What the New Trip form sends.
#[derive(Debug, Clone, Deserialize)]
pub struct NewTrip {
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub location: String,
    pub ruleset: Ruleset,
    pub lodging_cap_cents: u64,
    pub mie_cap_cents: u64,
    pub default_payment_method: PaymentMethod,
}

#[derive(Debug, Clone, Serialize)]
pub struct TripSummary {
    pub trip_path: String,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub ruleset: Ruleset,
    pub receipt_count: usize,
}

/// Sent to the frontend as `{ "kind": "...", ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
pub enum TripError {
    Invalid {
        message: String,
    },
    Io {
        message: String,
    },
    /// `trip.json` on disk is not the version this app loaded.
    SyncConflict {
        expected_ms: u64,
        found_ms: u64,
    },
}

impl From<io::Error> for TripError {
    fn from(e: io::Error) -> Self {
        TripError::Io {
            message: e.to_string(),
        }
    }
}

impl From<serde_json::Error> for TripError {
    fn from(e: serde_json::Error) -> Self {
        invalid(format!("trip.json could not be read: {e}"))
    }
}

pub fn invalid(message: impl Into<String>) -> TripError {
    TripError::Invalid {
        message: message.into(),
    }
}

fn modified_ms(path: &Path) -> io::Result<u64> {
    let modified = fs::metadata(path)?.modified()?;
    Ok(modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64))
}

fn is_receipt_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| RECEIPT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Trip name with anything Windows cannot put in a folder name replaced.
fn folder_name(trip_name: &str) -> String {
    let safe: String = trip_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    safe.trim().to_string()
}

/// Creates `<root>/<trip name>/` with a `raw/` folder and the first `trip.json`.
pub fn create_trip(root: &Path, new: NewTrip, now_ms: u64) -> Result<PathBuf, TripError> {
    let name = new.name.trim();
    let folder = folder_name(name);
    if folder.is_empty() {
        return Err(invalid("Trip name is required."));
    }
    if !is_iso_date(&new.start_date) || !is_iso_date(&new.end_date) {
        return Err(invalid("Dates must look like 2026-01-31."));
    }
    if new.end_date < new.start_date {
        return Err(invalid("End date is before start date."));
    }

    let trip_path = root.join(folder);
    fs::create_dir(&trip_path).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => invalid("A trip folder with that name already exists."),
        _ => e.into(),
    })?;
    fs::create_dir(trip_path.join(RAW_DIR))?;
    let trip = TripWorkspace {
        id: format!("trip-{now_ms:x}"),
        name: name.to_string(),
        start_date: new.start_date,
        end_date: new.end_date,
        location: new.location.trim().to_string(),
        ruleset: new.ruleset,
        lodging_cap_cents: new.lodging_cap_cents,
        mie_cap_cents: new.mie_cap_cents,
        default_payment_method: new.default_payment_method,
        receipts: Vec::new(),
    };
    write_trip(&trip_path, &trip)?;
    Ok(trip_path)
}

/// Every folder directly under `root` that holds a readable `trip.json`, newest trip first.
pub fn list_trips(root: &Path) -> Result<Vec<TripSummary>, TripError> {
    let mut trips = Vec::new();
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if let Ok((trip, _)) = load_trip(&path) {
            trips.push(TripSummary {
                trip_path: path.to_string_lossy().into_owned(),
                name: trip.name,
                start_date: trip.start_date,
                end_date: trip.end_date,
                ruleset: trip.ruleset,
                receipt_count: trip.receipts.len(),
            });
        }
    }
    trips.sort_by(|a, b| b.start_date.cmp(&a.start_date));
    Ok(trips)
}

/// Returns the trip and the modified time of the `trip.json` it came from.
pub fn load_trip(trip_path: &Path) -> Result<(TripWorkspace, u64), TripError> {
    let file = trip_path.join(TRIP_FILE);
    // Time first, then contents: if a sync lands in between, the next save
    // reports a conflict instead of missing one.
    let last_modified_ms = modified_ms(&file)?;
    let trip = serde_json::from_str(&fs::read_to_string(&file)?)?;
    Ok((trip, last_modified_ms))
}

fn check_unchanged(trip_path: &Path, expected_ms: u64) -> Result<(), TripError> {
    let found_ms = modified_ms(&trip_path.join(TRIP_FILE))?;
    if found_ms == expected_ms {
        Ok(())
    } else {
        Err(TripError::SyncConflict {
            expected_ms,
            found_ms,
        })
    }
}

/// Writes through a temp file so a crash cannot leave a half-written `trip.json`.
fn write_trip(trip_path: &Path, trip: &TripWorkspace) -> Result<u64, TripError> {
    let file = trip_path.join(TRIP_FILE);
    let temp = trip_path.join("trip.json.tmp");
    fs::write(&temp, serde_json::to_string_pretty(trip)?)?;
    fs::rename(&temp, &file)?;
    Ok(modified_ms(&file)?)
}

/// Saves only if `trip.json` is still the version that was loaded. Returns the new modified time.
pub fn save_trip(
    trip_path: &Path,
    trip: &TripWorkspace,
    expected_ms: u64,
) -> Result<u64, TripError> {
    check_unchanged(trip_path, expected_ms)?;
    write_trip(trip_path, trip)
}

/// Overwrites `trip.json` after copying the version on disk to a backup file.
/// Returns the new modified time and the backup's file name.
pub fn force_save_trip_with_backup(
    trip_path: &Path,
    trip: &TripWorkspace,
    now_ms: u64,
) -> Result<(u64, String), TripError> {
    let backup = format!("trip.backup-{now_ms}.json");
    fs::copy(trip_path.join(TRIP_FILE), trip_path.join(&backup))?;
    Ok((write_trip(trip_path, trip)?, backup))
}

/// Copies `source` into `raw` as `name`, or `name_2`, `name_3`... if that name is taken.
fn copy_without_overwrite(source: &Path, raw: &Path, name: &str) -> io::Result<String> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut attempt = 1;
    loop {
        let candidate = if attempt == 1 {
            name.to_string()
        } else {
            format!("{stem}_{attempt}.{extension}")
        };
        let target_path = raw.join(&candidate);
        // create_new fails if the file exists, so nothing is ever overwritten.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target_path)
        {
            Ok(mut target) => {
                let copied =
                    File::open(source).and_then(|mut from| io::copy(&mut from, &mut target));
                if let Err(e) = copied {
                    drop(target);
                    let _ = fs::remove_file(&target_path);
                    return Err(e);
                }
                return Ok(candidate);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(e) => return Err(e),
        }
    }
}

/// A receipt file in `raw/`: (stored name, original name).
type RawFile = (String, String);

/// Copies receipt files into `<trip>/raw/`. Returns `(stored name, original name)`
/// for each receipt, and the names of the files it ignored.
fn copy_into_raw(trip_path: &Path, sources: &[PathBuf]) -> io::Result<(Vec<RawFile>, Vec<String>)> {
    let raw = trip_path.join(RAW_DIR);
    fs::create_dir_all(&raw)?;
    let raw_canonical = fs::canonicalize(&raw)?;
    let mut copied = Vec::new();
    let mut ignored = Vec::new();
    for source in sources {
        let Some(name) = source.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !source.is_file() || !is_receipt_file(name) {
            ignored.push(name.to_string());
            continue;
        }
        // Dragged out of raw/ itself: it is already in place, so do not duplicate it.
        let already_in_raw = source
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok())
            .is_some_and(|parent| parent == raw_canonical);
        let stored = if already_in_raw {
            name.to_string()
        } else {
            copy_without_overwrite(source, &raw, name)?
        };
        copied.push((stored, name.to_string()));
    }
    Ok((copied, ignored))
}

/// Adds a `Pending` receipt for each file the trip does not list yet. Returns how many were added.
fn register_receipts(trip: &mut TripWorkspace, files: &[RawFile], now_ms: u64) -> usize {
    let mut added = 0;
    for (stored, original) in files {
        let relative_path = format!("{RAW_DIR}/{stored}");
        if trip
            .receipts
            .iter()
            .any(|r| r.relative_path == relative_path)
        {
            continue;
        }
        trip.receipts.push(ReceiptItem {
            id: format!("r-{now_ms:x}-{}", trip.receipts.len()),
            original_filename: original.clone(),
            relative_path,
            status: ReceiptStatus::Pending,
            ingested_at_ms: now_ms,
        });
        added += 1;
    }
    added
}

/// Drag-and-drop ingestion: copy into `raw/`, register as `Pending`, save.
/// Returns the updated trip and the names of the files it ignored.
pub fn ingest_receipt_files(
    trip_path: &Path,
    sources: &[PathBuf],
    last_modified_ms: &mut u64,
    now_ms: u64,
) -> Result<(TripWorkspace, Vec<String>), TripError> {
    // Checked before copying so a conflict leaves raw/ untouched.
    check_unchanged(trip_path, *last_modified_ms)?;
    let (mut trip, _) = load_trip(trip_path)?;
    let (copied, ignored) = copy_into_raw(trip_path, sources)?;
    if register_receipts(&mut trip, &copied, now_ms) > 0 {
        *last_modified_ms = save_trip(trip_path, &trip, *last_modified_ms)?;
    }
    Ok((trip, ignored))
}

/// What the folder watcher saw on its previous poll: file name to (size, modified ms).
pub type Seen = HashMap<String, (u64, u64)>;

/// Receipt files in `raw/` that the trip does not list and that have not changed
/// since the previous poll, so a file Google Drive is still writing is left alone.
fn stable_new_files(
    trip_path: &Path,
    trip: &TripWorkspace,
    seen: &mut Seen,
) -> io::Result<Vec<String>> {
    let mut current = Seen::new();
    let mut stable = Vec::new();
    for entry in fs::read_dir(trip_path.join(RAW_DIR))? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let metadata = entry.metadata()?;
        let relative_path = format!("{RAW_DIR}/{name}");
        if !metadata.is_file()
            || metadata.len() == 0
            || !is_receipt_file(&name)
            || trip
                .receipts
                .iter()
                .any(|r| r.relative_path == relative_path)
        {
            continue;
        }
        let stamp = (metadata.len(), modified_ms(&entry.path())?);
        if seen.get(&name) == Some(&stamp) {
            stable.push(name.clone());
        }
        current.insert(name, stamp);
    }
    *seen = current;
    stable.sort();
    Ok(stable)
}

/// One folder-watcher poll. `Ok(Some(trip))` when new receipts were registered and
/// saved, `Ok(None)` when nothing changed, `Err(SyncConflict)` when `trip.json`
/// itself changed on disk.
pub fn poll_once(
    trip_path: &Path,
    last_modified_ms: &mut u64,
    seen: &mut Seen,
    now_ms: u64,
) -> Result<Option<TripWorkspace>, TripError> {
    check_unchanged(trip_path, *last_modified_ms)?;
    let (mut trip, _) = load_trip(trip_path)?;
    let files: Vec<RawFile> = stable_new_files(trip_path, &trip, seen)?
        .into_iter()
        .map(|name| (name.clone(), name))
        .collect();
    if register_receipts(&mut trip, &files, now_ms) == 0 {
        return Ok(None);
    }
    *last_modified_ms = save_trip(trip_path, &trip, *last_modified_ms)?;
    Ok(Some(trip))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// A fresh folder under the OS temp folder, removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(test: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("triptally-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn new_trip(name: &str) -> NewTrip {
        NewTrip {
            name: name.to_string(),
            start_date: "2026-01-12".to_string(),
            end_date: "2026-01-16".to_string(),
            location: "Test City".to_string(),
            ruleset: Ruleset::Jtr,
            lodging_cap_cents: 10_000,
            mie_cap_cents: 5_000,
            default_payment_method: PaymentMethod::Gtcc,
        }
    }

    /// Stands in for Google Drive syncing a newer `trip.json` from the other PC.
    fn touch_from_another_pc(trip_path: &Path) {
        let file = OpenOptions::new()
            .write(true)
            .open(trip_path.join(TRIP_FILE))
            .unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(60))
            .unwrap();
    }

    #[test]
    fn create_trip_makes_the_folder_raw_and_trip_json() {
        let root = TempDir::new("create");
        let trip_path = create_trip(&root.0, new_trip("  Winter: Course  "), 1000).unwrap();

        assert_eq!(trip_path, root.0.join("Winter_ Course"));
        assert!(trip_path.join(RAW_DIR).is_dir());
        let (trip, _) = load_trip(&trip_path).unwrap();
        assert_eq!(trip.name, "Winter: Course");
        assert_eq!(trip.id, "trip-3e8");
        assert!(trip.receipts.is_empty());
    }

    #[test]
    fn create_trip_rejects_bad_input() {
        let root = TempDir::new("reject");
        let is_invalid = |trip| {
            matches!(
                create_trip(&root.0, trip, 1),
                Err(TripError::Invalid { .. })
            )
        };

        assert!(is_invalid(new_trip("   ")));
        assert!(is_invalid(NewTrip {
            end_date: "2026-01-11".to_string(),
            ..new_trip("Backwards")
        }));
        assert!(is_invalid(NewTrip {
            start_date: "Jan 12".to_string(),
            ..new_trip("Bad date")
        }));
        create_trip(&root.0, new_trip("Twice"), 1).unwrap();
        assert!(is_invalid(new_trip("Twice")));
    }

    #[test]
    fn trip_json_round_trips() {
        let root = TempDir::new("roundtrip");
        let trip_path = create_trip(&root.0, new_trip("Round trip"), 1).unwrap();
        let (mut trip, loaded_ms) = load_trip(&trip_path).unwrap();
        trip.ruleset = Ruleset::Ftr;
        trip.default_payment_method = PaymentMethod::Personal;
        trip.receipts.push(ReceiptItem {
            id: "r-1-0".to_string(),
            original_filename: "taxi.pdf".to_string(),
            relative_path: "raw/taxi.pdf".to_string(),
            status: ReceiptStatus::NeedsReview,
            ingested_at_ms: 42,
        });

        save_trip(&trip_path, &trip, loaded_ms).unwrap();

        assert_eq!(load_trip(&trip_path).unwrap().0, trip);
        // The file is read by people and by the other PC, so pin its spelling.
        let text = fs::read_to_string(trip_path.join(TRIP_FILE)).unwrap();
        for expected in [
            r#""ruleset": "FTR""#,
            r#""status": "NeedsReview""#,
            r#""lodging_cap_cents": 10000"#,
            r#""default_payment_method": "Personal""#,
        ] {
            assert!(text.contains(expected), "{expected} missing from {text}");
        }
    }

    #[test]
    fn ingest_suffixes_colliding_names_and_never_overwrites() {
        let root = TempDir::new("collide");
        let trip_path = create_trip(&root.0, new_trip("Collide"), 1).unwrap();
        let (_, mut ms) = load_trip(&trip_path).unwrap();
        let inbox = root.0.join("inbox");
        fs::create_dir(&inbox).unwrap();
        let source = inbox.join("receipt.pdf");

        for contents in ["first", "second", "third"] {
            fs::write(&source, contents).unwrap();
            ingest_receipt_files(&trip_path, &[source.clone()], &mut ms, 7).unwrap();
        }

        let raw = trip_path.join(RAW_DIR);
        assert_eq!(
            fs::read_to_string(raw.join("receipt.pdf")).unwrap(),
            "first"
        );
        assert_eq!(
            fs::read_to_string(raw.join("receipt_2.pdf")).unwrap(),
            "second"
        );
        assert_eq!(
            fs::read_to_string(raw.join("receipt_3.pdf")).unwrap(),
            "third"
        );
        let (trip, _) = load_trip(&trip_path).unwrap();
        let paths: Vec<_> = trip
            .receipts
            .iter()
            .map(|r| r.relative_path.as_str())
            .collect();
        assert_eq!(
            paths,
            ["raw/receipt.pdf", "raw/receipt_2.pdf", "raw/receipt_3.pdf"]
        );
        assert!(trip.receipts.iter().all(|r| {
            r.original_filename == "receipt.pdf" && r.status == ReceiptStatus::Pending
        }));
    }

    #[test]
    fn ingest_ignores_unsupported_files_and_does_not_duplicate_files_already_in_raw() {
        let root = TempDir::new("ignore");
        let trip_path = create_trip(&root.0, new_trip("Ignore"), 1).unwrap();
        let (_, mut ms) = load_trip(&trip_path).unwrap();
        let notes = root.0.join("notes.txt");
        let scan = root.0.join("SCAN.JPG");
        let in_raw = trip_path.join(RAW_DIR).join("phone.heic");
        for file in [&notes, &scan, &in_raw] {
            fs::write(file, "x").unwrap();
        }
        let sources = [notes, scan, in_raw, root.0.clone()];

        let (trip, ignored) = ingest_receipt_files(&trip_path, &sources, &mut ms, 7).unwrap();

        let folder = root.0.file_name().unwrap().to_str().unwrap().to_string();
        assert_eq!(ignored, ["notes.txt".to_string(), folder]);
        let paths: Vec<_> = trip
            .receipts
            .iter()
            .map(|r| r.relative_path.as_str())
            .collect();
        assert_eq!(paths, ["raw/SCAN.JPG", "raw/phone.heic"]);
        assert_eq!(fs::read_dir(trip_path.join(RAW_DIR)).unwrap().count(), 2);
    }

    #[test]
    fn save_reports_a_sync_conflict_and_force_save_keeps_a_backup() {
        let root = TempDir::new("conflict");
        let trip_path = create_trip(&root.0, new_trip("Conflict"), 1).unwrap();
        let (mut trip, loaded_ms) = load_trip(&trip_path).unwrap();
        let on_disk = fs::read_to_string(trip_path.join(TRIP_FILE)).unwrap();
        trip.location = "Mine".to_string();

        touch_from_another_pc(&trip_path);

        let Err(TripError::SyncConflict {
            expected_ms,
            found_ms,
        }) = save_trip(&trip_path, &trip, loaded_ms)
        else {
            panic!("expected a sync conflict");
        };
        assert_eq!(expected_ms, loaded_ms);
        assert!(found_ms > loaded_ms);
        assert_eq!(
            fs::read_to_string(trip_path.join(TRIP_FILE)).unwrap(),
            on_disk
        );
        let mut ms = loaded_ms;
        assert!(matches!(
            ingest_receipt_files(&trip_path, &[], &mut ms, 7),
            Err(TripError::SyncConflict { .. })
        ));

        let (new_ms, backup) = force_save_trip_with_backup(&trip_path, &trip, 99).unwrap();

        assert_eq!(backup, "trip.backup-99.json");
        assert_eq!(
            fs::read_to_string(trip_path.join(&backup)).unwrap(),
            on_disk
        );
        assert_eq!(load_trip(&trip_path).unwrap(), (trip, new_ms));
    }

    #[test]
    fn poll_registers_a_new_file_once_it_stops_changing() {
        let root = TempDir::new("poll");
        let trip_path = create_trip(&root.0, new_trip("Poll"), 1).unwrap();
        let (_, mut ms) = load_trip(&trip_path).unwrap();
        let mut seen = Seen::new();
        let raw = trip_path.join(RAW_DIR);
        fs::write(raw.join("from-phone.png"), "image").unwrap();
        fs::write(raw.join("still-empty.pdf"), "").unwrap();
        fs::write(raw.join("desktop.ini"), "junk").unwrap();

        // First sighting: it may still be syncing, so wait one more poll.
        assert!(
            poll_once(&trip_path, &mut ms, &mut seen, 5)
                .unwrap()
                .is_none()
        );
        let trip = poll_once(&trip_path, &mut ms, &mut seen, 6)
            .unwrap()
            .unwrap();
        assert_eq!(trip.receipts.len(), 1);
        assert_eq!(trip.receipts[0].relative_path, "raw/from-phone.png");
        assert_eq!(trip.receipts[0].status, ReceiptStatus::Pending);
        assert_eq!(load_trip(&trip_path).unwrap(), (trip, ms));
        assert!(
            poll_once(&trip_path, &mut ms, &mut seen, 7)
                .unwrap()
                .is_none()
        );

        touch_from_another_pc(&trip_path);
        assert!(matches!(
            poll_once(&trip_path, &mut ms, &mut seen, 8),
            Err(TripError::SyncConflict { .. })
        ));
    }

    #[test]
    fn list_trips_skips_folders_without_a_trip_json() {
        let root = TempDir::new("list");
        fs::create_dir(root.0.join("Not a trip")).unwrap();
        create_trip(&root.0, new_trip("Earlier"), 1).unwrap();
        let later = NewTrip {
            start_date: "2026-03-01".to_string(),
            end_date: "2026-03-02".to_string(),
            ..new_trip("Later")
        };
        create_trip(&root.0, later, 2).unwrap();

        let names: Vec<_> = list_trips(&root.0)
            .unwrap()
            .into_iter()
            .map(|t| t.name)
            .collect();

        assert_eq!(names, ["Later", "Earlier"]);
    }
}
