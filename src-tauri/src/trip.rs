//! Trip workspaces on disk: `trip.json`, receipt ingestion into `raw/`, and the
//! check that stops one PC from overwriting a change synced from the other.
//! No Tauri types here; `lib.rs` wraps these functions in commands.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const TRIP_FILE: &str = "trip.json";
pub const RAW_DIR: &str = "raw";
const RECEIPT_EXTENSIONS: [&str; 6] = ["pdf", "jpg", "jpeg", "png", "webp", "heic"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Ruleset {
    Jtr,
    Ftr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentMethod {
    // Written as "GTCC"; trips saved before receipt parsing existed say "Gtcc".
    #[serde(rename = "GTCC", alias = "Gtcc")]
    Gtcc,
    Personal,
}

/// What a receipt itself shows about how it was paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DetectedPaymentMethod {
    #[serde(rename = "GTCC")]
    Gtcc,
    Personal,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptType {
    Lodging,
    RentalCar,
    Airfare,
    Parking,
    Tolls,
    Fuel,
    Meal,
    Transit,
    Baggage,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineCategory {
    Lodging,
    LodgingTax,
    RentalCar,
    RentalCarTax,
    Airfare,
    Parking,
    Tolls,
    Fuel,
    Baggage,
    Transit,
    Meal,
    Alcohol,
    RoomService,
    Valet,
    #[serde(rename = "LDW_CDW")]
    LdwCdw,
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptStatus {
    #[default]
    Pending,
    Parsing,
    NeedsReview,
    Verified,
}

/// One charge on a receipt. Money is whole cents; `total_cents` is always base plus tax.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineItem {
    pub id: String,
    /// `YYYY-MM-DD`, or empty when the receipt shows no date.
    pub date: String,
    pub category: LineCategory,
    pub description: String,
    pub base_cents: i64,
    pub tax_cents: i64,
    pub total_cents: i64,
    pub payment_method: PaymentMethod,
    pub notes: Option<String>,
    /// The owner's reason for claiming a line the rules mark unallowable. A line
    /// with a note here counts as reimbursable (`rules_engine.rs`).
    #[serde(default)]
    pub override_note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptItem {
    pub id: String,
    pub original_filename: String,
    /// Relative to the trip folder, always with a forward slash: `raw/taxi.pdf`.
    pub relative_path: String,
    pub status: ReceiptStatus,
    pub ingested_at_ms: u64,
    // Everything below is filled by parsing or by hand; a trip.json from before
    // receipt parsing has none of it, so each field must be allowed to be missing.
    #[serde(default)]
    pub merchant: Option<String>,
    #[serde(default)]
    pub receipt_date: Option<String>,
    #[serde(default)]
    pub receipt_type: Option<ReceiptType>,
    #[serde(default)]
    pub detected_payment_method: Option<DetectedPaymentMethod>,
    #[serde(default)]
    pub card_last4: Option<String>,
    #[serde(default)]
    pub overall_confidence: Option<Confidence>,
    /// Payment method new line items start with. `None` means the trip's default.
    #[serde(default)]
    pub default_payment_method: Option<PaymentMethod>,
    #[serde(default)]
    pub line_items: Vec<LineItem>,
    /// Why the last parse failed, in words for the owner. Cleared by the next parse.
    #[serde(default)]
    pub extraction_error: Option<String>,
    /// The owner ticked "Missing receipt memo": this receipt's file is gone and
    /// a memo will stand in for it.
    #[serde(default)]
    pub missing_receipt_memo: bool,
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
    // The rest of what the Trip Settings form shows, so Trips Home can open it
    // without opening the trip.
    pub location: String,
    pub lodging_cap_cents: u64,
    pub mie_cap_cents: u64,
    pub default_payment_method: PaymentMethod,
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
    /// Parsing was asked for but there is no Anthropic API key to call with.
    MissingApiKey {
        message: String,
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

pub fn is_receipt_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| RECEIPT_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

pub fn is_iso_date(text: &str) -> bool {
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
pub fn folder_name(trip_name: &str) -> String {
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

/// What the trip form must satisfy, for a new trip and for an edit alike.
fn check_setup(setup: &NewTrip) -> Result<(), TripError> {
    if setup.name.trim().is_empty() {
        return Err(invalid("Trip name is required."));
    }
    if !is_iso_date(&setup.start_date) || !is_iso_date(&setup.end_date) {
        return Err(invalid("Dates must look like 2026-01-31."));
    }
    if setup.end_date < setup.start_date {
        return Err(invalid("End date is before start date."));
    }
    Ok(())
}

/// Creates `<root>/<trip name>/` with a `raw/` folder and the first `trip.json`.
pub fn create_trip(root: &Path, new: NewTrip, now_ms: u64) -> Result<PathBuf, TripError> {
    let name = new.name.trim();
    let folder = folder_name(name);
    if folder.is_empty() {
        return Err(invalid("Trip name is required."));
    }
    check_setup(&new)?;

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

/// Saves the Trip Settings form over an existing trip, keeping its id and
/// receipts. `expected_ms` is the version an open window loaded; without one,
/// the version read here is the one checked. The trip's folder is not renamed.
pub fn update_trip_setup(
    trip_path: &Path,
    setup: NewTrip,
    expected_ms: Option<u64>,
) -> Result<(TripWorkspace, u64), TripError> {
    check_setup(&setup)?;
    let (mut trip, loaded_ms) = load_trip(trip_path)?;
    trip.name = setup.name.trim().to_string();
    trip.start_date = setup.start_date;
    trip.end_date = setup.end_date;
    trip.location = setup.location.trim().to_string();
    trip.ruleset = setup.ruleset;
    trip.lodging_cap_cents = setup.lodging_cap_cents;
    trip.mie_cap_cents = setup.mie_cap_cents;
    trip.default_payment_method = setup.default_payment_method;
    let last_modified_ms = save_trip(trip_path, &trip, expected_ms.unwrap_or(loaded_ms))?;
    Ok((trip, last_modified_ms))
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
                location: trip.location,
                lodging_cap_cents: trip.lodging_cap_cents,
                mie_cap_cents: trip.mie_cap_cents,
                default_payment_method: trip.default_payment_method,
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
            ..ReceiptItem::default()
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

/// Whether `path` is a folder name directly inside `root`, with nothing like
/// `..` that would point somewhere else once the disk resolves it.
pub fn is_direct_child(root: &Path, path: &Path) -> bool {
    // `file_name` is `None` for a path ending in `..`, which `parent` alone lets through.
    path.file_name().is_some() && path.parent() == Some(root)
}

/// The file name in a receipt's `raw/<name>` path, or `None` if the path is
/// anything but a single name directly inside `raw/`.
fn raw_file_name(relative_path: &str) -> Option<&str> {
    let name = relative_path.strip_prefix("raw/")?;
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':']);
    plain.then_some(name)
}

/// True only when the disk says the file is not there. If the folder cannot be
/// read just now (Google Drive offline), the file is not called missing.
pub fn receipt_file_is_missing(trip_path: &Path, relative_path: &str) -> bool {
    // Only a plain file name directly inside raw/ is ever looked up. Anything
    // else (a tampered trip.json could name a network share) is not probed.
    raw_file_name(relative_path)
        .is_some_and(|name| matches!(trip_path.join(RAW_DIR).join(name).try_exists(), Ok(false)))
}

/// Writes the owner's reason for claiming an unallowable line, or clears it
/// with `None` or a blank note. Only that one line changes.
pub fn set_override_note(
    receipt: &mut ReceiptItem,
    line_item_id: &str,
    note: Option<String>,
) -> Result<(), TripError> {
    let line = receipt
        .line_items
        .iter_mut()
        .find(|line| line.id == line_item_id)
        .ok_or_else(|| {
            invalid("That line item is no longer on this receipt. Nothing was changed.")
        })?;
    line.override_note = note
        .map(|note| note.trim().to_string())
        .filter(|note| !note.is_empty());
    Ok(())
}

/// 12950 becomes "$129.50", for messages shown to the owner.
pub fn dollars(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}${}.{:02}", cents / 100, cents % 100)
}

/// Base plus tax in whole cents. `None` only if the sum does not fit.
pub fn line_total(base_cents: i64, tax_cents: i64) -> Option<i64> {
    base_cents.checked_add(tax_cents)
}

/// The file behind a receipt's `relative_path`. Refuses anything that is not a
/// receipt-type file directly inside `<trip>/raw/`, so the frontend cannot read,
/// send, or open any other file on the disk. The type check matters most for
/// `open_receipt`: Windows would run a program file instead of showing it.
pub fn receipt_file(trip_path: &Path, relative_path: &str) -> Result<PathBuf, TripError> {
    let outside = || invalid("That file is not in this trip's raw folder.");
    let name = raw_file_name(relative_path).ok_or_else(outside)?;
    if !is_receipt_file(name) {
        return Err(invalid(
            "That file is not a receipt type (PDF, JPG, PNG, WEBP or HEIC).",
        ));
    }
    let raw = trip_path.join(RAW_DIR);
    let file = raw.join(name);
    // Canonical paths also catch a link inside raw/ that points somewhere else.
    let canonical = fs::canonicalize(&file)
        .map_err(|_| invalid("That receipt file is missing from the raw folder."))?;
    if canonical.parent() != Some(fs::canonicalize(&raw)?.as_path()) || !canonical.is_file() {
        return Err(outside());
    }
    Ok(file)
}

/// Reads a file, but never more than `max` bytes into memory. `None` if it is larger.
pub fn read_capped(file: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(file)?.take(max + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

/// Loads the trip, changes one receipt, and saves with the sync conflict check.
/// `change` also gets the trip's default payment method.
pub fn update_receipt(
    trip_path: &Path,
    last_modified_ms: &mut u64,
    receipt_id: &str,
    change: impl FnOnce(&mut ReceiptItem, PaymentMethod) -> Result<(), TripError>,
) -> Result<TripWorkspace, TripError> {
    check_unchanged(trip_path, *last_modified_ms)?;
    let (mut trip, _) = load_trip(trip_path)?;
    let trip_default = trip.default_payment_method;
    let receipt = trip
        .receipts
        .iter_mut()
        .find(|r| r.id == receipt_id)
        .ok_or_else(|| invalid("That receipt is not in this trip."))?;
    change(receipt, trip_default)?;
    *last_modified_ms = save_trip(trip_path, &trip, *last_modified_ms)?;
    Ok(trip)
}

/// The owner's edits from the line-item editor. Only the editable fields are
/// taken from the frontend; the receipt's id and file path are not.
pub fn apply_edits(receipt: &mut ReceiptItem, edited: ReceiptItem) -> Result<(), TripError> {
    if !matches!(
        edited.status,
        ReceiptStatus::NeedsReview | ReceiptStatus::Verified
    ) {
        return Err(invalid(
            "An edited receipt is saved as Needs Review or Verified.",
        ));
    }
    let mut dates = edited
        .receipt_date
        .iter()
        .chain(edited.line_items.iter().map(|line| &line.date));
    if dates.any(|date| !date.is_empty() && !is_iso_date(date)) {
        return Err(invalid("Dates must look like 2026-01-31."));
    }
    let mut line_items = edited.line_items;
    for line in &mut line_items {
        // Rust owns the sum; whatever total the frontend showed is not trusted.
        line.total_cents = line_total(line.base_cents, line.tax_cents)
            .ok_or_else(|| invalid("A line item amount is too large."))?;
        // The editor does not carry override notes; `set_override_note` is the only
        // way to write one. A line keeps the note it had, unless its category
        // changed: the reason was given for the old category.
        line.override_note = receipt
            .line_items
            .iter()
            .find(|stored| stored.id == line.id && stored.category == line.category)
            .and_then(|stored| stored.override_note.clone());
    }
    receipt.merchant = edited
        .merchant
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    receipt.receipt_date = edited.receipt_date.filter(|date| !date.is_empty());
    receipt.default_payment_method = edited.default_payment_method;
    receipt.line_items = line_items;
    receipt.status = edited.status;
    Ok(())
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
pub(crate) mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// A fresh folder under the OS temp folder, removed when the test ends.
    pub(crate) struct TempDir(pub(crate) PathBuf);

    impl TempDir {
        pub(crate) fn new(test: &str) -> Self {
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

    pub(crate) fn new_trip(name: &str) -> NewTrip {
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
            ..ReceiptItem::default()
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

    #[test]
    fn list_trips_carries_what_the_trip_settings_form_shows() {
        let root = TempDir::new("list-setup");
        create_trip(&root.0, new_trip("Setup"), 1).unwrap();

        let summary = &list_trips(&root.0).unwrap()[0];

        assert_eq!(summary.location, "Test City");
        assert_eq!(summary.lodging_cap_cents, 10_000);
        assert_eq!(summary.mie_cap_cents, 5_000);
        assert_eq!(summary.default_payment_method, PaymentMethod::Gtcc);
    }

    #[test]
    fn trip_setup_edits_are_saved_and_keep_the_id_and_receipts() {
        let root = TempDir::new("setup");
        let trip_path = create_trip(&root.0, new_trip("Setup"), 1).unwrap();
        let (_, mut ms) = load_trip(&trip_path).unwrap();
        fs::write(root.0.join("taxi.pdf"), "pdf").unwrap();
        let source = [root.0.join("taxi.pdf")];
        let (before, _) = ingest_receipt_files(&trip_path, &source, &mut ms, 7).unwrap();
        let edited = || NewTrip {
            name: "  Spring Course ".to_string(),
            start_date: "2026-03-02".to_string(),
            end_date: "2026-03-06".to_string(),
            location: " Other City ".to_string(),
            ruleset: Ruleset::Ftr,
            lodging_cap_cents: 15_000,
            mie_cap_cents: 6_000,
            default_payment_method: PaymentMethod::Personal,
        };

        let (trip, new_ms) = update_trip_setup(&trip_path, edited(), Some(ms)).unwrap();

        assert_eq!(before.receipts.len(), 1);
        assert_eq!(
            trip,
            TripWorkspace {
                id: before.id,
                name: "Spring Course".to_string(),
                start_date: "2026-03-02".to_string(),
                end_date: "2026-03-06".to_string(),
                location: "Other City".to_string(),
                ruleset: Ruleset::Ftr,
                lodging_cap_cents: 15_000,
                mie_cap_cents: 6_000,
                default_payment_method: PaymentMethod::Personal,
                receipts: before.receipts,
            }
        );
        assert_eq!(load_trip(&trip_path).unwrap(), (trip, new_ms));

        // A change synced from the other PC since this window loaded the trip is not overwritten.
        touch_from_another_pc(&trip_path);
        assert!(matches!(
            update_trip_setup(&trip_path, edited(), Some(new_ms)),
            Err(TripError::SyncConflict { .. })
        ));
        // From Trips Home no version is loaded yet, so the one read for the edit is the one checked.
        assert!(update_trip_setup(&trip_path, edited(), None).is_ok());
    }

    #[test]
    fn trip_setup_refuses_bad_input_and_leaves_the_trip_alone() {
        let root = TempDir::new("setup-bad");
        let trip_path = create_trip(&root.0, new_trip("Setup"), 1).unwrap();
        let before = load_trip(&trip_path).unwrap();
        let refused = |setup| {
            matches!(
                update_trip_setup(&trip_path, setup, None),
                Err(TripError::Invalid { .. })
            )
        };

        assert!(refused(new_trip("   ")));
        assert!(refused(NewTrip {
            end_date: "2026-01-11".to_string(),
            ..new_trip("Backwards")
        }));
        assert!(refused(NewTrip {
            start_date: "Jan 12".to_string(),
            ..new_trip("Bad date")
        }));
        assert_eq!(load_trip(&trip_path).unwrap(), before);
    }

    #[test]
    fn an_edit_keeps_a_lines_override_note_unless_its_category_changed() {
        let line = |id: &str, category, note: Option<&str>| LineItem {
            id: id.to_string(),
            date: String::new(),
            category,
            description: String::new(),
            base_cents: 3_500,
            tax_cents: 0,
            total_cents: 3_500,
            payment_method: PaymentMethod::Personal,
            notes: None,
            override_note: note.map(String::from),
        };
        let mut receipt = ReceiptItem {
            line_items: vec![
                line(
                    "kept",
                    LineCategory::Valet,
                    Some("Only parking at the hotel."),
                ),
                line(
                    "moved",
                    LineCategory::Valet,
                    Some("Only parking at the hotel."),
                ),
            ],
            ..ReceiptItem::default()
        };
        // What the line-item editor sends: it never carries a note, one line was
        // recategorized, and a note typed onto a new line must not count.
        let edited = ReceiptItem {
            status: ReceiptStatus::Verified,
            line_items: vec![
                line("kept", LineCategory::Valet, None),
                line("moved", LineCategory::Alcohol, None),
                line(
                    "new",
                    LineCategory::Alcohol,
                    Some("not from the flags panel"),
                ),
            ],
            ..ReceiptItem::default()
        };

        apply_edits(&mut receipt, edited).unwrap();

        let notes: Vec<_> = receipt
            .line_items
            .iter()
            .map(|line| line.override_note.as_deref())
            .collect();
        // The reason was given for a valet charge; it does not follow the line to alcohol.
        assert_eq!(notes, [Some("Only parking at the hotel."), None, None]);
    }

    #[test]
    fn an_override_note_is_set_trimmed_on_one_line_and_a_blank_one_clears_it() {
        let line = |id: &str| LineItem {
            id: id.to_string(),
            date: String::new(),
            category: LineCategory::Valet,
            description: String::new(),
            base_cents: 3_500,
            tax_cents: 0,
            total_cents: 3_500,
            payment_method: PaymentMethod::Personal,
            notes: None,
            override_note: None,
        };
        let mut receipt = ReceiptItem {
            line_items: vec![line("a"), line("b")],
            ..ReceiptItem::default()
        };
        let note_on = |receipt: &ReceiptItem, i: usize| receipt.line_items[i].override_note.clone();

        let reason = Some("  Only parking at the hotel. ".to_string());
        set_override_note(&mut receipt, "b", reason).unwrap();
        assert_eq!(note_on(&receipt, 0), None);
        assert_eq!(
            note_on(&receipt, 1).as_deref(),
            Some("Only parking at the hotel.")
        );

        set_override_note(&mut receipt, "b", Some("   ".to_string())).unwrap();
        assert_eq!(note_on(&receipt, 1), None);

        set_override_note(&mut receipt, "a", Some("Reason".to_string())).unwrap();
        set_override_note(&mut receipt, "a", None).unwrap();
        assert_eq!(note_on(&receipt, 0), None);

        // A line that is gone is an error, not a silent success.
        assert!(matches!(
            set_override_note(&mut receipt, "gone", Some("Reason".to_string())),
            Err(TripError::Invalid { .. })
        ));
    }

    #[test]
    fn only_a_folder_directly_inside_the_trips_folder_counts_as_a_trip() {
        let root = Path::new("drive").join("Trips");

        assert!(is_direct_child(&root, &root.join("Winter Course")));
        assert!(!is_direct_child(&root, &root));
        assert!(!is_direct_child(&root, &root.join("..")));
        assert!(!is_direct_child(
            &root,
            &root.join("Winter Course").join("..")
        ));
        assert!(!is_direct_child(
            &root,
            &root.join("Winter Course").join("raw")
        ));
        assert!(!is_direct_child(
            &root,
            &Path::new("drive").join("Other").join("Winter Course")
        ));
    }

    #[test]
    fn a_receipt_file_counts_as_missing_only_when_it_is_known_to_be_gone() {
        let root = TempDir::new("missing");
        let trip_path = create_trip(&root.0, new_trip("Missing"), 1).unwrap();
        fs::write(trip_path.join(RAW_DIR).join("taxi.pdf"), "pdf").unwrap();

        assert!(!receipt_file_is_missing(&trip_path, "raw/taxi.pdf"));
        assert!(receipt_file_is_missing(&trip_path, "raw/hotel.pdf"));
        fs::remove_file(trip_path.join(RAW_DIR).join("taxi.pdf")).unwrap();
        assert!(receipt_file_is_missing(&trip_path, "raw/taxi.pdf"));

        // A path from a tampered trip.json is never looked up on disk or on a
        // network share, so it is never reported as missing either.
        for outside in [
            "raw/../gone.pdf",
            "../gone.pdf",
            "gone.pdf",
            "raw/sub/gone.pdf",
            r"raw\gone.pdf",
            r"\\server\share\gone.pdf",
            "C:/gone.pdf",
            "raw/",
        ] {
            assert!(!receipt_file_is_missing(&trip_path, outside), "{outside}");
        }
    }

    #[test]
    fn receipt_file_refuses_anything_outside_raw() {
        let root = TempDir::new("traversal");
        let trip_path = create_trip(&root.0, new_trip("Paths"), 1).unwrap();
        let raw = trip_path.join(RAW_DIR);
        fs::write(raw.join("taxi.pdf"), "pdf").unwrap();
        fs::write(raw.join("tool.exe"), "program").unwrap();
        fs::write(raw.join("notes.txt"), "text").unwrap();
        fs::create_dir(raw.join("sub")).unwrap();
        fs::write(root.0.join("secret.txt"), "secret").unwrap();

        assert_eq!(
            receipt_file(&trip_path, "raw/taxi.pdf").unwrap(),
            raw.join("taxi.pdf")
        );
        for attack in [
            "trip.json",
            "raw/../trip.json",
            "raw/..",
            "raw/sub/../taxi.pdf",
            "../secret.txt",
            "raw/../../secret.txt",
            "raw\\..\\trip.json",
            "raw/C:\\Windows\\win.ini",
            "C:\\Windows\\win.ini",
            "/etc/passwd",
            "raw/",
            "raw/sub",
            "raw/missing.pdf",
            "raw/tool.exe",
            "raw/notes.txt",
        ] {
            assert!(
                matches!(
                    receipt_file(&trip_path, attack),
                    Err(TripError::Invalid { .. })
                ),
                "{attack} was not refused"
            );
        }
    }

    #[test]
    fn read_capped_stops_at_the_limit() {
        let root = TempDir::new("capped");
        let file = root.0.join("ten.pdf");
        fs::write(&file, "0123456789").unwrap();

        assert_eq!(
            read_capped(&file, 10).unwrap(),
            Some(b"0123456789".to_vec())
        );
        assert_eq!(read_capped(&file, 9).unwrap(), None);
    }

    #[test]
    fn edits_are_saved_with_rust_totals_and_only_as_review_or_verified() {
        let root = TempDir::new("edits");
        let trip_path = create_trip(&root.0, new_trip("Edits"), 1).unwrap();
        let (_, mut ms) = load_trip(&trip_path).unwrap();
        fs::write(root.0.join("taxi.pdf"), "pdf").unwrap();
        let source = [root.0.join("taxi.pdf")];
        let (trip, _) = ingest_receipt_files(&trip_path, &source, &mut ms, 7).unwrap();
        let id = trip.receipts[0].id.clone();
        let line = LineItem {
            id: "a".to_string(),
            date: "2026-01-12".to_string(),
            category: LineCategory::Meal,
            description: "Lunch".to_string(),
            base_cents: 1_250,
            tax_cents: 103,
            total_cents: 999_999,
            payment_method: PaymentMethod::Personal,
            notes: None,
            override_note: None,
        };
        let edited = ReceiptItem {
            id: "someone-else".to_string(),
            relative_path: "raw/other.pdf".to_string(),
            merchant: Some("  Cafe  ".to_string()),
            receipt_date: Some(String::new()),
            line_items: vec![line],
            status: ReceiptStatus::Verified,
            ..ReceiptItem::default()
        };

        let change = edited.clone();
        let trip = update_receipt(&trip_path, &mut ms, &id, |r, _| apply_edits(r, change)).unwrap();

        let saved = &trip.receipts[0];
        assert_eq!(saved.id, id);
        assert_eq!(saved.relative_path, "raw/taxi.pdf");
        assert_eq!(saved.merchant.as_deref(), Some("Cafe"));
        assert_eq!(saved.receipt_date, None);
        assert_eq!(saved.line_items[0].total_cents, 1_353);
        assert_eq!(saved.status, ReceiptStatus::Verified);
        assert_eq!(load_trip(&trip_path).unwrap(), (trip, ms));

        let refused = |change: ReceiptItem| {
            let mut ms = ms;
            let result = update_receipt(&trip_path, &mut ms, &id, |r, _| apply_edits(r, change));
            matches!(result, Err(TripError::Invalid { .. }))
        };
        assert!(refused(ReceiptItem {
            status: ReceiptStatus::Pending,
            ..edited.clone()
        }));
        assert!(refused(ReceiptItem {
            receipt_date: Some("Jan 12".to_string()),
            ..edited.clone()
        }));

        touch_from_another_pc(&trip_path);
        assert!(matches!(
            update_receipt(&trip_path, &mut ms, &id, |r, _| apply_edits(r, edited)),
            Err(TripError::SyncConflict { .. })
        ));
    }

    #[test]
    fn a_trip_json_from_before_receipt_parsing_still_loads() {
        let root = TempDir::new("old");
        let trip_path = create_trip(&root.0, new_trip("Old"), 1).unwrap();
        let old = r#"{"id":"trip-1","name":"Old","start_date":"2026-01-12","end_date":"2026-01-16",
            "location":"Test City","ruleset":"JTR","lodging_cap_cents":10000,"mie_cap_cents":5000,
            "default_payment_method":"Gtcc","receipts":[{"id":"r-1-0","original_filename":"taxi.pdf",
            "relative_path":"raw/taxi.pdf","status":"Pending","ingested_at_ms":42}]}"#;
        fs::write(trip_path.join(TRIP_FILE), old).unwrap();

        let (trip, ms) = load_trip(&trip_path).unwrap();

        assert_eq!(trip.default_payment_method, PaymentMethod::Gtcc);
        assert!(trip.receipts[0].line_items.is_empty());
        save_trip(&trip_path, &trip, ms).unwrap();
        let text = fs::read_to_string(trip_path.join(TRIP_FILE)).unwrap();
        assert!(
            text.contains(r#""default_payment_method": "GTCC""#),
            "{text}"
        );
    }
}
