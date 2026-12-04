//! The DTS spreadsheet export (P0 #4). `build` is pure: a trip and the rules
//! engine's report in, the two sheets out as plain rows. `to_csv` and `to_xlsx`
//! turn those rows into file bytes, and `save` is the only part that touches
//! the disk. Nothing here works out a total or decides what is reimbursable:
//! every figure is one the rules engine already produced (`rules_engine.rs`).

use crate::rules_engine::{ComplianceReport, LineOutcome, Rules, label};
use crate::trip::{
    PaymentMethod, RAW_DIR, ReceiptItem, ReceiptStatus, Ruleset, TripError, TripWorkspace, dollars,
    folder_name, invalid, is_iso_date,
};
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub const ITEMS_SHEET: &str = "Itemized Expenses";
pub const SUMMARY_SHEET: &str = "Split Disbursement & Summary";
/// The folder inside a trip that exports go to unless the owner picks another.
pub const EXPORTS_DIR: &str = "exports";

/// The columns of the Itemized Expenses sheet and of the CSV file, in order.
pub const ITEM_COLUMNS: [&str; 11] = [
    "Receipt File",
    "Expense Date",
    "DTS Category",
    "Description / Merchant",
    "Payment Method",
    "Base Cost ($)",
    "Tax ($)",
    "Line Total ($)",
    "Reimbursable ($)",
    "Non-Reimbursable / Flag Notes",
    "Receipt Status",
];

/// Said on the summary sheet so the allowance is not read as part of the totals.
pub const MIE_NOTE: &str = "The M&IE allowance comes from the trip dates, not from receipts. It is not part of the totals below.";

/// One spreadsheet cell. Money stays whole cents until the moment it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Text(String),
    Money(i64),
    Count(i64),
}

/// One line of the summary sheet: a section heading, or a label beside its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SummaryRow {
    Heading(&'static str),
    Value(&'static str, Cell),
}

/// Both sheets as plain rows, before any file format is involved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheets {
    /// One row per line item, in `ITEM_COLUMNS` order.
    pub items: Vec<Vec<Cell>>,
    pub summary: Vec<SummaryRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Xlsx,
    Csv,
    Both,
}

/// What an export wrote, for the window to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exported {
    pub folder: String,
    /// Full path of each file written.
    pub files: Vec<String>,
}

/// 12345 becomes "123.45": the two-decimal text a CSV file carries.
pub fn decimal(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

/// Whole cents as the dollar number Excel stores. This is the one place money
/// becomes a float, and Excel shows it through a two-decimal format.
fn as_dollars(cents: i64) -> f64 {
    cents as f64 / 100.0
}

fn text(value: &str) -> Cell {
    Cell::Text(value.to_string())
}

/// A status as the Receipt Queue words it.
pub fn status_label(status: ReceiptStatus) -> &'static str {
    match status {
        ReceiptStatus::Pending => "Pending",
        ReceiptStatus::Parsing => "Parsing",
        ReceiptStatus::NeedsReview => "Needs Review",
        ReceiptStatus::Verified => "Verified",
    }
}

