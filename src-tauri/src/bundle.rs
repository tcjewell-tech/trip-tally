//! The receipt bundler (P0 #5). `upload_stem` and `plan` are pure: a receipt in,
//! its upload name out; a trip and the rules engine's report in, the list of
//! copies to make out. `write` is the only part that touches the disk, and it
//! only ever adds files to `<trip>/dts-upload/`. Nothing in `raw/` is renamed,
//! changed or deleted, `trip.json` is not written, and no file already in the
//! bundle folder is replaced. Each copy is written under a temp name first, so
//! a receipt's upload name never holds half a file.

use crate::export::{decimal, status_label};
use crate::rules_engine::{ComplianceReport, Severity, label};
use crate::trip::{
    self, LineCategory, ReceiptItem, ReceiptStatus, ReceiptType, TripError, TripWorkspace, invalid,
    is_iso_date, is_receipt_file,
};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::path::Path;

/// The folder inside a trip that the bundle goes to.
pub const BUNDLE_DIR: &str = "dts-upload";

/// The longest merchant a name carries. With the date, category, amount and
/// extension around it, a name stays near 100 characters.
const MAX_MERCHANT_CHARS: usize = 60;
/// And its most bytes: a file name on macOS or Linux holds 255, and one letter
/// can take four.
const MAX_MERCHANT_BYTES: usize = 150;

/// One receipt file the bundle holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BundledFile {
    /// The file's name in `raw/`.
    pub source_file: String,
    /// Its name in the bundle folder.
    pub bundled_file: String,
    pub amount_cents: i64,
    pub status: ReceiptStatus,
}

/// A receipt that was meant for the bundle but has no file to copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkippedFile {
    pub source_file: String,
    /// Why, in words for the owner.
    pub reason: String,
}

/// Something to look at before uploading: a receipt that is not Verified, or
/// one the rules engine has an open flag on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BundleWarning {
    pub source_file: String,
    pub status: ReceiptStatus,
    pub message: String,
}

/// What a bundle did, for the window to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BundleReport {
    pub output_dir: String,
    pub bundled_files: Vec<BundledFile>,
    pub skipped_missing_file: Vec<SkippedFile>,
    pub unverified_warnings: Vec<BundleWarning>,
    /// Files in the bundle folder that this bundle did not put there or reuse:
    /// most likely copies made before a receipt was edited.
    pub other_files: Vec<String>,
}

/// One copy the bundle will make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// The receipt's path in `trip.json`, checked again before anything is read.
    pub relative_path: String,
    pub source_file: String,
    /// The upload name without its extension.
    pub stem: String,
    /// `.pdf` and the like, in lowercase, or empty.
    pub extension: String,
    pub amount_cents: i64,
    pub status: ReceiptStatus,
}

/// The copies to make and the warnings to show, before the disk is involved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub files: Vec<Planned>,
    pub warnings: Vec<BundleWarning>,
}

/// Text as one part of a file name. Letters, digits and hyphens are kept, an
/// apostrophe is dropped ("Joe's" reads as "Joes"), and any run of anything
/// else becomes one underscore. So nothing Windows, macOS or Linux refuses in
/// a file name, and no dot or slash, can come through from a receipt.
fn token(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        if character.is_alphanumeric() || character == '-' {
            out.push(character);
        } else if !matches!(character, '\'' | '’') && !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// The words for a receipt type, the same ones its line category has.
fn type_label(receipt_type: ReceiptType) -> &'static str {
    label(match receipt_type {
        ReceiptType::Lodging => LineCategory::Lodging,
        ReceiptType::RentalCar => LineCategory::RentalCar,
        ReceiptType::Airfare => LineCategory::Airfare,
        ReceiptType::Parking => LineCategory::Parking,
        ReceiptType::Tolls => LineCategory::Tolls,
        ReceiptType::Fuel => LineCategory::Fuel,
        ReceiptType::Meal => LineCategory::Meal,
        ReceiptType::Transit => LineCategory::Transit,
        ReceiptType::Baggage => LineCategory::Baggage,
        ReceiptType::Other => LineCategory::Other,
    })
}

/// What the receipt's line items add up to, tax included.
fn amount_cents(receipt: &ReceiptItem) -> i64 {
    let totals = receipt.line_items.iter().map(|line| line.total_cents);
    totals.fold(0, i64::saturating_add)
}

/// `<date>_<category>_<merchant>_<amount>` for one receipt, safe as a file name.
pub fn upload_stem(receipt: &ReceiptItem) -> String {
    // Only a date gets through, so a hand-edited trip.json cannot put a path here.
    let line_dates = receipt.line_items.iter().map(|line| line.date.as_str());
    let date = receipt
        .receipt_date
        .as_deref()
        .filter(|date| is_iso_date(date))
        .or_else(|| line_dates.filter(|date| is_iso_date(date)).min())
        .unwrap_or("UNDATED");
    // The owner checks line items, not the type the parse read, so the largest
    // line names the receipt; of two the same size, the first.
    let largest = receipt.line_items.iter().reduce(|largest, line| {
        if line.total_cents > largest.total_cents {
            line
        } else {
            largest
        }
    });
    let category = match (largest, receipt.receipt_type) {
        (Some(line), _) => label(line.category),
        (None, Some(receipt_type)) => type_label(receipt_type),
        (None, None) => "Uncategorized",
    };
    let mut merchant = String::new();
    let whole = token(receipt.merchant.as_deref().unwrap_or_default());
    for character in whole.chars().take(MAX_MERCHANT_CHARS) {
        if merchant.len() + character.len_utf8() > MAX_MERCHANT_BYTES {
            break;
        }
        merchant.push(character);
    }
    let merchant = match merchant.trim_end_matches('_') {
        "" => "Unknown_Merchant",
        merchant => merchant,
    };
    format!(
        "{date}_{}_{merchant}_{}",
        token(category),
        decimal(amount_cents(receipt))
    )
}