/// The rows of one receipt: a row per line item, or a single row saying there
/// are none. `outcomes` hands over the engine's answer for each line in turn.
fn receipt_rows<'a>(
    receipt: &ReceiptItem,
    outcomes: &mut impl Iterator<Item = &'a LineOutcome>,
) -> Vec<Vec<Cell>> {
    // The name the file has in raw/, which is the one to look for on disk.
    let file = receipt.relative_path.rsplit('/').next().unwrap_or_default();
    let merchant = receipt.merchant.as_deref().unwrap_or_default().trim();
    let receipt_date = receipt.receipt_date.as_deref().unwrap_or_default();
    let status = status_label(receipt.status);
    if receipt.line_items.is_empty() {
        // Left out, a receipt nobody has itemized yet would vanish from the sheet.
        let mut row = vec![text(""); ITEM_COLUMNS.len()];
        row[0] = text(file);
        row[1] = text(receipt_date);
        row[3] = text(merchant);
        row[9] = text("No line items yet.");
        row[10] = text(status);
        return vec![row];
    }

    let mut rows = Vec::new();
    for line in &receipt.line_items {
        // The engine's own answer for this line, taken by position: ids in a
        // hand-edited trip.json can repeat. The report is made from this same
        // trip, so there is one for every line; if there ever were not, the row
        // says so instead of showing a figure nobody worked out.
        let (reimbursable_cents, notes) = match outcomes.next() {
            Some(outcome) => (outcome.reimbursable_cents, outcome.notes.join(" | ")),
            None => (0, "Not checked by the rules engine.".to_string()),
        };
        let description: Vec<&str> = [merchant, line.description.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        rows.push(vec![
            text(file),
            text(if line.date.is_empty() {
                receipt_date
            } else {
                &line.date
            }),
            text(label(line.category)),
            Cell::Text(description.join(" - ")),
            text(match line.payment_method {
                PaymentMethod::Gtcc => "GTCC",
                PaymentMethod::Personal => "Personal",
            }),
            Cell::Money(line.base_cents),
            Cell::Money(line.tax_cents),
            Cell::Money(line.total_cents),
            Cell::Money(reimbursable_cents),
            Cell::Text(notes),
            text(status),
        ]);
    }
    rows
}

/// Lays a checked trip out as the two sheets. `rules` is the ruleset the report
/// was made with; only its M&IE share is read, to show beside the allowance.
pub fn build(trip: &TripWorkspace, report: &ComplianceReport, rules: &Rules) -> Sheets {
    use SummaryRow::{Heading, Value};
    let cap = |cents: u64| Cell::Money(i64::try_from(cents).unwrap_or(i64::MAX));
    let percent = |share_bp: i64| Cell::Text(format!("{}%", share_bp as f64 / 100.0));
    let share = if report.travel_days == 1 {
        Value("Single-Day Share", percent(rules.mie_single_day_bp))
    } else {
        Value(
            "First and Last Day Share",
            percent(rules.mie_first_last_day_bp),
        )
    };
    let split = &report.split;
    let mut summary = vec![
        Heading("Trip"),
        Value("Trip Name", text(&trip.name)),
        Value(
            "TDY Dates",
            Cell::Text(format!("{} to {}", trip.start_date, trip.end_date)),
        ),
        Value("Location", text(&trip.location)),
        Value(
            "Ruleset",
            text(match report.ruleset {
                Ruleset::Jtr => "JTR",
                Ruleset::Ftr => "FTR",
            }),
        ),
        Value("Daily Lodging Cap", cap(trip.lodging_cap_cents)),
        Value("Daily M&IE Cap", cap(trip.mie_cap_cents)),
        Heading("M&IE Allowance"),
        Value("Travel Days", Cell::Count(report.travel_days)),
        share,
        Value(
            "Expected M&IE Allowance",
            Cell::Money(split.expected_mie_allowance_cents),
        ),
        Value("Note", text(MIE_NOTE)),
        Heading("Split Disbursement"),
        Value("Total Claimed", Cell::Money(split.total_claimed_cents)),
        Value(
            "Total Reimbursable",
            Cell::Money(split.total_reimbursable_cents),
        ),
        Value(
            "Total Non-Reimbursable",
            Cell::Money(split.total_non_reimbursable_cents),
        ),
        Value(
            "GTCC Reimbursement",
            Cell::Money(split.gtcc_reimbursement_cents),
        ),
        Value(
            "Personal Reimbursement",
            Cell::Money(split.personal_reimbursement_cents),
        ),
        Value(
            "Unresolved Compliance Flags Count",
            Cell::Count(i64::try_from(report.flag_count).unwrap_or(i64::MAX)),
        ),
    ];
    // A trip whose lodging rate changes by month (ADR-018) lists each month's
    // cap right under its own, the caps the engine held each night to.
    if !trip.lodging_caps_by_month.is_empty() {
        let by_month: Vec<String> = trip
            .lodging_caps_by_month
            .iter()
            .map(|(month, &cents)| {
                let cents = i64::try_from(cents).unwrap_or(i64::MAX);
                format!("{month}: {}", dollars(cents))
            })
            .collect();
        let under_own_cap = summary
            .iter()
            .position(|row| matches!(row, Value("Daily Lodging Cap", _)))
            .map_or(summary.len(), |at| at + 1);
        summary.insert(
            under_own_cap,
            Value("Lodging Cap by Month", Cell::Text(by_month.join("; "))),
        );
    }
    let mut outcomes = report.lines.iter();
    Sheets {
        items: trip
            .receipts
            .iter()
            .flat_map(|receipt| receipt_rows(receipt, &mut outcomes))
            .collect(),
        summary,
    }
}

/// One text field of a CSV line.
fn csv_text(value: &str) -> String {
    // Excel runs a cell that starts like a formula, and this text comes off
    // receipts. A leading apostrophe makes it show as the text it is.
    let guarded = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// The Itemized Expenses rows as a CSV file: a header line, then a line per row.
pub fn to_csv(items: &[Vec<Cell>]) -> String {
    // The byte-order mark tells Excel the file is UTF-8, so an accented merchant name reads right.
    let mut csv = String::from("\u{feff}");
    let header: Vec<String> = ITEM_COLUMNS.iter().map(|title| csv_text(title)).collect();
    let rows = items.iter().map(|row| {
        row.iter()
            .map(|cell| match cell {
                Cell::Text(value) => csv_text(value),
                Cell::Money(cents) => decimal(*cents),
                Cell::Count(count) => count.to_string(),
            })
            .collect()
    });
    for fields in std::iter::once(header).chain(rows) {
        csv.push_str(&fields.join(","));
        csv.push_str("\r\n");
    }
    csv
}

/// Column widths of the Itemized Expenses sheet, in characters, in `ITEM_COLUMNS` order.
const ITEM_WIDTHS: [f64; 11] = [
    28.0, 13.0, 16.0, 36.0, 16.0, 13.0, 11.0, 14.0, 16.0, 70.0, 15.0,
];

/// As much of `value` as one Excel cell holds: 32,767 UTF-16 units. The writer
/// refuses anything longer, which would stop the whole export over one cell.
fn cell_text(value: &str) -> &str {
    let mut units = 0;
    for (at, character) in value.char_indices() {
        units += character.len_utf16();
        if units > 32_767 {
            return &value[..at];
        }
    }
    value
}

fn write_cell(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    cell: &Cell,
    wrapped: &Format,
    money: &Format,
) -> Result<(), XlsxError> {
    match cell {
        Cell::Text(value) if value.is_empty() => {}
        // Always written as text, so nothing from a receipt can become a formula.
        Cell::Text(value) => {
            sheet.write_string_with_format(row, col, cell_text(value), wrapped)?;
        }
        Cell::Money(cents) => {
            sheet.write_number_with_format(row, col, as_dollars(*cents), money)?;
        }
        Cell::Count(count) => {
            sheet.write_number_with_format(row, col, *count as f64, wrapped)?;
        }
    }
    Ok(())
}

/// Both sheets as a workbook. Values only: no formulas, so nothing can show an error.
fn workbook(sheets: &Sheets) -> Result<Workbook, XlsxError> {
    // No colors: bold and a rule under the heading read the same in any Excel theme.
    let heading = Format::new()
        .set_bold()
        .set_border_bottom(FormatBorder::Thin);
    let wrapped = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    let money = Format::new()
        .set_num_format("$#,##0.00")
        .set_align(FormatAlign::Top);

    let mut items = Worksheet::new();
    items.set_name(ITEMS_SHEET)?;
    for (col, (title, width)) in ITEM_COLUMNS.iter().zip(ITEM_WIDTHS).enumerate() {
        items.write_string_with_format(0, col as u16, *title, &heading)?;
        items.set_column_width(col as u16, width)?;
    }
    for (row, cells) in sheets.items.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            write_cell(
                &mut items,
                row as u32 + 1,
                col as u16,
                cell,
                &wrapped,
                &money,
            )?;
        }
    }
    // The header row stays in view while the expense rows scroll.
    items.set_freeze_panes(1, 0)?;

    let mut summary = Worksheet::new();
    summary.set_name(SUMMARY_SHEET)?;
    summary.set_column_width(0, 36.0)?;
    summary.set_column_width(1, 60.0)?;
    let mut row = 0;
    for line in &sheets.summary {
        match line {
            SummaryRow::Heading(title) => {
                // A blank row sets each section apart from the one above it.
                if row > 0 {
                    row += 1;
                }
                summary.write_string_with_format(row, 0, *title, &heading)?;
            }
            SummaryRow::Value(label, cell) => {
                summary.write_string_with_format(row, 0, *label, &wrapped)?;
                write_cell(&mut summary, row, 1, cell, &wrapped, &money)?;
            }
        }
        row += 1;
    }

    let mut book = Workbook::new();
    book.push_worksheet(items);
    book.push_worksheet(summary);
    Ok(book)
}

/// Both sheets as the bytes of an `.xlsx` file.
pub fn to_xlsx(sheets: &Sheets) -> Result<Vec<u8>, TripError> {
    workbook(sheets)
        .and_then(|mut book| book.save_to_buffer())
        .map_err(|e| TripError::Io {
            message: format!("The Excel file could not be built: {e}"),
        })
}

/// `<trip name>_DTS_Export_<date>`, with the trip name made safe for a file name.
pub fn file_stem(trip_name: &str, date: &str) -> String {
    format!("{}_DTS_Export_{date}", folder_name(trip_name))
}

/// Where the files go: `<trip>/exports/`, made if it is not there, or the
/// folder the owner picked.
fn output_folder(trip_path: &Path, picked: Option<&Path>) -> Result<PathBuf, TripError> {
    let Some(folder) = picked else {
        let folder = trip_path.join(EXPORTS_DIR);
        fs::create_dir_all(&folder).map_err(|e| TripError::Io {
            message: format!("The exports folder could not be made: {e}"),
        })?;
        return Ok(folder);
    };
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(invalid(
            "That folder was not found. Choose a folder that exists, or use this trip's exports folder.",
        ));
    }
    // raw/ holds the receipts and nothing else. Canonical paths also catch a
    // link or a `..` that leads back into it.
    let raw = fs::canonicalize(trip_path.join(RAW_DIR));
    if let (Ok(folder), Ok(raw)) = (fs::canonicalize(folder), raw)
        && folder.starts_with(raw)
    {
        return Err(invalid(
            "The raw folder is for receipts only. Choose another folder for the export.",
        ));
    }
    Ok(folder.to_path_buf())
}

/// Why a file could not be saved, in words the owner can act on.
fn unwritable(name: &str, error: &io::Error) -> String {
    // Windows error 32 is a sharing violation and 33 a lock violation: what a
    // write gets while Excel has the file open.
    if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) {
        format!(
            "{name} is open in another program, most likely Excel. Close it there, then export again."
        )
    } else if error.kind() == io::ErrorKind::PermissionDenied {
        format!(
            "{name} could not be saved because Windows refused access to it. If it is open in another program, close it. Otherwise check that the file and its folder are not read-only, then export again."
        )
    } else {
        format!("{name} could not be saved: {error}")
    }
}