/// The stored file's extension in lowercase with its dot, or empty if it has none.
fn extension(relative_path: &str) -> String {
    Path::new(relative_path)
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| extension.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
        .unwrap_or_default()
}

/// Picks the receipts to bundle and words the warnings. Verified receipts are
/// always in; the rest only when `include_unverified` is set.
pub fn plan(trip: &TripWorkspace, report: &ComplianceReport, include_unverified: bool) -> Plan {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for receipt in &trip.receipts {
        // The name the file has in raw/, which is the one the owner knows it by.
        let source_file = receipt.relative_path.rsplit('/').next().unwrap_or_default();
        let verified = receipt.status == ReceiptStatus::Verified;
        let mut messages = Vec::new();
        if !verified {
            let what_happens = if include_unverified {
                "bundled as it is. Check it before you upload."
            } else {
                "left out of the bundle. Verify it, or tick Include Unverified Receipts."
            };
            messages.push(format!("{}: {what_happens}", status_label(receipt.status)));
        }
        // The engine's own flags, tied to a receipt the way the engine ties
        // them. An Info note is not an open flag.
        let open_flags = report.flags.iter().filter(|flag| {
            flag.severity != Severity::Info && flag.receipt_id.as_deref() == Some(&receipt.id)
        });
        messages.extend(open_flags.map(|flag| flag.message.clone()));
        warnings.extend(messages.into_iter().map(|message| BundleWarning {
            source_file: source_file.to_string(),
            status: receipt.status,
            message,
        }));
        if verified || include_unverified {
            files.push(Planned {
                relative_path: receipt.relative_path.clone(),
                source_file: source_file.to_string(),
                stem: upload_stem(receipt),
                extension: extension(&receipt.relative_path),
                amount_cents: amount_cents(receipt),
                status: receipt.status,
            });
        }
    }
    Plan { files, warnings }
}

/// Whether two files hold the same bytes, read a block at a time so a large
/// file is never held in memory.
fn same_contents(a: &Path, b: &Path) -> io::Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let mut a = BufReader::new(File::open(a)?);
    let mut b = BufReader::new(File::open(b)?);
    loop {
        let (left, right) = (a.fill_buf()?, b.fill_buf()?);
        let block = left.len().min(right.len());
        if block == 0 {
            return Ok(left.is_empty() && right.is_empty());
        }
        if left[..block] != right[..block] {
            return Ok(false);
        }
        a.consume(block);
        b.consume(block);
    }
}

/// Writes `source` to `target`, which must not exist. `Ok(false)` if something
/// took the name first; nothing is written over it.
fn copy_whole(source: &Path, temp: &Path, target: &Path) -> io::Result<bool> {
    // Under a temp name first: if the copy stops part way, half a receipt
    // never sits under the name that gets uploaded.
    io::copy(&mut File::open(source)?, &mut File::create(temp)?)?;
    // create_new fails if the file exists, so nothing is ever overwritten:
    // the rename below replaces only the empty file made on this line.
    match OpenOptions::new().write(true).create_new(true).open(target) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    }
    if let Err(e) = fs::rename(temp, target) {
        let _ = fs::remove_file(target);
        return Err(e);
    }
    Ok(true)
}

/// Puts one receipt into `folder` under its upload name, or under `_2`,
/// `_3`... when that name belongs to something else. Returns the name used.
fn copy_in(
    source: &Path,
    folder: &Path,
    stem: &str,
    extension: &str,
    taken: &mut HashSet<String>,
) -> io::Result<String> {
    let mut attempt = 1;
    loop {
        let name = if attempt == 1 {
            format!("{stem}{extension}")
        } else {
            format!("{stem}_{attempt}{extension}")
        };
        attempt += 1;
        // Windows treats names that differ only by case as one file.
        let key = name.to_lowercase();
        if taken.contains(&key) {
            // Another receipt of this bundle has that name.
            continue;
        }
        let target = folder.join(&name);
        match fs::symlink_metadata(&target) {
            // The same receipt from an earlier bundle is used as it is, so
            // building again adds no second copy. Anything else keeps its name.
            Ok(existing) => {
                if !existing.is_file() || !same_contents(source, &target)? {
                    continue;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let temp = folder.join(format!("{name}.tmp"));
                let copied = copy_whole(source, &temp, &target);
                if !matches!(copied, Ok(true)) {
                    let _ = fs::remove_file(&temp);
                }
                if !copied? {
                    continue;
                }
            }
            Err(e) => return Err(e),
        }
        taken.insert(key);
        return Ok(name);
    }
}

/// Copies the planned receipts into `<trip>/dts-upload/`, made if it is not
/// there. Files are only ever added: `raw/` and `trip.json` are read, never written.
pub fn write(trip_path: &Path, plan: Plan) -> Result<BundleReport, TripError> {
    let folder = trip_path.join(BUNDLE_DIR);
    fs::create_dir_all(&folder).map_err(|e| TripError::Io {
        message: format!("The {BUNDLE_DIR} folder could not be made: {e}"),
    })?;
    // A link or a junction would send the copies somewhere else: into raw/,
    // for one. Only a real folder is written to.
    if !fs::symlink_metadata(&folder)?.is_dir() {
        return Err(invalid(format!(
            "The {BUNDLE_DIR} folder in this trip is a link to another folder. Remove the link, then build the bundle again."
        )));
    }
    // The lowercase name of every file this bundle holds.
    let mut taken = HashSet::new();
    let mut bundled_files: Vec<BundledFile> = Vec::new();
    let mut skipped_missing_file = Vec::new();
    for file in plan.files {
        // `receipt_file` lets through only a receipt-type file directly inside raw/.
        let source = match trip::receipt_file(trip_path, &file.relative_path) {
            Ok(source) => source,
            Err(TripError::Invalid { message }) => {
                skipped_missing_file.push(SkippedFile {
                    source_file: file.source_file,
                    reason: message,
                });
                continue;
            }
            Err(other) => return Err(other),
        };
        let copied = copy_in(&source, &folder, &file.stem, &file.extension, &mut taken);
        let bundled_file = copied.map_err(|e| {
            let before = match bundled_files.len() {
                1 => "1 receipt was bundled".to_string(),
                count => format!("{count} receipts were bundled"),
            };
            TripError::Io {
                message: format!(
                    "{} could not be copied into the {BUNDLE_DIR} folder: {e}. {before} before it. Fix this, then build the bundle again; nothing is copied twice.",
                    file.source_file
                ),
            }
        })?;
        bundled_files.push(BundledFile {
            source_file: file.source_file,
            bundled_file,
            amount_cents: file.amount_cents,
            status: file.status,
        });
    }

    // A copy made before a receipt was edited still sits here under its old
    // name. It is never deleted, so the owner is told about it instead. The
    // copies are already made, so a folder that cannot be listed now does not
    // turn the bundle into an error.
    let mut other_files = Vec::new();
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && is_receipt_file(&name)
            && !taken.contains(&name.to_lowercase())
        {
            other_files.push(name);
        }
    }
    other_files.sort();
    Ok(BundleReport {
        output_dir: folder.to_string_lossy().into_owned(),
        bundled_files,
        skipped_missing_file,
        unverified_warnings: plan.warnings,
        other_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules_engine::tests::{for_both, line, receipt, rules, week};
    use crate::rules_engine::{FlagCode, evaluate};
    use crate::trip::tests::{TempDir, new_trip};
    use crate::trip::{
        LineCategory::*,
        PaymentMethod::{Gtcc, Personal},
        ReceiptType,
    };
    use std::fs;
    use std::path::PathBuf;

    const HOTEL_NAME: &str = "2026-11-14_Lodging_Courtyard_Marriott_189.50.pdf";

    /// A verified hotel receipt as a parse leaves it: $189.50 on 2026-11-14.
    fn hotel() -> ReceiptItem {
        ReceiptItem {
            merchant: Some("Courtyard Marriott".to_string()),
            receipt_date: Some("2026-11-14".to_string()),
            receipt_type: Some(ReceiptType::Lodging),
            ..receipt(
                "hotel",
                vec![
                    line("l1", Lodging, "2026-11-14", 16_900, 0, Gtcc),
                    line("l2", LodgingTax, "2026-11-14", 2_050, 0, Gtcc),
                ],
            )
        }
    }

    /// A verified taxi receipt: $12.00 on 2026-01-12.
    fn taxi() -> ReceiptItem {
        ReceiptItem {
            merchant: Some("City Cab".to_string()),
            ..receipt(
                "taxi",
                vec![line("l1", Transit, "2026-01-12", 1_200, 0, Personal)],
            )
        }
    }

    fn name_of(receipt: &ReceiptItem) -> String {
        format!(
            "{}{}",
            upload_stem(receipt),
            extension(&receipt.relative_path)
        )
    }

    /// The hotel receipt's name with another merchant on it.
    fn named(merchant: &str) -> String {
        name_of(&ReceiptItem {
            merchant: Some(merchant.to_string()),
            ..hotel()
        })
    }

    #[test]
    fn a_receipt_is_named_by_its_date_category_merchant_and_amount() {
        assert_eq!(name_of(&hotel()), HOTEL_NAME);
    }

    #[test]
    fn a_receipt_with_nothing_read_yet_gets_the_fallback_words() {
        let bare = ReceiptItem {
            relative_path: "raw/scan.jpg".to_string(),
            ..ReceiptItem::default()
        };

        assert_eq!(
            name_of(&bare),
            "UNDATED_Uncategorized_Unknown_Merchant_0.00.jpg"
        );
        // A merchant with nothing a file name can hold counts as no merchant.
        for blank in ["", "   ", "***", "'"] {
            assert_eq!(
                named(blank),
                "2026-11-14_Lodging_Unknown_Merchant_189.50.pdf",
                "{blank:?}"
            );
        }
    }

    #[test]
    fn the_date_is_the_receipts_or_else_its_earliest_line_and_never_anything_but_a_date() {
        let from_lines = receipt(
            "taxi",
            vec![
                line("l1", Transit, "2026-01-14", 1_000, 0, Personal),
                line("l2", Transit, "2026-01-12", 500, 0, Personal),
                line("l3", Transit, "", 100, 0, Personal),
            ],
        );
        assert!(
            upload_stem(&from_lines).starts_with("2026-01-12_"),
            "{}",
            upload_stem(&from_lines)
        );

        // A hand-edited trip.json could hold anything where the date goes.
        let tampered = ReceiptItem {
            receipt_date: Some("..\\..\\x".to_string()),
            ..receipt("odd", vec![line("l1", Transit, "/etc", 100, 0, Personal)])
        };
        assert_eq!(
            upload_stem(&tampered),
            "UNDATED_Transit_Unknown_Merchant_1.00"
        );
    }

    #[test]
    fn the_category_is_the_largest_line_items_or_else_the_type_the_parse_read() {
        let category_of = |receipt: &ReceiptItem| {
            let stem = upload_stem(receipt);
            stem.strip_prefix("UNDATED_")
                .and_then(|rest| rest.split("_Unknown_Merchant").next())
                .map(str::to_string)
                .unwrap_or(stem)
        };
        let lines = |categories: &[(crate::trip::LineCategory, i64)]| {
            let lines = categories
                .iter()
                .map(|(category, cents)| line("l", *category, "", *cents, 0, Gtcc))
                .collect();
            receipt("r", lines)
        };

        // A folio is a lodging receipt, whatever else is on it and whatever the parse called it.
        let folio = ReceiptItem {
            receipt_type: Some(ReceiptType::Other),
            ..lines(&[(Parking, 2_000), (Lodging, 11_000), (Meal, 1_500)])
        };
        assert_eq!(category_of(&folio), "Lodging");
        // Words are joined the same way the merchant's are.
        assert_eq!(category_of(&lines(&[(RentalCar, 20_000)])), "Rental_Car");
        assert_eq!(category_of(&lines(&[(LdwCdw, 2_000)])), "LDW_CDW");
        // Two lines of the same size: the first one names the receipt.
        assert_eq!(
            category_of(&lines(&[(Tolls, 500), (Parking, 500)])),
            "Tolls"
        );
        // No line items yet: the type the parse read, if it read one.
        let typed = ReceiptItem {
            receipt_type: Some(ReceiptType::RentalCar),
            ..lines(&[])
        };
        assert_eq!(category_of(&typed), "Rental_Car");
        assert_eq!(category_of(&lines(&[])), "Uncategorized");
    }

    #[test]
    fn the_amount_is_the_sum_of_the_line_totals_in_dollars_and_cents() {
        let total = |cents: &[i64]| {
            let lines = cents
                .iter()
                .map(|cents| line("l", Transit, "2026-01-12", *cents, 0, Personal))
                .collect();
            upload_stem(&receipt("r", lines))
        };

        // A refund comes off the receipt's total.
        assert!(total(&[2_301, -301]).ends_with("_20.00"));
        assert!(total(&[5]).ends_with("_0.05"));
        assert!(total(&[123_456_789]).ends_with("_1234567.89"));
        // Tax is part of what was paid.
        assert_eq!(
            upload_stem(&receipt(
                "r",
                vec![line("l", Fuel, "2026-01-12", 4_000, 320, Gtcc)]
            )),
            "2026-01-12_Fuel_Unknown_Merchant_43.20"
        );
    }

    #[test]
    fn characters_a_file_name_cannot_hold_are_taken_out_of_the_merchant() {
        let name = |merchant: &str| {
            let full = named(merchant);
            let merchant = full
                .strip_prefix("2026-11-14_Lodging_")
                .and_then(|rest| rest.strip_suffix("_189.50.pdf"));
            merchant.unwrap_or(&full).to_string()
        };

        // The nine characters Windows refuses, each one between two letters.
        assert_eq!(name(r#"A\B/C:D*E?F"G<H>I|J"#), "A_B_C_D_E_F_G_H_I_J");
        // Spaces and punctuation become one underscore; an apostrophe just goes.
        assert_eq!(name("  Joe's   Bar & Grill, Inc.  "), "Joes_Bar_Grill_Inc");
        assert_eq!(name("__Park__N__Fly__"), "Park_N_Fly");
        assert_eq!(name("Wal-Mart #4521"), "Wal-Mart_4521");
        // Nothing that could walk out of the folder, hide the extension, or break a line.
        assert_eq!(name("..\\..\\Windows\\win.ini"), "Windows_win_ini");
        assert_eq!(name("tab\there\nnew\u{0}line"), "tab_here_new_line");
        // Letters with accents are letters.
        assert_eq!(name("Café Zürich"), "Café_Zürich");
    }

    #[test]
    fn a_very_long_merchant_is_cut_so_the_name_stays_short_and_keeps_its_amount() {
        let name = named(&"Grand Hotel ".repeat(40));

        assert!(name.chars().count() <= 100, "{name}");
        assert!(
            name.starts_with("2026-11-14_Lodging_Grand_Hotel_"),
            "{name}"
        );
        assert!(name.ends_with("l_189.50.pdf"), "{name}");
        assert!(!name.contains("__"), "{name}");
    }

    #[test]
    fn the_extension_is_the_stored_files_in_lowercase() {
        let stored = |path: &str| {
            name_of(&ReceiptItem {
                relative_path: path.to_string(),
                ..hotel()
            })
        };

        assert_eq!(stored("raw/SCAN.JPG"), HOTEL_NAME.replace(".pdf", ".jpg"));
        assert_eq!(
            stored("raw/photo.HEIC"),
            HOTEL_NAME.replace(".pdf", ".heic")
        );
        assert_eq!(stored("raw/folio.backup.Pdf"), HOTEL_NAME);
        // No extension, or one a file name cannot hold: none is added.
        assert_eq!(stored("raw/scan"), HOTEL_NAME.replace(".pdf", ""));
        assert_eq!(stored("raw/scan.<b>"), HOTEL_NAME.replace(".pdf", ""));
    }

    fn check(trip: &TripWorkspace) -> ComplianceReport {
        evaluate(trip, &for_both(rules()), &[])
    }

    /// A receipt the owner has not verified, with one parking line.
    fn unverified(id: &str, status: ReceiptStatus) -> ReceiptItem {
        ReceiptItem {
            status,
            ..receipt(
                id,
                vec![line("l1", Parking, "2026-01-13", 2_500, 0, Personal)],
            )
        }
    }

    #[test]
    fn only_verified_receipts_are_planned_unless_the_rest_are_asked_for() {
        let trip = week(vec![
            hotel(),
            unverified("garage", ReceiptStatus::NeedsReview),
            ReceiptItem {
                status: ReceiptStatus::Pending,
                ..receipt("scan", vec![])
            },
        ]);
        let report = check(&trip);
        let paths = |plan: &Plan| -> Vec<String> {
            plan.files
                .iter()
                .map(|file| file.relative_path.clone())
                .collect()
        };

        let verified_only = plan(&trip, &report, false);
        assert_eq!(
            verified_only.files,
            vec![Planned {
                relative_path: "raw/hotel.pdf".to_string(),
                source_file: "hotel.pdf".to_string(),
                stem: "2026-11-14_Lodging_Courtyard_Marriott_189.50".to_string(),
                extension: ".pdf".to_string(),
                amount_cents: 18_950,
                status: ReceiptStatus::Verified,
            }]
        );

        let everything = plan(&trip, &report, true);
        assert_eq!(
            paths(&everything),
            ["raw/hotel.pdf", "raw/garage.pdf", "raw/scan.pdf"]
        );
        assert_eq!(everything.files[1].status, ReceiptStatus::NeedsReview);
        assert_eq!(everything.files[2].status, ReceiptStatus::Pending);
        assert_eq!(
            everything.files[2].stem,
            "UNDATED_Uncategorized_Unknown_Merchant_0.00"
        );
    }

    #[test]
    fn receipts_not_verified_and_receipts_with_open_flags_are_listed_as_warnings() {
        // Verified, with a drink the rules flag and a meal they only note.
        let bar = receipt(
            "bar",
            vec![
                line("l1", Alcohol, "2026-01-13", 1_800, 0, Personal),
                line("l2", Meal, "2026-01-13", 2_500, 0, Personal),
            ],
        );
        let trip = week(vec![
            bar,
            unverified("garage", ReceiptStatus::NeedsReview),
            taxi(),
        ]);
        let report = check(&trip);
        let alcohol = report
            .flags
            .iter()
            .find(|flag| flag.code == FlagCode::UnallowableCharge)
            .expect("the drink is flagged")
            .message
            .clone();
        let warning = |source_file: &str, status, message: &str| BundleWarning {
            source_file: source_file.to_string(),
            status,
            message: message.to_string(),
        };

        // The meal's Info note and the clean taxi receipt are not warnings.
        assert_eq!(
            plan(&trip, &report, false).warnings,
            vec![
                warning("bar.pdf", ReceiptStatus::Verified, &alcohol),
                warning(
                    "garage.pdf",
                    ReceiptStatus::NeedsReview,
                    "Needs Review: left out of the bundle. Verify it, or tick Include Unverified Receipts.",
                ),
            ]
        );
        assert_eq!(
            plan(&trip, &report, true).warnings,
            vec![
                warning("bar.pdf", ReceiptStatus::Verified, &alcohol),
                warning(
                    "garage.pdf",
                    ReceiptStatus::NeedsReview,
                    "Needs Review: bundled as it is. Check it before you upload.",
                ),
            ]
        );
    }

    /// A saved trip folder whose `raw/` holds the given files.
    fn saved_trip(root: &TempDir, files: &[(&str, &str)]) -> PathBuf {
        let trip_path = crate::trip::create_trip(&root.0, new_trip("Winter Course"), 1000).unwrap();
        for (name, contents) in files {
            fs::write(trip_path.join("raw").join(name), contents).unwrap();
        }
        trip_path
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn bundle(trip_path: &Path, trip: &TripWorkspace) -> BundleReport {
        write(trip_path, plan(trip, &check(trip), false)).unwrap()
    }

    fn bundled_names(report: &BundleReport) -> Vec<&str> {
        report
            .bundled_files
            .iter()
            .map(|file| file.bundled_file.as_str())
            .collect()
    }

    /// A $15.00 parking receipt from the same garage on the same day, whatever its id.
    fn parking(id: &str) -> ReceiptItem {
        ReceiptItem {
            merchant: Some("Airport Garage".to_string()),
            ..receipt(
                id,
                vec![line("l1", Parking, "2026-01-12", 1_500, 0, Personal)],
            )
        }
    }

    const PARKING_NAMES: [&str; 3] = [
        "2026-01-12_Parking_Airport_Garage_15.00.pdf",
        "2026-01-12_Parking_Airport_Garage_15.00_2.pdf",
        "2026-01-12_Parking_Airport_Garage_15.00_3.pdf",
    ];

    #[test]
    fn a_bundle_copies_each_receipt_under_its_upload_name_and_leaves_the_trip_alone() {
        let root = TempDir::new("bundle-default");
        let trip_path = saved_trip(&root, &[("hotel.pdf", "folio"), ("taxi.pdf", "ride")]);
        let trip_json = fs::read(trip_path.join("trip.json")).unwrap();

        let report = bundle(&trip_path, &week(vec![hotel(), taxi()]));

        let folder = trip_path.join("dts-upload");
        let taxi_name = "2026-01-12_Transit_City_Cab_12.00.pdf";
        assert_eq!(report.output_dir, folder.to_string_lossy());
        assert_eq!(
            report.bundled_files,
            vec![
                BundledFile {
                    source_file: "hotel.pdf".to_string(),
                    bundled_file: HOTEL_NAME.to_string(),
                    amount_cents: 18_950,
                    status: ReceiptStatus::Verified,
                },
                BundledFile {
                    source_file: "taxi.pdf".to_string(),
                    bundled_file: taxi_name.to_string(),
                    amount_cents: 1_200,
                    status: ReceiptStatus::Verified,
                },
            ]
        );
        assert!(report.skipped_missing_file.is_empty());
        assert!(report.other_files.is_empty());
        assert_eq!(names_in(&folder), [taxi_name, HOTEL_NAME]);
        assert_eq!(
            fs::read_to_string(folder.join(HOTEL_NAME)).unwrap(),
            "folio"
        );
        assert_eq!(fs::read_to_string(folder.join(taxi_name)).unwrap(), "ride");
        // The receipts are where they were, under their own names, and trip.json was not written.
        assert_eq!(names_in(&trip_path), ["dts-upload", "raw", "trip.json"]);
        assert_eq!(names_in(&trip_path.join("raw")), ["hotel.pdf", "taxi.pdf"]);
        assert_eq!(
            fs::read_to_string(trip_path.join("raw").join("hotel.pdf")).unwrap(),
            "folio"
        );
        assert_eq!(fs::read(trip_path.join("trip.json")).unwrap(), trip_json);
    }

    #[test]
    fn receipts_that_come_out_with_the_same_name_get_2_and_3() {
        let root = TempDir::new("bundle-collide");
        // The first two files are the same scan, ingested twice: still two receipts.
        let trip_path = saved_trip(
            &root,
            &[("p1.pdf", "same"), ("p2.pdf", "same"), ("p3.pdf", "third")],
        );

        let report = bundle(
            &trip_path,
            &week(vec![parking("p1"), parking("p2"), parking("p3")]),
        );

        let folder = trip_path.join("dts-upload");
        assert_eq!(bundled_names(&report), PARKING_NAMES);
        assert_eq!(names_in(&folder), PARKING_NAMES);
        assert_eq!(
            fs::read_to_string(folder.join(PARKING_NAMES[2])).unwrap(),
            "third"
        );
    }

    #[test]
    fn names_that_differ_only_by_case_count_as_the_same_name() {
        let root = TempDir::new("bundle-case");
        // Windows would treat the two names as one file.
        let trip_path = saved_trip(&root, &[("p1.pdf", "same"), ("p2.pdf", "same")]);
        let shouting = ReceiptItem {
            merchant: Some("AIRPORT GARAGE".to_string()),
            ..parking("p2")
        };

        let report = bundle(&trip_path, &week(vec![parking("p1"), shouting]));

        assert_eq!(
            bundled_names(&report),
            [
                PARKING_NAMES[0],
                "2026-01-12_Parking_AIRPORT_GARAGE_15.00_2.pdf"
            ]
        );
    }

    #[test]
    fn building_the_bundle_again_adds_no_second_copy() {
        let root = TempDir::new("bundle-again");
        let trip_path = saved_trip(
            &root,
            &[("p1.pdf", "same"), ("p2.pdf", "same"), ("p3.pdf", "third")],
        );
        let trip = week(vec![parking("p1"), parking("p2"), parking("p3")]);

        let first = bundle(&trip_path, &trip);
        let second = bundle(&trip_path, &trip);

        assert_eq!(second, first);
        assert_eq!(names_in(&trip_path.join("dts-upload")), PARKING_NAMES);
        assert!(second.other_files.is_empty());
    }

    #[test]
    fn a_file_already_in_the_folder_is_never_replaced_and_is_listed_if_the_bundle_did_not_use_it() {
        let root = TempDir::new("bundle-existing");
        let trip_path = saved_trip(&root, &[("hotel.pdf", "folio")]);
        let folder = trip_path.join("dts-upload");
        fs::create_dir(&folder).unwrap();
        // A copy made before the receipt's file changed, and the file Google
        // Drive keeps in a folder.
        fs::write(folder.join(HOTEL_NAME), "an older scan").unwrap();
        fs::write(folder.join("desktop.ini"), "drive").unwrap();
        fs::create_dir(folder.join("sub.pdf")).unwrap();

        let report = bundle(&trip_path, &week(vec![hotel()]));

        let second_name = HOTEL_NAME.replace(".pdf", "_2.pdf");
        assert_eq!(bundled_names(&report), [second_name.as_str()]);
        assert_eq!(
            fs::read_to_string(folder.join(HOTEL_NAME)).unwrap(),
            "an older scan"
        );
        assert_eq!(
            fs::read_to_string(folder.join(&second_name)).unwrap(),
            "folio"
        );
        // Only what could be uploaded by mistake is listed: receipt-type files, not folders.
        assert_eq!(report.other_files, [HOTEL_NAME]);
        assert_eq!(
            names_in(&folder),
            [HOTEL_NAME, second_name.as_str(), "desktop.ini", "sub.pdf"]
        );
    }

    #[test]
    fn a_receipt_whose_file_is_gone_is_skipped_by_name_and_the_rest_are_bundled() {
        let root = TempDir::new("bundle-missing");
        let trip_path = saved_trip(&root, &[("taxi.pdf", "ride")]);

        let report = bundle(&trip_path, &week(vec![hotel(), taxi()]));

        assert_eq!(
            report.skipped_missing_file,
            vec![SkippedFile {
                source_file: "hotel.pdf".to_string(),
                reason: "That receipt file is missing from the raw folder.".to_string(),
            }]
        );
        assert_eq!(
            bundled_names(&report),
            ["2026-01-12_Transit_City_Cab_12.00.pdf"]
        );
        assert_eq!(names_in(&trip_path.join("raw")), ["taxi.pdf"]);
    }

    #[test]
    fn a_receipt_that_points_outside_raw_is_skipped_and_nothing_is_copied_from_there() {
        let root = TempDir::new("bundle-outside");
        let trip_path = saved_trip(&root, &[("tool.exe", "program")]);
        fs::write(root.0.join("secret.pdf"), "secret").unwrap();
        // What a tampered trip.json could ask for.
        let pointing_at = |path: &str| ReceiptItem {
            relative_path: path.to_string(),
            ..taxi()
        };
        let trip = week(vec![
            pointing_at("raw/../../secret.pdf"),
            pointing_at("trip.json"),
            pointing_at("raw/tool.exe"),
        ]);

        let report = bundle(&trip_path, &trip);

        assert!(report.bundled_files.is_empty());
        let skipped: Vec<&str> = report
            .skipped_missing_file
            .iter()
            .map(|skipped| skipped.source_file.as_str())
            .collect();
        assert_eq!(skipped, ["secret.pdf", "trip.json", "tool.exe"]);
        assert!(names_in(&trip_path.join("dts-upload")).is_empty());
    }

    #[test]
    fn a_bundle_folder_that_cannot_be_made_is_an_error_in_plain_words() {
        let root = TempDir::new("bundle-blocked");
        let trip_path = saved_trip(&root, &[("hotel.pdf", "folio")]);
        // A file sitting where the folder goes.
        fs::write(trip_path.join("dts-upload"), "not a folder").unwrap();
        let trip = week(vec![hotel()]);

        let error = write(&trip_path, plan(&trip, &check(&trip), false)).unwrap_err();

        let TripError::Io { message } = error else {
            panic!("expected a file error, got {error:?}");
        };
        assert!(
            message.contains("The dts-upload folder could not be made"),
            "{message}"
        );
        assert_eq!(names_in(&trip_path.join("raw")), ["hotel.pdf"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_receipt_that_cannot_be_read_stops_the_bundle_and_says_what_was_copied() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = TempDir::new("bundle-locked");
        let trip_path = saved_trip(&root, &[("taxi.pdf", "ride"), ("hotel.pdf", "folio")]);
        // Share mode 0: no other program may open the file, not even to read it.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(trip_path.join("raw").join("hotel.pdf"))
            .unwrap();
        let trip = week(vec![taxi(), hotel()]);

        let error = write(&trip_path, plan(&trip, &check(&trip), false)).unwrap_err();

        let TripError::Io { message } = error else {
            panic!("expected a file error, got {error:?}");
        };
        assert!(
            message.contains("hotel.pdf could not be copied"),
            "{message}"
        );
        assert!(message.contains("1 receipt was bundled"), "{message}");
        // The copy made before the failure stays, and no empty file is left under the hotel's name.
        assert_eq!(
            names_in(&trip_path.join("dts-upload")),
            ["2026-01-12_Transit_City_Cab_12.00.pdf"]
        );
        drop(held);
    }

    #[test]
    fn a_copy_that_fails_part_way_leaves_nothing_under_the_receipts_name() {
        let root = TempDir::new("bundle-partial");
        let trip_path = saved_trip(&root, &[("taxi.pdf", "ride"), ("hotel.pdf", "folio")]);
        let folder = trip_path.join("dts-upload");
        // A folder sitting where the hotel copy's temp file goes makes that one write fail.
        let blocked = format!("{HOTEL_NAME}.tmp");
        fs::create_dir_all(folder.join(&blocked)).unwrap();
        let trip = week(vec![taxi(), hotel()]);

        let error = write(&trip_path, plan(&trip, &check(&trip), false)).unwrap_err();

        let TripError::Io { message } = error else {
            panic!("expected a file error, got {error:?}");
        };
        assert!(
            message.contains("hotel.pdf could not be copied"),
            "{message}"
        );
        assert!(message.contains("1 receipt was bundled"), "{message}");
        // The taxi's copy stays. Nothing, not even an empty file, has the hotel's name.
        assert_eq!(
            names_in(&folder),
            ["2026-01-12_Transit_City_Cab_12.00.pdf", blocked.as_str()]
        );
    }

    /// Makes `link` a folder that is really `target`: a junction on Windows, a symlink elsewhere.
    fn link_folder(link: &Path, target: &Path) {
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .unwrap();
            assert!(
                made.status.success(),
                "{}",
                String::from_utf8_lossy(&made.stderr)
            );
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    #[test]
    fn a_bundle_folder_that_is_really_a_link_to_another_folder_is_refused() {
        let root = TempDir::new("bundle-linked");
        let trip_path = saved_trip(&root, &[("hotel.pdf", "folio")]);
        // With dts-upload linked to raw/, the copies would land among the receipts.
        link_folder(&trip_path.join("dts-upload"), &trip_path.join("raw"));
        let trip = week(vec![hotel()]);

        let error = write(&trip_path, plan(&trip, &check(&trip), false)).unwrap_err();

        let TripError::Invalid { message } = error else {
            panic!("expected a plain refusal, got {error:?}");
        };
        assert!(message.contains("is a link"), "{message}");
        assert_eq!(names_in(&trip_path.join("raw")), ["hotel.pdf"]);
    }

    #[test]
    fn a_long_merchant_in_letters_of_four_bytes_each_still_fits_a_file_name() {
        // 255 bytes is the most a file name can be on macOS and Linux.
        let name = named(&"\u{1D400}".repeat(200));

        assert!(name.len() <= 255, "{} bytes", name.len());
        assert!(name.starts_with("2026-11-14_Lodging_\u{1D400}"), "{name}");
        assert!(name.ends_with("\u{1D400}_189.50.pdf"), "{name}");
    }

    #[test]
    fn a_file_counts_as_the_receipts_copy_only_if_every_byte_matches() {
        let root = TempDir::new("bundle-bytes");
        // Far longer than one read of a file, so the comparison has to go block by block.
        let scan = "x".repeat(100_000);
        let trip_path = saved_trip(&root, &[("hotel.pdf", &scan)]);
        let folder = trip_path.join("dts-upload");
        fs::create_dir(&folder).unwrap();
        // The same length and the same start; only the last byte differs.
        fs::write(folder.join(HOTEL_NAME), format!("{}y", &scan[1..])).unwrap();
        let trip = week(vec![hotel()]);

        let first = bundle(&trip_path, &trip);
        let second = bundle(&trip_path, &trip);

        let second_name = HOTEL_NAME.replace(".pdf", "_2.pdf");
        assert_eq!(bundled_names(&first), [second_name.as_str()]);
        assert_eq!(fs::read_to_string(folder.join(&second_name)).unwrap(), scan);
        // The whole copy made the first time is the one used the second time.
        assert_eq!(second, first);
        assert_eq!(names_in(&folder), [HOTEL_NAME, second_name.as_str()]);
    }

    #[test]
    fn the_report_reaches_the_window_in_the_shape_the_frontend_reads() {
        let root = TempDir::new("bundle-json");
        let trip_path = saved_trip(&root, &[("taxi.pdf", "ride")]);
        let trip = week(vec![
            taxi(),
            unverified("garage", ReceiptStatus::NeedsReview),
        ]);
        let report = write(&trip_path, plan(&trip, &check(&trip), true)).unwrap();

        let json = serde_json::to_value(&report).unwrap();

        assert_eq!(
            json["output_dir"],
            trip_path.join("dts-upload").to_string_lossy().as_ref()
        );
        let bundled = &json["bundled_files"][0];
        assert_eq!(bundled["source_file"], "taxi.pdf");
        assert_eq!(
            bundled["bundled_file"],
            "2026-01-12_Transit_City_Cab_12.00.pdf"
        );
        assert_eq!(bundled["amount_cents"], 1_200);
        assert_eq!(bundled["status"], "Verified");
        assert_eq!(json["skipped_missing_file"][0]["source_file"], "garage.pdf");
        assert!(json["skipped_missing_file"][0]["reason"].is_string());
        assert_eq!(json["unverified_warnings"][0]["source_file"], "garage.pdf");
        assert_eq!(json["unverified_warnings"][0]["status"], "NeedsReview");
        assert!(json["unverified_warnings"][0]["message"].is_string());
        assert_eq!(json["other_files"], serde_json::json!([]));
    }
}