/// Writes the export into `<trip>/exports/`, or into `output_dir` when the
/// owner picked a folder. `date` is today as `YYYY-MM-DD`, for the file name.
/// Only the export's own files are written; `raw/` and `trip.json` are not touched.
pub fn save(
    trip_path: &Path,
    trip_name: &str,
    sheets: &Sheets,
    format: ExportFormat,
    output_dir: Option<&Path>,
    date: &str,
) -> Result<Exported, TripError> {
    // The date becomes part of a file name, so nothing but a date gets through.
    if !is_iso_date(date) {
        return Err(invalid("The export date must look like 2026-01-31."));
    }
    let stem = file_stem(trip_name, date);
    // Both files are built in memory first, so one that cannot be built leaves the disk alone.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if format != ExportFormat::Csv {
        files.push((format!("{stem}.xlsx"), to_xlsx(sheets)?));
    }
    if format != ExportFormat::Xlsx {
        files.push((format!("{stem}.csv"), to_csv(&sheets.items).into_bytes()));
    }
    let folder = output_folder(trip_path, output_dir)?;

    // Every earlier export is tried before anything is written: if one is open
    // in Excel, the whole export stops and no file is replaced.
    for (name, _) in &files {
        match OpenOptions::new().write(true).open(folder.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(TripError::Io {
                    message: unwritable(name, &e),
                });
            }
            _ => {}
        }
    }
    let mut written = Vec::new();
    let mut saved_names: Vec<&str> = Vec::new();
    for (name, bytes) in &files {
        let target = folder.join(name);
        // Through a temp file, so a write that fails part way never leaves
        // half a spreadsheet under the real name.
        let temp = folder.join(format!("{name}.tmp"));
        if let Err(e) = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, &target)) {
            let _ = fs::remove_file(&temp);
            let mut message = unwritable(name, &e);
            // The check above makes this rare, but the owner must not be left
            // thinking nothing was written when one file already was.
            if !saved_names.is_empty() {
                message.push_str(&format!(" {} was saved.", saved_names.join(" and ")));
            }
            return Err(TripError::Io { message });
        }
        written.push(target.to_string_lossy().into_owned());
        saved_names.push(name);
    }
    Ok(Exported {
        folder: folder.to_string_lossy().into_owned(),
        files: written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules_engine::tests::{for_both, line, receipt, rules, trip as trip_from, week};
    use crate::rules_engine::{FlagCode, evaluate};
    use crate::trip::tests::{TempDir, new_trip};
    use crate::trip::{
        LineCategory::*,
        PaymentMethod::{Gtcc, Personal},
        ReceiptItem, ReceiptStatus,
    };
    use std::fs;
    use std::path::PathBuf;

    const DATE: usize = 1;
    const DESCRIPTION: usize = 3;
    const TOTAL: usize = 7;
    const REIMBURSABLE: usize = 8;
    const NOTES: usize = 9;
    const STATUS: usize = 10;

    fn text(value: &str) -> Cell {
        Cell::Text(value.to_string())
    }

    /// The sheets for a trip, checked by the real engine under the owner's default rules.
    fn sheets_for(trip: &TripWorkspace, missing_files: &[String]) -> (Sheets, ComplianceReport) {
        let report = evaluate(trip, &for_both(rules()), missing_files);
        (build(trip, &report, &rules()), report)
    }

    fn message_of(report: &ComplianceReport, code: FlagCode) -> String {
        let flag = report.flags.iter().find(|flag| flag.code == code);
        flag.expect("the flag is present").message.clone()
    }

    /// A verified hotel receipt: one $110.00 night with $13.20 tax on the GTCC.
    fn hotel() -> ReceiptItem {
        let mut night = line("l1", Lodging, "2026-01-12", 11_000, 1_320, Gtcc);
        night.description = "Room".to_string();
        ReceiptItem {
            merchant: Some("Lakeside Inn".to_string()),
            ..receipt("hotel", vec![night])
        }
    }

    fn hotel_row() -> Vec<Cell> {
        vec![
            text("hotel.pdf"),
            text("2026-01-12"),
            text("Lodging"),
            text("Lakeside Inn - Room"),
            text("GTCC"),
            Cell::Money(11_000),
            Cell::Money(1_320),
            Cell::Money(12_320),
            Cell::Money(12_320),
            text(""),
            text("Verified"),
        ]
    }

    fn sum_of(sheets: &Sheets, column: usize) -> i64 {
        let cents = sheets.items.iter().map(|row| match row[column] {
            Cell::Money(cents) => cents,
            _ => 0,
        });
        cents.sum()
    }

    #[test]
    fn money_is_written_from_whole_cents_with_no_drift() {
        assert_eq!(decimal(12_345), "123.45");
        assert_eq!(decimal(5), "0.05");
        assert_eq!(decimal(0), "0.00");
        assert_eq!(decimal(-500), "-5.00");
        assert_eq!(decimal(123_456_789), "1234567.89");
        // The number Excel is handed shows the same two decimals as the cents it came from.
        for cents in -1_000..=200_000 {
            assert_eq!(format!("{:.2}", as_dollars(cents)), decimal(cents));
        }
    }

    #[test]
    fn each_line_item_is_one_row_in_the_eleven_columns() {
        let (sheets, _) = sheets_for(&week(vec![hotel()]), &[]);

        assert_eq!(sheets.items, vec![hotel_row()]);
        assert_eq!(sheets.items[0].len(), ITEM_COLUMNS.len());
    }

    #[test]
    fn a_line_the_rules_leave_out_shows_zero_reimbursable_and_the_reason() {
        let mut wine = line("l2", Alcohol, "2026-01-13", 1_800, 0, Personal);
        wine.description = "Wine".to_string();
        let parking = line("l1", Parking, "2026-01-13", 2_000, 0, Personal);
        let trip = week(vec![receipt("dinner", vec![parking, wine])]);

        let (sheets, report) = sheets_for(&trip, &[]);

        assert_eq!(sheets.items[0][REIMBURSABLE], Cell::Money(2_000));
        assert_eq!(sheets.items[0][NOTES], text(""));
        assert_eq!(sheets.items[1][TOTAL], Cell::Money(1_800));
        assert_eq!(sheets.items[1][REIMBURSABLE], Cell::Money(0));
        assert_eq!(
            sheets.items[1][NOTES],
            Cell::Text(message_of(&report, FlagCode::UnallowableCharge))
        );
    }

    #[test]
    fn a_line_the_owner_allowed_with_a_note_is_reimbursable_and_carries_the_note() {
        let mut wine = line("l1", Alcohol, "2026-01-13", 1_800, 0, Personal);
        wine.override_note = Some("Hosted official dinner".to_string());
        let trip = week(vec![receipt("dinner", vec![wine])]);

        let (sheets, report) = sheets_for(&trip, &[]);

        assert_eq!(sheets.items[0][REIMBURSABLE], Cell::Money(1_800));
        let note = message_of(&report, FlagCode::UnallowableAllowed);
        assert!(note.contains("Hosted official dinner"));
        assert_eq!(sheets.items[0][NOTES], Cell::Text(note));
    }

    #[test]
    fn the_money_columns_add_up_to_the_engines_totals() {
        let trip = week(vec![
            hotel(),
            receipt(
                "dinner",
                vec![
                    line("l1", Meal, "2026-01-13", 2_500, 0, Personal),
                    line("l2", Alcohol, "2026-01-13", 900, 0, Personal),
                ],
            ),
            receipt(
                "garage",
                vec![line("l1", Parking, "2026-01-14", 1_500, 0, Personal)],
            ),
        ]);

        let (sheets, report) = sheets_for(&trip, &[]);

        assert_eq!(sum_of(&sheets, TOTAL), report.split.total_claimed_cents);
        assert_eq!(
            sum_of(&sheets, REIMBURSABLE),
            report.split.total_reimbursable_cents
        );
        assert_eq!(report.split.total_reimbursable_cents, 13_820);
    }

    #[test]
    fn a_flag_about_a_whole_receipt_is_noted_on_each_of_its_lines() {
        let trip = week(vec![
            receipt(
                "hotel",
                vec![
                    line("l1", Lodging, "2026-01-12", 11_000, 0, Gtcc),
                    line("l2", Parking, "2026-01-12", 1_000, 0, Gtcc),
                ],
            ),
            receipt(
                "taxi",
                vec![line("l1", Transit, "2026-01-12", 1_200, 0, Personal)],
            ),
        ]);

        let (sheets, report) = sheets_for(&trip, &["hotel".to_string()]);

        let missing = Cell::Text(message_of(&report, FlagCode::MissingReceipt));
        assert_eq!(sheets.items[0][NOTES], missing);
        assert_eq!(sheets.items[1][NOTES], missing);
        assert_eq!(sheets.items[2][NOTES], text(""));
    }

    #[test]
    fn a_lodging_night_over_the_cap_is_noted_on_its_lodging_lines_only() {
        // Two charges on one night add up to $180.00 against the $120.00 cap.
        let trip = week(vec![receipt(
            "hotel",
            vec![
                line("l1", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l2", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l3", Parking, "2026-01-13", 1_000, 0, Gtcc),
            ],
        )]);

        let (sheets, report) = sheets_for(&trip, &[]);

        let over_cap = Cell::Text(message_of(&report, FlagCode::OverLodgingCap));
        assert_eq!(sheets.items[0][NOTES], over_cap);
        assert_eq!(sheets.items[1][NOTES], over_cap);
        assert_eq!(sheets.items[2][NOTES], text(""));
    }

    #[test]
    fn a_night_over_the_cap_is_noted_only_on_the_charges_of_that_night() {
        // One folio with three nights; only the middle night's two charges go
        // over the $120.00 cap, and a second receipt adds a charge to that night.
        let folio = receipt(
            "hotel",
            vec![
                line("l1", Lodging, "2026-01-12", 10_000, 0, Gtcc),
                line("l2", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l3", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l4", Lodging, "2026-01-14", 10_000, 0, Gtcc),
            ],
        );
        let upgrade = receipt(
            "upgrade",
            vec![line("l1", Lodging, "2026-01-13", 2_000, 0, Personal)],
        );

        let (sheets, report) = sheets_for(&week(vec![folio, upgrade]), &[]);

        let over_cap = Cell::Text(message_of(&report, FlagCode::OverLodgingCap));
        let notes: Vec<&Cell> = sheets.items.iter().map(|row| &row[NOTES]).collect();
        let none = text("");
        assert_eq!(notes, [&none, &over_cap, &over_cap, &none, &over_cap]);
    }

    #[test]
    fn two_lines_with_the_same_id_are_still_told_apart() {
        // A hand edit or a sync merge can leave two lines with one id.
        let trip = week(vec![receipt(
            "dinner",
            vec![
                line("l1", Alcohol, "2026-01-13", 1_800, 0, Personal),
                line("l1", Parking, "2026-01-13", 2_000, 0, Personal),
            ],
        )]);

        let (sheets, report) = sheets_for(&trip, &[]);

        assert_eq!(sheets.items[0][REIMBURSABLE], Cell::Money(0));
        assert_eq!(sheets.items[1][REIMBURSABLE], Cell::Money(2_000));
        assert_eq!(sheets.items[1][NOTES], text(""));
        assert_eq!(
            sum_of(&sheets, REIMBURSABLE),
            report.split.total_reimbursable_cents
        );
    }

    #[test]
    fn a_line_the_report_has_no_answer_for_says_so_instead_of_showing_a_guess() {
        let trip = week(vec![hotel()]);
        let (_, report) = sheets_for(&trip, &[]);
        let report = ComplianceReport {
            lines: Vec::new(),
            ..report
        };

        let sheets = build(&trip, &report, &rules());

        assert_eq!(sheets.items[0][REIMBURSABLE], Cell::Money(0));
        assert_eq!(
            sheets.items[0][NOTES],
            text("Not checked by the rules engine.")
        );
    }

    #[test]
    fn text_longer_than_a_cell_can_hold_is_cut_instead_of_stopping_the_export() {
        let mut row = hotel_row();
        row[DESCRIPTION] = Cell::Text("é".repeat(40_000));
        let sheets = Sheets {
            items: vec![row],
            summary: Vec::new(),
        };

        assert!(to_xlsx(&sheets).unwrap().starts_with(b"PK"));
        // The CSV has no such limit and keeps every character.
        assert!(to_csv(&sheets.items).contains(&"é".repeat(40_000)));
    }

    #[test]
    fn a_line_with_several_flags_lists_them_all() {
        // Over the cap on its own line, and the receipt's file is missing.
        let trip = week(vec![receipt(
            "hotel",
            vec![line("l1", Lodging, "2026-01-13", 15_000, 0, Gtcc)],
        )]);

        let (sheets, report) = sheets_for(&trip, &["hotel".to_string()]);

        let missing = message_of(&report, FlagCode::MissingReceipt);
        let over_cap = message_of(&report, FlagCode::OverLodgingCap);
        assert_eq!(
            sheets.items[0][NOTES],
            Cell::Text(format!("{missing} | {over_cap}"))
        );
    }

    #[test]
    fn a_receipt_with_no_line_items_still_gets_a_row() {
        let pending = ReceiptItem {
            id: "r1".to_string(),
            original_filename: "scan.jpg".to_string(),
            relative_path: "raw/scan_2.jpg".to_string(),
            status: ReceiptStatus::Pending,
            ..ReceiptItem::default()
        };
        let in_review = ReceiptItem {
            id: "r2".to_string(),
            relative_path: "raw/cab.pdf".to_string(),
            status: ReceiptStatus::NeedsReview,
            merchant: Some("Cab Co".to_string()),
            receipt_date: Some("2026-01-14".to_string()),
            ..ReceiptItem::default()
        };

        let (sheets, _) = sheets_for(&week(vec![pending, in_review]), &[]);

        let blank = text("");
        assert_eq!(
            sheets.items[0],
            vec![
                text("scan_2.jpg"),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                text("No line items yet."),
                text("Pending"),
            ]
        );
        assert_eq!(sheets.items[1][DATE], text("2026-01-14"));
        assert_eq!(sheets.items[1][DESCRIPTION], text("Cab Co"));
        assert_eq!(sheets.items[1][STATUS], text("Needs Review"));
    }

    #[test]
    fn a_line_with_no_date_uses_the_receipts_date() {
        let undated = ReceiptItem {
            receipt_date: Some("2026-01-15".to_string()),
            ..receipt("toll", vec![line("l1", Tolls, "", 400, 0, Personal)])
        };

        let (sheets, _) = sheets_for(&week(vec![undated]), &[]);

        assert_eq!(sheets.items[0][DATE], text("2026-01-15"));
        // No merchant and no description: the cell is left empty, not filled with a dash.
        assert_eq!(sheets.items[0][DESCRIPTION], text(""));
    }

    #[test]
    fn the_summary_sheet_lists_the_trip_the_mie_allowance_and_the_split() {
        use SummaryRow::{Heading, Value};
        let trip = week(vec![
            hotel(),
            receipt(
                "evening",
                vec![
                    line("l1", Parking, "2026-01-13", 1_500, 0, Personal),
                    line("l2", Alcohol, "2026-01-13", 900, 0, Personal),
                ],
            ),
        ]);

        let (sheets, _) = sheets_for(&trip, &[]);

        assert_eq!(
            sheets.summary,
            vec![
                Heading("Trip"),
                Value("Trip Name", text("Test")),
                Value("TDY Dates", text("2026-01-12 to 2026-01-16")),
                Value("Location", text("Test City")),
                Value("Ruleset", text("JTR")),
                Value("Daily Lodging Cap", Cell::Money(12_000)),
                Value("Daily M&IE Cap", Cell::Money(5_000)),
                Heading("M&IE Allowance"),
                Value("Travel Days", Cell::Count(5)),
                Value("First and Last Day Share", text("75%")),
                Value("Expected M&IE Allowance", Cell::Money(22_500)),
                Value("Note", text(MIE_NOTE)),
                Heading("Split Disbursement"),
                Value("Total Claimed", Cell::Money(14_720)),
                Value("Total Reimbursable", Cell::Money(13_820)),
                Value("Total Non-Reimbursable", Cell::Money(900)),
                Value("GTCC Reimbursement", Cell::Money(12_320)),
                Value("Personal Reimbursement", Cell::Money(1_500)),
                Value("Unresolved Compliance Flags Count", Cell::Count(1)),
            ]
        );
    }

    #[test]
    fn a_trip_with_monthly_lodging_caps_lists_them_under_the_trips_own_cap() {
        use SummaryRow::Value;
        let dates = ("2027-02-26", "2027-03-03");
        let mut seasonal = trip_from(dates.0, dates.1, vec![]);
        seasonal.lodging_caps_by_month = [("2027-02", 18_800), ("2027-03", 25_800)]
            .into_iter()
            .map(|(month, cents)| (month.to_string(), cents))
            .collect();

        let (sheets, _) = sheets_for(&seasonal, &[]);

        let own_cap = Value("Daily Lodging Cap", Cell::Money(12_000));
        let at = sheets.summary.iter().position(|row| *row == own_cap);
        assert_eq!(
            sheets.summary[at.unwrap() + 1],
            Value(
                "Lodging Cap by Month",
                text("2027-02: $188.00; 2027-03: $258.00")
            )
        );
        // A trip with one cap has no such row.
        let (plain, _) = sheets_for(&trip_from(dates.0, dates.1, vec![]), &[]);
        assert!(
            !plain
                .summary
                .iter()
                .any(|row| matches!(row, Value("Lodging Cap by Month", _)))
        );
    }

    #[test]
    fn a_single_day_trip_shows_the_single_day_share() {
        let (sheets, _) = sheets_for(&trip_from("2026-01-12", "2026-01-12", vec![]), &[]);

        let share = SummaryRow::Value("Single-Day Share", text("100%"));
        assert!(sheets.summary.contains(&share), "{:?}", sheets.summary);
    }

    #[test]
    fn the_csv_has_a_header_line_then_one_line_per_row_with_two_decimal_money() {
        assert_eq!(
            to_csv(&[hotel_row()]),
            "\u{feff}Receipt File,Expense Date,DTS Category,Description / Merchant,Payment Method,\
             Base Cost ($),Tax ($),Line Total ($),Reimbursable ($),Non-Reimbursable / Flag Notes,Receipt Status\r\n\
             hotel.pdf,2026-01-12,Lodging,Lakeside Inn - Room,GTCC,110.00,13.20,123.20,123.20,,Verified\r\n"
        );
    }

    #[test]
    fn csv_text_with_a_comma_a_quote_or_a_line_break_is_quoted() {
        let csv = to_csv(&[vec![
            text("Joe's \"Diner\", Main St"),
            text("two\nlines"),
            Cell::Count(3),
        ]]);

        let row = csv.split("\r\n").nth(1).unwrap();
        assert_eq!(row, "\"Joe's \"\"Diner\"\", Main St\",\"two\nlines\",3");
    }

    #[test]
    fn csv_text_that_starts_like_a_formula_is_kept_as_plain_text() {
        let csv = to_csv(&[vec![
            text("=HYPERLINK(\"http://example.com\")"),
            text("+1"),
            text("-discount"),
            text("@home"),
            Cell::Money(-500),
        ]]);

        let row = csv.split("\r\n").nth(1).unwrap();
        // A leading apostrophe makes Excel show the text instead of running it.
        // A negative amount is a number this code wrote, so it stays as it is.
        assert_eq!(
            row,
            "\"'=HYPERLINK(\"\"http://example.com\"\")\",'+1,'-discount,'@home,-5.00"
        );
    }

    #[test]
    fn the_workbook_has_the_two_named_sheets_and_saves_as_a_real_xlsx_file() {
        let (sheets, _) = sheets_for(&week(vec![hotel()]), &[]);

        let mut book = workbook(&sheets).unwrap();
        let names: Vec<String> = book.worksheets().iter().map(|sheet| sheet.name()).collect();
        assert_eq!(names, ["Itemized Expenses", "Split Disbursement & Summary"]);

        let bytes = to_xlsx(&sheets).unwrap();
        // An .xlsx file is a zip archive, and file names inside a zip are not compressed.
        let holds = |name: &str| {
            bytes
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        };
        assert!(bytes.starts_with(b"PK"));
        assert!(holds("xl/worksheets/sheet1.xml"));
        assert!(holds("xl/worksheets/sheet2.xml"));
    }

    #[test]
    fn the_export_format_arrives_from_the_window_in_lowercase() {
        let read = |text: &str| serde_json::from_str::<ExportFormat>(text).unwrap();
        assert_eq!(read("\"xlsx\""), ExportFormat::Xlsx);
        assert_eq!(read("\"csv\""), ExportFormat::Csv);
        assert_eq!(read("\"both\""), ExportFormat::Both);
    }

    #[test]
    fn the_file_name_carries_the_trip_name_and_the_date() {
        assert_eq!(
            file_stem("Winter: Course", "2026-12-02"),
            "Winter_ Course_DTS_Export_2026-12-02"
        );
    }

    /// A saved trip folder with one receipt file in `raw/`, and its sheets.
    fn saved_trip(root: &TempDir) -> (PathBuf, Sheets) {
        let trip_path = crate::trip::create_trip(&root.0, new_trip("Winter Course"), 1000).unwrap();
        fs::write(trip_path.join("raw").join("hotel.pdf"), "receipt").unwrap();
        let (sheets, _) = sheets_for(&week(vec![hotel()]), &[]);
        (trip_path, sheets)
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn save_to(
        trip_path: &Path,
        sheets: &Sheets,
        format: ExportFormat,
        output_dir: Option<&Path>,
    ) -> Result<Exported, TripError> {
        save(
            trip_path,
            "Winter Course",
            sheets,
            format,
            output_dir,
            "2026-12-02",
        )
    }

    #[test]
    fn an_export_goes_into_the_trips_exports_folder_and_leaves_the_trip_alone() {
        let root = TempDir::new("export-default");
        let (trip_path, sheets) = saved_trip(&root);
        let trip_json = fs::read(trip_path.join("trip.json")).unwrap();

        let exported = save_to(&trip_path, &sheets, ExportFormat::Both, None).unwrap();

        let exports = trip_path.join("exports");
        let xlsx = exports.join("Winter Course_DTS_Export_2026-12-02.xlsx");
        let csv = exports.join("Winter Course_DTS_Export_2026-12-02.csv");
        assert_eq!(
            exported,
            Exported {
                folder: exports.to_string_lossy().into_owned(),
                files: vec![
                    xlsx.to_string_lossy().into_owned(),
                    csv.to_string_lossy().into_owned(),
                ],
            }
        );
        // Not compared byte for byte: a workbook carries the second it was made in.
        assert!(fs::read(&xlsx).unwrap().starts_with(b"PK"));
        assert_eq!(fs::read_to_string(&csv).unwrap(), to_csv(&sheets.items));
        // No temp file is left behind, and nothing else in the trip was touched.
        assert_eq!(
            names_in(&exports),
            [
                "Winter Course_DTS_Export_2026-12-02.csv",
                "Winter Course_DTS_Export_2026-12-02.xlsx"
            ]
        );
        assert_eq!(names_in(&trip_path), ["exports", "raw", "trip.json"]);
        assert_eq!(names_in(&trip_path.join("raw")), ["hotel.pdf"]);
        assert_eq!(fs::read(trip_path.join("trip.json")).unwrap(), trip_json);
    }

    #[test]
    fn only_the_chosen_format_is_written_and_a_second_export_replaces_the_first() {
        let root = TempDir::new("export-again");
        let (trip_path, sheets) = saved_trip(&root);
        let later = Sheets {
            items: vec![hotel_row(), hotel_row()],
            ..sheets.clone()
        };

        save_to(&trip_path, &sheets, ExportFormat::Csv, None).unwrap();
        let exported = save_to(&trip_path, &later, ExportFormat::Csv, None).unwrap();

        let exports = trip_path.join("exports");
        assert_eq!(
            names_in(&exports),
            ["Winter Course_DTS_Export_2026-12-02.csv"]
        );
        assert_eq!(
            fs::read_to_string(&exported.files[0]).unwrap(),
            to_csv(&later.items)
        );
    }

    #[test]
    fn an_export_can_go_to_a_folder_the_owner_picked() {
        let root = TempDir::new("export-custom");
        let (trip_path, sheets) = saved_trip(&root);
        let picked = root.0.join("Vouchers");
        fs::create_dir(&picked).unwrap();

        let exported = save_to(&trip_path, &sheets, ExportFormat::Xlsx, Some(&picked)).unwrap();

        assert_eq!(exported.folder, picked.to_string_lossy());
        assert_eq!(
            names_in(&picked),
            ["Winter Course_DTS_Export_2026-12-02.xlsx"]
        );
        // The default folder is not made when it is not used.
        assert_eq!(names_in(&trip_path), ["raw", "trip.json"]);
    }

    #[test]
    fn a_picked_folder_that_is_missing_relative_or_inside_raw_is_refused() {
        let root = TempDir::new("export-refused");
        let (trip_path, sheets) = saved_trip(&root);
        let refused = |folder: &Path| {
            let error = save_to(&trip_path, &sheets, ExportFormat::Both, Some(folder)).unwrap_err();
            let TripError::Invalid { message } = error else {
                panic!("expected a plain refusal, got {error:?}");
            };
            message
        };

        assert!(refused(&root.0.join("not-there")).contains("was not found"));
        assert!(refused(Path::new("exports")).contains("was not found"));
        // A file is not a folder.
        assert!(refused(&trip_path.join("trip.json")).contains("was not found"));
        assert!(refused(&trip_path.join("raw")).contains("receipts only"));
        assert_eq!(names_in(&trip_path.join("raw")), ["hotel.pdf"]);
        assert_eq!(names_in(&trip_path), ["raw", "trip.json"]);
    }

    #[test]
    fn a_file_that_fails_after_another_was_saved_says_which_one_was_saved() {
        let root = TempDir::new("export-partial");
        let (trip_path, sheets) = saved_trip(&root);
        let exports = trip_path.join("exports");
        // A folder sitting where the CSV's temp file goes makes that one write fail.
        fs::create_dir_all(exports.join("Winter Course_DTS_Export_2026-12-02.csv.tmp")).unwrap();

        let error = save_to(&trip_path, &sheets, ExportFormat::Both, None).unwrap_err();

        let TripError::Io { message } = error else {
            panic!("expected a file error, got {error:?}");
        };
        assert!(
            message.contains("Winter Course_DTS_Export_2026-12-02.csv could not be saved"),
            "{message}"
        );
        assert!(
            message.contains("Winter Course_DTS_Export_2026-12-02.xlsx was saved"),
            "{message}"
        );
        assert!(
            exports
                .join("Winter Course_DTS_Export_2026-12-02.xlsx")
                .is_file()
        );
    }

    #[test]
    fn the_date_for_the_file_name_must_be_a_date() {
        let root = TempDir::new("export-date");
        let (trip_path, sheets) = saved_trip(&root);

        let error = save(
            &trip_path,
            "Winter Course",
            &sheets,
            ExportFormat::Csv,
            None,
            "..\\..\\somewhere",
        )
        .unwrap_err();

        assert!(matches!(error, TripError::Invalid { .. }), "{error:?}");
        assert_eq!(names_in(&trip_path), ["raw", "trip.json"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_open_in_another_program_is_reported_and_left_as_it_was() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = TempDir::new("export-locked");
        let (trip_path, sheets) = saved_trip(&root);
        let exports = trip_path.join("exports");
        fs::create_dir(&exports).unwrap();
        let target = exports.join("Winter Course_DTS_Export_2026-12-02.xlsx");
        fs::write(&target, "old").unwrap();
        // Share mode 1 lets others read but not write or replace the file,
        // which is how Excel holds a workbook it has open.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)
            .unwrap();

        let error = save_to(&trip_path, &sheets, ExportFormat::Both, None).unwrap_err();

        let TripError::Io { message } = error else {
            panic!("expected a file error, got {error:?}");
        };
        assert!(
            message.contains("Winter Course_DTS_Export_2026-12-02.xlsx"),
            "{message}"
        );
        assert!(message.contains("open in another program"), "{message}");
        // The open file is as it was, and the CSV that would have gone with it was not written.
        assert_eq!(fs::read_to_string(&target).unwrap(), "old");
        assert_eq!(
            names_in(&exports),
            ["Winter Course_DTS_Export_2026-12-02.xlsx"]
        );
        drop(held);
    }
}
