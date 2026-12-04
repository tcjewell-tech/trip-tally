//! JTR/FTR checks and split disbursement. Pure: a trip and the rules in, a
//! report out. No files, network, clock or Tauri types (CLAUDE.md, architecture
//! rule 2). Every rule value comes from `rules/travel_rules.json`, never from here.

use crate::trip::{
    LineCategory, PaymentMethod, ReceiptItem, ReceiptStatus, Ruleset, TripWorkspace, dollars,
    is_iso_date,
};
use serde::{Deserialize, Deserializer, Serialize};

/// The rules file built into the app. To change a rule, edit that file.
pub const DEFAULT_RULES: &str = include_str!("../rules/travel_rules.json");

/// 10,000 basis points is 100%. Shares are held this way so money never meets a float.
const WHOLE_BP: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LodgingOverCapPolicy {
    Flag,
    Off,
}

/// One ruleset's values, as read from the rules file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Rules {
    pub receipt_threshold_cents: i64,
    pub receipt_always_required_categories: Vec<LineCategory>,
    #[serde(
        rename = "mie_first_last_day_multiplier",
        deserialize_with = "basis_points"
    )]
    pub mie_first_last_day_bp: i64,
    #[serde(
        rename = "mie_single_day_multiplier",
        deserialize_with = "basis_points"
    )]
    pub mie_single_day_bp: i64,
    pub unallowable_categories: Vec<LineCategory>,
    pub covered_by_mie_categories: Vec<LineCategory>,
    pub lodging_over_cap_policy: LodgingOverCapPolicy,
    pub lodging_cap_tier_2_percent: i64,
    pub lodging_cap_tier_3_percent: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Rulesets {
    #[serde(rename = "JTR")]
    pub jtr: Rules,
    #[serde(rename = "FTR")]
    pub ftr: Rules,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RulesFile {
    pub rulesets: Rulesets,
}

/// A share written as 0.75 in the file, turned once into 7,500 basis points.
fn basis_points<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let share = f64::deserialize(deserializer)?;
    if !(0.0..=1.0).contains(&share) {
        return Err(serde::de::Error::custom(
            "a multiplier must be between 0 and 1",
        ));
    }
    Ok((share * WHOLE_BP as f64).round() as i64)
}

/// Reads a rules file. The error is worded for the owner.
pub fn parse_rules(text: &str) -> Result<RulesFile, String> {
    let unreadable = |why: String| format!("travel_rules.json could not be read: {why}");
    let file: RulesFile = serde_json::from_str(text).map_err(|e| unreadable(e.to_string()))?;
    for rules in [&file.rulesets.jtr, &file.rulesets.ftr] {
        if rules.receipt_threshold_cents < 0 {
            return Err(unreadable(
                "receipt_threshold_cents must be 0 or more".to_string(),
            ));
        }
        if rules.lodging_cap_tier_2_percent < 100
            || rules.lodging_cap_tier_3_percent < rules.lodging_cap_tier_2_percent
        {
            return Err(unreadable(
                "lodging_cap_tier_2_percent must be 100 or more, and tier 3 not below tier 2"
                    .to_string(),
            ));
        }
    }
    Ok(file)
}

impl RulesFile {
    pub fn for_ruleset(&self, ruleset: Ruleset) -> &Rules {
        match ruleset {
            Ruleset::Jtr => &self.rulesets.jtr,
            Ruleset::Ftr => &self.rulesets.ftr,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Severity {
    Info,
    Warning,
    Flag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FlagCode {
    UnallowableCharge,
    UnallowableAllowed,
    CoveredByMie,
    OverLodgingCap,
    OverLodgingCapTier2,
    OverLodgingCapTier3,
    MissingReceipt,
    MissingReceiptMemo,
    UnverifiedReceipts,
    SingleDayTrip,
    TripDatesInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComplianceFlag {
    pub code: FlagCode,
    pub severity: Severity,
    /// Plain words for the owner, with the amounts already formatted.
    pub message: String,
    pub receipt_id: Option<String>,
    pub line_item_id: Option<String>,
    /// Where that line sits in its receipt's `line_items`. Ids can repeat in a
    /// hand-edited or merged `trip.json`; a position cannot.
    pub line_index: Option<usize>,
}

/// Whole cents. `total_claimed` is `reimbursable` plus `non_reimbursable`, and
/// `reimbursable` is `gtcc` plus `personal`. The M&IE allowance stands apart:
/// it comes from the trip dates, not from receipts, and is in none of the totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SplitDisbursement {
    pub total_claimed_cents: i64,
    pub total_reimbursable_cents: i64,
    pub total_non_reimbursable_cents: i64,
    pub gtcc_reimbursement_cents: i64,
    pub personal_reimbursement_cents: i64,
    pub expected_mie_allowance_cents: i64,
}

/// What the engine decided about one line item. The export (`export.rs`) reads
/// this, so it never has to match a flag back to a line or apply a rule itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineOutcome {
    /// The line's total, or 0 when the rules leave it out of the reimbursable total.
    pub reimbursable_cents: i64,
    /// The message of every flag about this line, its receipt, or its lodging night.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComplianceReport {
    pub ruleset: Ruleset,
    /// First day through last day, both counted. 0 when the dates cannot be read.
    pub travel_days: i64,
    /// Most serious first.
    pub flags: Vec<ComplianceFlag>,
    /// How many flags are a Flag or a Warning; Info notes are not counted.
    pub flag_count: usize,
    pub split: SplitDisbursement,
    /// One entry per line item in the trip's own order: receipt by receipt, line
    /// by line. Kept in Rust for the export; the window does not get it.
    #[serde(skip)]
    pub lines: Vec<LineOutcome>,
}

/// Checks one trip against its ruleset. `missing_files` holds the ids of the
/// receipts whose file is not in `raw/`; the caller looks, because this code
/// may not touch the disk.
pub fn evaluate(
    trip: &TripWorkspace,
    rules: &RulesFile,
    missing_files: &[String],
) -> ComplianceReport {
    let rules = rules.for_ruleset(trip.ruleset);
    let ruleset = match trip.ruleset {
        Ruleset::Jtr => "JTR",
        Ruleset::Ftr => "FTR",
    };
    let cap = |cents: u64| i64::try_from(cents).unwrap_or(i64::MAX);
    let mut flags = Vec::new();
    let mut split = SplitDisbursement {
        total_claimed_cents: 0,
        total_reimbursable_cents: 0,
        total_non_reimbursable_cents: 0,
        gtcc_reimbursement_cents: 0,
        personal_reimbursement_cents: 0,
        expected_mie_allowance_cents: 0,
    };

    let travel_days = travel_days(&trip.start_date, &trip.end_date).unwrap_or(0);
    if travel_days == 0 {
        flags.push(trip_flag(
            FlagCode::TripDatesInvalid,
            Severity::Warning,
            "The trip dates could not be read, so no M&IE allowance is shown. Fix them in Trip Settings.".to_string(),
        ));
    } else {
        split.expected_mie_allowance_cents =
            mie_allowance(travel_days, cap(trip.mie_cap_cents), rules);
    }
    if travel_days == 1 {
        flags.push(trip_flag(
            FlagCode::SingleDayTrip,
            Severity::Info,
            format!(
                "This trip starts and ends on the same date. M&IE is shown at {}% of the Daily M&IE Cap, the single-day setting in travel_rules.json.",
                rules.mie_single_day_bp as f64 / 100.0
            ),
        ));
    }

    let unverified = trip
        .receipts
        .iter()
        .filter(|receipt| receipt.status != ReceiptStatus::Verified)
        .count();
    if unverified > 0 {
        flags.push(trip_flag(
            FlagCode::UnverifiedReceipts,
            Severity::Info,
            format!(
                "{unverified} of {} receipts are not Verified yet. The totals count their unchecked line items, and nothing for a receipt with no line items.",
                trip.receipts.len()
            ),
        ));
    }

    let mut nights: Vec<Night> = Vec::new();
    let mut lines: Vec<LineOutcome> = Vec::new();
    for receipt in &trip.receipts {
        // A flag about the whole receipt is noted on each of its lines.
        let mut receipt_note = None;
        if missing_files.contains(&receipt.id)
            && let Some(reasons) = receipt_required_for(receipt, rules)
        {
            // Ticking "Missing receipt memo" turns the flag into a reminder to write one.
            let (code, severity, what_next) = if receipt.missing_receipt_memo {
                (
                    FlagCode::MissingReceiptMemo,
                    Severity::Info,
                    "You marked it for a missing receipt memo: write the memo and file it in place of the receipt.",
                )
            } else {
                (
                    FlagCode::MissingReceipt,
                    Severity::Flag,
                    "Put the file back, or tick Missing receipt memo.",
                )
            };
            let message = format!(
                "The file {} is missing from this trip's raw folder. A receipt is required for {reasons}. {what_next}",
                receipt.original_filename
            );
            receipt_note = Some(message.clone());
            flags.push(ComplianceFlag {
                code,
                severity,
                message,
                receipt_id: Some(receipt.id.clone()),
                line_item_id: None,
                line_index: None,
            });
        }
        for (line_index, line) in receipt.line_items.iter().enumerate() {
            let amount = line.total_cents;
            let mut outcome = LineOutcome {
                reimbursable_cents: amount,
                notes: receipt_note.iter().cloned().collect(),
            };
            split.total_claimed_cents = split.total_claimed_cents.saturating_add(amount);
            let note = line
                .override_note
                .as_deref()
                .map(str::trim)
                .filter(|note| !note.is_empty());
            let unallowable = rules.unallowable_categories.contains(&line.category);
            // Meals and the like: the flat M&IE allowance pays for them whatever they cost.
            let covered_by_mie = rules.covered_by_mie_categories.contains(&line.category);
            let line_flag = |code, severity, message| ComplianceFlag {
                code,
                severity,
                message,
                receipt_id: Some(receipt.id.clone()),
                line_item_id: Some(line.id.clone()),
                line_index: Some(line_index),
            };

            if (unallowable || covered_by_mie) && note.is_none() {
                split.total_non_reimbursable_cents =
                    split.total_non_reimbursable_cents.saturating_add(amount);
                let described = match line.description.trim() {
                    "" => String::new(),
                    description => format!(" ({description})"),
                };
                let what = format!("{} of {}{described}", label(line.category), dollars(amount));
                outcome.reimbursable_cents = 0;
                let flag = if unallowable {
                    line_flag(
                        FlagCode::UnallowableCharge,
                        Severity::Flag,
                        format!(
                            "{what} is not reimbursable under the {ruleset} rules, so it is left out of the reimbursable total."
                        ),
                    )
                } else {
                    line_flag(
                        FlagCode::CoveredByMie,
                        Severity::Info,
                        format!(
                            "{what} is covered by the flat M&IE allowance, so it is left out of the reimbursable total. Allow it with a note only for a special circumstance."
                        ),
                    )
                };
                outcome.notes.push(flag.message.clone());
                flags.push(flag);
            } else {
                split.total_reimbursable_cents =
                    split.total_reimbursable_cents.saturating_add(amount);
                let paid_by = match line.payment_method {
                    PaymentMethod::Gtcc => &mut split.gtcc_reimbursement_cents,
                    PaymentMethod::Personal => &mut split.personal_reimbursement_cents,
                };
                *paid_by = paid_by.saturating_add(amount);
                if let (true, Some(note)) = (unallowable || covered_by_mie, note) {
                    let flag = line_flag(
                        FlagCode::UnallowableAllowed,
                        Severity::Info,
                        format!(
                            "{} of {} is counted as reimbursable because you allowed it. Your note: {note}",
                            label(line.category),
                            dollars(amount)
                        ),
                    );
                    outcome.notes.push(flag.message.clone());
                    flags.push(flag);
                }
            }

            if line.category == LineCategory::Lodging {
                // Charges on the same night are added; a charge with no date stands alone.
                let same_night = nights
                    .iter_mut()
                    .find(|night| !line.date.is_empty() && night.date == line.date);
                match same_night {
                    Some(night) => {
                        night.base_cents = night.base_cents.saturating_add(line.base_cents);
                        night.line = None;
                        night.charges.push(lines.len());
                    }
                    None => nights.push(Night {
                        date: &line.date,
                        base_cents: line.base_cents,
                        receipt_id: &receipt.id,
                        line: Some((&line.id, line_index)),
                        charges: vec![lines.len()],
                    }),
                }
            }
            lines.push(outcome);
        }
    }

    if rules.lodging_over_cap_policy == LodgingOverCapPolicy::Flag {
        for night in &nights {
            // A night is held to the cap of the month it falls in, when the trip
            // has one for that month (ADR-018); otherwise to the trip's one cap.
            let monthly = night
                .date
                .get(..7)
                .and_then(|month| Some((month, *trip.lodging_caps_by_month.get(month)?)));
            let lodging_cap = cap(monthly.map_or(trip.lodging_cap_cents, |(_, cents)| cents));
            if night.base_cents <= lodging_cap {
                continue;
            }
            let cap_name = match monthly {
                Some((month, _)) => {
                    format!("{} Daily Lodging Cap for {month}", dollars(lodging_cap))
                }
                None => format!("{} Daily Lodging Cap", dollars(lodging_cap)),
            };
            let which = match night.date {
                "" => "A lodging charge with no date".to_string(),
                date => format!("Lodging on {date}"),
            };
            // Whole-number percents, so no float: "over 200%" is base x 100 > cap x 200.
            let over = |percent: i64| {
                night.base_cents.saturating_mul(100) > lodging_cap.saturating_mul(percent)
            };
            let tier = [
                (
                    FlagCode::OverLodgingCapTier3,
                    rules.lodging_cap_tier_3_percent,
                ),
                (
                    FlagCode::OverLodgingCapTier2,
                    rules.lodging_cap_tier_2_percent,
                ),
            ]
            .into_iter()
            .find(|(_, percent)| over(*percent));
            let (code, severity, how_far) = match tier {
                Some((code, percent)) => (
                    code,
                    Severity::Flag,
                    format!(
                        "more than {percent}% of the {cap_name}. A night this far over needs its own level of approval."
                    ),
                ),
                None => (
                    FlagCode::OverLodgingCap,
                    Severity::Warning,
                    format!(
                        "{} over the {cap_name}.",
                        dollars(night.base_cents.saturating_sub(lodging_cap))
                    ),
                ),
            };
            let message = format!(
                "{which} is {} before tax, {how_far}",
                dollars(night.base_cents)
            );
            // Noted on every charge of that night, whichever receipt each is on.
            for &charge in &night.charges {
                lines[charge].notes.push(message.clone());
            }
            flags.push(ComplianceFlag {
                code,
                severity,
                message,
                receipt_id: Some(night.receipt_id.to_string()),
                line_item_id: night.line.map(|(id, _)| id.to_string()),
                line_index: night.line.map(|(_, index)| index),
            });
        }
    }

    // Stable, so flags of one severity stay in receipt order.
    flags.sort_by_key(|flag| std::cmp::Reverse(flag.severity));
    ComplianceReport {
        ruleset: trip.ruleset,
        travel_days,
        flag_count: flags
            .iter()
            .filter(|flag| flag.severity != Severity::Info)
            .count(),
        flags,
        split,
        lines,
    }
}

/// One night's lodging, before tax. `line` (its id and its place in the receipt)
/// is kept only while a single line makes it up.
struct Night<'a> {
    date: &'a str,
    base_cents: i64,
    receipt_id: &'a str,
    line: Option<(&'a str, usize)>,
    /// Where each charge of this night sits in the report's `lines`.
    charges: Vec<usize>,
}

fn trip_flag(code: FlagCode, severity: Severity, message: String) -> ComplianceFlag {
    ComplianceFlag {
        code,
        severity,
        message,
        receipt_id: None,
        line_item_id: None,
        line_index: None,
    }
}

/// What makes this receipt's file required, in words, or `None` if the rules do not ask for one.
fn receipt_required_for(receipt: &ReceiptItem, rules: &Rules) -> Option<String> {
    let threshold = rules.receipt_threshold_cents;
    let mut reasons: Vec<String> = Vec::new();
    let mut receipt_total: i64 = 0;
    let mut a_line_reaches_the_threshold = false;
    for line in &receipt.line_items {
        receipt_total = receipt_total.saturating_add(line.total_cents);
        if rules
            .receipt_always_required_categories
            .contains(&line.category)
        {
            let reason = label(line.category).to_string();
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        } else if line.total_cents >= threshold {
            a_line_reaches_the_threshold = true;
        }
    }
    if a_line_reaches_the_threshold {
        reasons.push(format!("an expense of {} or more", dollars(threshold)));
    } else if reasons.is_empty() && !receipt.line_items.is_empty() && receipt_total >= threshold {
        // One receipt itemized into smaller lines is still one receipt of that size.
        reasons.push(format!("a receipt total of {} or more", dollars(threshold)));
    }
    (!reasons.is_empty()).then(|| reasons.join(", "))
}

/// Days since 1970-01-01 for a real calendar date written `YYYY-MM-DD`.
fn day_number(date: &str) -> Option<i64> {
    if !is_iso_date(date) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| date[range].parse::<i64>().ok();
    let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_length = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=month_length).contains(&day) {
        return None;
    }
    // The standard days-from-civil count: years run March to February, so a
    // leap day is the last day of its year and the month lengths form a pattern.
    let year = if month <= 2 { year - 1 } else { year };
    let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

/// First day through last day, both counted. `None` if a date is not a real
/// date or the trip ends before it starts.
fn travel_days(start_date: &str, end_date: &str) -> Option<i64> {
    let days = day_number(end_date)? - day_number(start_date)? + 1;
    (days >= 1).then_some(days)
}

/// A share of a cents amount, to the nearest cent; exactly half a cent rounds up.
fn share_of(cents: i64, share_bp: i64) -> i64 {
    cents.saturating_mul(share_bp).saturating_add(WHOLE_BP / 2) / WHOLE_BP
}

/// The M&IE a trip of `days` days is expected to pay: the reduced share on the
/// first and last day and the full cap on the days between.
fn mie_allowance(days: i64, cap_cents: i64, rules: &Rules) -> i64 {
    if days == 1 {
        return share_of(cap_cents, rules.mie_single_day_bp);
    }
    share_of(cap_cents, rules.mie_first_last_day_bp)
        .saturating_mul(2)
        .saturating_add(cap_cents.saturating_mul(days - 2))
}

/// A category as the line-item editor shows it.
pub fn label(category: LineCategory) -> &'static str {
    match category {
        LineCategory::Lodging => "Lodging",
        LineCategory::LodgingTax => "Lodging Tax",
        LineCategory::RentalCar => "Rental Car",
        LineCategory::RentalCarTax => "Rental Car Tax",
        LineCategory::Airfare => "Airfare",
        LineCategory::Parking => "Parking",
        LineCategory::Tolls => "Tolls",
        LineCategory::Fuel => "Fuel",
        LineCategory::Baggage => "Baggage",
        LineCategory::Transit => "Transit",
        LineCategory::Meal => "Meal",
        LineCategory::Alcohol => "Alcohol",
        LineCategory::RoomService => "Room Service",
        LineCategory::Valet => "Valet",
        LineCategory::LdwCdw => "LDW/CDW",
        LineCategory::Other => "Other",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::trip::LineItem;
    use LineCategory::*;
    use PaymentMethod::{Gtcc, Personal};

    /// The owner's defaults, written out so each test shows the values it relies on.
    pub(crate) fn rules() -> Rules {
        Rules {
            receipt_threshold_cents: 7_500,
            receipt_always_required_categories: vec![
                Lodging,
                LodgingTax,
                RentalCar,
                RentalCarTax,
                Airfare,
            ],
            mie_first_last_day_bp: 7_500,
            mie_single_day_bp: 10_000,
            unallowable_categories: vec![Alcohol, Valet, LdwCdw],
            covered_by_mie_categories: vec![Meal, RoomService],
            lodging_over_cap_policy: LodgingOverCapPolicy::Flag,
            lodging_cap_tier_2_percent: 200,
            lodging_cap_tier_3_percent: 300,
        }
    }

    pub(crate) fn for_both(rules: Rules) -> RulesFile {
        RulesFile {
            rulesets: Rulesets {
                jtr: rules.clone(),
                ftr: rules,
            },
        }
    }

    /// A JTR trip with a $120.00 lodging cap and a $50.00 M&IE cap.
    pub(crate) fn trip(start: &str, end: &str, receipts: Vec<ReceiptItem>) -> TripWorkspace {
        TripWorkspace {
            id: "trip-1".to_string(),
            name: "Test".to_string(),
            start_date: start.to_string(),
            end_date: end.to_string(),
            location: "Test City".to_string(),
            ruleset: Ruleset::Jtr,
            lodging_cap_cents: 12_000,
            lodging_caps_by_month: std::collections::BTreeMap::new(),
            mie_cap_cents: 5_000,
            default_payment_method: Gtcc,
            receipts,
        }
    }

    pub(crate) fn week(receipts: Vec<ReceiptItem>) -> TripWorkspace {
        trip("2026-01-12", "2026-01-16", receipts)
    }

    pub(crate) fn line(
        id: &str,
        category: LineCategory,
        date: &str,
        base_cents: i64,
        tax_cents: i64,
        payment_method: PaymentMethod,
    ) -> LineItem {
        LineItem {
            id: id.to_string(),
            date: date.to_string(),
            category,
            description: String::new(),
            base_cents,
            tax_cents,
            total_cents: base_cents + tax_cents,
            payment_method,
            notes: None,
            override_note: None,
        }
    }

    /// A Verified receipt, so the "not Verified yet" note stays out of the way.
    pub(crate) fn receipt(id: &str, line_items: Vec<LineItem>) -> ReceiptItem {
        ReceiptItem {
            id: id.to_string(),
            original_filename: format!("{id}.pdf"),
            relative_path: format!("raw/{id}.pdf"),
            status: ReceiptStatus::Verified,
            line_items,
            ..ReceiptItem::default()
        }
    }

    fn check(trip: &TripWorkspace) -> ComplianceReport {
        evaluate(trip, &for_both(rules()), &[])
    }

    fn codes(report: &ComplianceReport) -> Vec<FlagCode> {
        report.flags.iter().map(|flag| flag.code).collect()
    }

    fn the_flag(report: &ComplianceReport, code: FlagCode) -> &ComplianceFlag {
        let mut found = report.flags.iter().filter(|flag| flag.code == code);
        let flag = found.next().expect("the flag is present");
        assert!(found.next().is_none(), "only one such flag");
        flag
    }

    #[test]
    fn the_shipped_rules_file_holds_the_owners_defaults_for_both_rulesets() {
        let file = parse_rules(DEFAULT_RULES).unwrap();

        assert_eq!(file.rulesets.jtr, rules());
        assert_eq!(file.rulesets.ftr, rules());
    }

    #[test]
    fn a_rules_file_with_a_bad_value_is_refused_in_plain_words() {
        let with = |from: &str, to: &str| {
            assert!(DEFAULT_RULES.contains(from), "{from}");
            parse_rules(&DEFAULT_RULES.replace(from, to))
        };

        let too_big = with(
            "\"mie_first_last_day_multiplier\": 0.75,",
            "\"mie_first_last_day_multiplier\": 1.5,",
        );
        assert!(too_big.unwrap_err().contains("between 0 and 1"));
        let unknown_category = with("\"Alcohol\", \"Valet\"", "\"Alcohol\", \"Cigars\"");
        assert!(unknown_category.unwrap_err().contains("travel_rules.json"));
        assert!(
            with(
                "\"lodging_over_cap_policy\": \"flag\"",
                "\"lodging_policy\": \"flag\""
            )
            .is_err()
        );
        assert!(
            with(
                "\"receipt_threshold_cents\": 7500,",
                "\"receipt_threshold_cents\": -1,"
            )
            .is_err()
        );
        assert!(parse_rules("not json").is_err());
    }

    #[test]
    fn mie_pays_the_reduced_share_on_the_first_and_last_day() {
        let report = check(&week(vec![]));

        assert_eq!(report.travel_days, 5);
        // 2 days at 75% of $50.00, 3 full days.
        assert_eq!(
            report.split.expected_mie_allowance_cents,
            2 * 3_750 + 3 * 5_000
        );
        assert!(report.flags.is_empty());
    }

    #[test]
    fn mie_for_a_two_day_trip_is_two_reduced_days() {
        let report = check(&trip("2026-01-12", "2026-01-13", vec![]));

        assert_eq!(report.travel_days, 2);
        assert_eq!(report.split.expected_mie_allowance_cents, 7_500);
    }

    #[test]
    fn mie_for_a_single_day_trip_uses_the_single_day_setting_and_says_so() {
        let one_day = trip("2026-01-12", "2026-01-12", vec![]);

        let full = check(&one_day);
        assert_eq!(full.travel_days, 1);
        assert_eq!(full.split.expected_mie_allowance_cents, 5_000);
        let note = the_flag(&full, FlagCode::SingleDayTrip);
        assert_eq!(note.severity, Severity::Info);
        assert!(note.message.contains("100%"), "{}", note.message);
        assert_eq!(full.flag_count, 0);

        let reduced = Rules {
            mie_single_day_bp: 7_500,
            ..rules()
        };
        let report = evaluate(&one_day, &for_both(reduced), &[]);
        assert_eq!(report.split.expected_mie_allowance_cents, 3_750);
        assert!(
            the_flag(&report, FlagCode::SingleDayTrip)
                .message
                .contains("75%")
        );
    }

    #[test]
    fn mie_rounds_half_a_cent_up_on_each_reduced_day() {
        let with_cap = |mie_cap_cents, end: &str| {
            let trip = TripWorkspace {
                mie_cap_cents,
                ..trip("2026-01-12", end, vec![])
            };
            check(&trip).split.expected_mie_allowance_cents
        };

        // 75% of $50.01 is 3750.75 cents, of $50.02 is 3751.5 cents, of $50.03 is 3752.25 cents.
        assert_eq!(with_cap(5_001, "2026-01-13"), 2 * 3_751);
        assert_eq!(with_cap(5_002, "2026-01-13"), 2 * 3_752);
        assert_eq!(with_cap(5_003, "2026-01-14"), 2 * 3_752 + 5_003);
    }

    #[test]
    fn travel_days_count_across_month_ends_year_ends_and_leap_days() {
        let days = |start, end| check(&trip(start, end, vec![])).travel_days;

        assert_eq!(days("2028-02-27", "2028-03-01"), 4);
        assert_eq!(days("2026-02-27", "2026-03-01"), 3);
        assert_eq!(days("2026-12-30", "2027-01-02"), 4);
        assert_eq!(days("2026-01-01", "2026-12-31"), 365);
    }

    #[test]
    fn trip_dates_that_cannot_be_read_give_no_mie_and_a_warning() {
        for (start, end) in [
            ("2026-01-16", "2026-01-12"),
            ("2026-02-31", "2026-03-02"),
            ("2026-13-01", "2026-13-02"),
            ("", "2026-01-12"),
        ] {
            let report = check(&trip(start, end, vec![]));

            assert_eq!(report.travel_days, 0, "{start} to {end}");
            assert_eq!(report.split.expected_mie_allowance_cents, 0);
            let flag = the_flag(&report, FlagCode::TripDatesInvalid);
            assert_eq!(flag.severity, Severity::Warning);
            assert_eq!(report.flag_count, 1);
        }
    }

    #[test]
    fn unallowable_lines_are_flagged_and_left_out_of_the_reimbursable_total() {
        let report = check(&week(vec![
            receipt(
                "hotel",
                vec![
                    line("room", Lodging, "2026-01-12", 11_000, 0, Gtcc),
                    line("valet", Valet, "2026-01-12", 3_500, 0, Gtcc),
                    line("wine", Alcohol, "2026-01-12", 1_400, 50, Personal),
                ],
            ),
            receipt(
                "car",
                vec![line("waiver", LdwCdw, "2026-01-13", 2_000, 100, Gtcc)],
            ),
        ]));

        let flagged: Vec<_> = report
            .flags
            .iter()
            .map(|f| {
                (
                    f.code,
                    f.severity,
                    f.receipt_id.as_deref(),
                    f.line_item_id.as_deref(),
                )
            })
            .collect();
        let unallowable = |receipt, line| {
            (
                FlagCode::UnallowableCharge,
                Severity::Flag,
                Some(receipt),
                Some(line),
            )
        };
        assert_eq!(
            flagged,
            [
                unallowable("hotel", "valet"),
                unallowable("hotel", "wine"),
                unallowable("car", "waiver"),
            ]
        );
        assert_eq!(report.flag_count, 3);
        let wine = &report.flags[1].message;
        assert!(
            wine.contains("Alcohol") && wine.contains("$14.50") && wine.contains("JTR"),
            "{wine}"
        );
        assert!(report.flags[2].message.contains("LDW/CDW"));
        assert_eq!(report.split.total_claimed_cents, 18_050);
        assert_eq!(
            report.split.total_non_reimbursable_cents,
            3_500 + 1_450 + 2_100
        );
        assert_eq!(report.split.total_reimbursable_cents, 11_000);
    }

    #[test]
    fn a_line_the_owner_allowed_with_a_note_is_reimbursable_and_keeps_an_info_note() {
        let mut valet = line("valet", Valet, "2026-01-12", 3_500, 0, Personal);
        valet.override_note = Some("Valet was the only parking at the hotel.".to_string());
        let mut blank = line("wine", Alcohol, "2026-01-12", 1_400, 0, Personal);
        blank.override_note = Some("   ".to_string());

        let report = check(&week(vec![receipt("hotel", vec![valet, blank])]));

        // The line with a real note counts; a blank note allows nothing.
        assert_eq!(
            codes(&report),
            [FlagCode::UnallowableCharge, FlagCode::UnallowableAllowed]
        );
        let allowed = the_flag(&report, FlagCode::UnallowableAllowed);
        assert_eq!(allowed.severity, Severity::Info);
        assert_eq!(allowed.line_item_id.as_deref(), Some("valet"));
        assert!(
            allowed.message.contains("only parking"),
            "{}",
            allowed.message
        );
        assert_eq!(report.flag_count, 1);
        assert_eq!(report.split.total_reimbursable_cents, 3_500);
        assert_eq!(report.split.personal_reimbursement_cents, 3_500);
        assert_eq!(report.split.total_non_reimbursable_cents, 1_400);
    }

    #[test]
    fn lodging_over_the_cap_is_flagged_per_night_on_the_rate_before_tax() {
        let stay = week(vec![
            receipt(
                "hotel",
                vec![
                    // Exactly at the $120.00 cap; the tax does not count toward it.
                    line("mon", Lodging, "2026-01-12", 12_000, 0, Gtcc),
                    line("mon-tax", LodgingTax, "2026-01-12", 1_560, 0, Gtcc),
                    line("tue", Lodging, "2026-01-13", 12_001, 1_560, Gtcc),
                    // Two charges on one night are added together.
                    line("wed", Lodging, "2026-01-14", 9_000, 0, Gtcc),
                ],
            ),
            receipt(
                "upgrade",
                vec![line("wed-2", Lodging, "2026-01-14", 4_000, 0, Personal)],
            ),
        ]);

        let report = check(&stay);

        let over: Vec<_> = report
            .flags
            .iter()
            .map(|f| {
                (
                    f.code,
                    f.severity,
                    f.receipt_id.as_deref(),
                    f.line_item_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            over,
            [
                (
                    FlagCode::OverLodgingCap,
                    Severity::Warning,
                    Some("hotel"),
                    Some("tue")
                ),
                (
                    FlagCode::OverLodgingCap,
                    Severity::Warning,
                    Some("hotel"),
                    None
                ),
            ]
        );
        let tuesday = &report.flags[0].message;
        assert!(
            tuesday.contains("2026-01-13")
                && tuesday.contains("$120.01")
                && tuesday.contains("$0.01"),
            "{tuesday}"
        );
        assert!(report.flags[1].message.contains("$130.00"));
        // A flag only: the amount over the cap still counts as reimbursable.
        assert_eq!(report.split.total_non_reimbursable_cents, 0);

        let off = Rules {
            lodging_over_cap_policy: LodgingOverCapPolicy::Off,
            ..rules()
        };
        assert!(evaluate(&stay, &for_both(off), &[]).flags.is_empty());
    }

    #[test]
    fn a_lodging_night_is_held_to_the_cap_of_its_month_when_the_trip_has_monthly_caps() {
        // GSA's rate for this trip is $188.00 in February and $258.00 in March.
        let seasonal = TripWorkspace {
            lodging_cap_cents: 18_800,
            lodging_caps_by_month: [("2027-02", 18_800), ("2027-03", 25_800)]
                .into_iter()
                .map(|(month, cents)| (month.to_string(), cents))
                .collect(),
            ..trip(
                "2027-02-26",
                "2027-03-04",
                vec![receipt(
                    "hotel",
                    vec![
                        line("feb", Lodging, "2027-02-27", 20_000, 0, Gtcc),
                        line("mar-under", Lodging, "2027-03-01", 20_000, 0, Gtcc),
                        line("mar-over", Lodging, "2027-03-02", 30_000, 0, Gtcc),
                        // More than 200% of March's cap, and under 300% of it:
                        // against February's cap it would be over 300%.
                        line("mar-far", Lodging, "2027-03-03", 60_000, 0, Gtcc),
                        // No cap for April, and no date at all: the trip's own cap.
                        line("apr", Lodging, "2027-04-01", 20_000, 0, Gtcc),
                        line("undated", Lodging, "", 20_000, 0, Gtcc),
                    ],
                )],
            )
        };

        let report = check(&seasonal);

        let flagged: Vec<_> = report
            .flags
            .iter()
            .map(|f| (f.code, f.line_item_id.as_deref()))
            .collect();
        assert_eq!(
            flagged,
            [
                (FlagCode::OverLodgingCapTier2, Some("mar-far")),
                (FlagCode::OverLodgingCap, Some("feb")),
                (FlagCode::OverLodgingCap, Some("mar-over")),
                (FlagCode::OverLodgingCap, Some("apr")),
                (FlagCode::OverLodgingCap, Some("undated")),
            ]
        );
        let message_for = |id: &str| {
            let flag = report
                .flags
                .iter()
                .find(|f| f.line_item_id.as_deref() == Some(id));
            flag.unwrap().message.clone()
        };
        // Each message names the cap the night was held to, and its month when it is a monthly one.
        assert!(
            message_for("feb").contains("$12.00 over the $188.00 Daily Lodging Cap for 2027-02"),
            "{}",
            message_for("feb")
        );
        assert!(
            message_for("mar-over")
                .contains("$42.00 over the $258.00 Daily Lodging Cap for 2027-03"),
            "{}",
            message_for("mar-over")
        );
        assert!(
            message_for("mar-far")
                .contains("more than 200% of the $258.00 Daily Lodging Cap for 2027-03"),
            "{}",
            message_for("mar-far")
        );
        assert!(
            message_for("apr").ends_with("$12.00 over the $188.00 Daily Lodging Cap."),
            "{}",
            message_for("apr")
        );
        assert!(
            message_for("undated").ends_with("$12.00 over the $188.00 Daily Lodging Cap."),
            "{}",
            message_for("undated")
        );
    }

    #[test]
    fn lodging_with_no_date_is_checked_one_line_at_a_time() {
        let report = check(&week(vec![receipt(
            "hotel",
            vec![
                line("a", Lodging, "", 9_000, 0, Gtcc),
                line("b", Lodging, "", 9_000, 0, Gtcc),
                line("c", Lodging, "", 12_500, 0, Gtcc),
            ],
        )]));

        let flag = the_flag(&report, FlagCode::OverLodgingCap);
        assert_eq!(flag.line_item_id.as_deref(), Some("c"));
        assert!(flag.message.contains("no date"), "{}", flag.message);
    }

    #[test]
    fn flags_on_lines_that_share_an_id_say_which_line_by_its_position() {
        // A hand-edited or merged trip.json can repeat a line id.
        let report = check(&week(vec![receipt(
            "hotel",
            vec![
                line("room", Lodging, "2026-01-12", 12_000, 0, Gtcc),
                line("dup", Valet, "2026-01-12", 3_500, 0, Gtcc),
                line("dup", Alcohol, "2026-01-12", 1_450, 0, Gtcc),
                line("dup", Lodging, "2026-01-13", 13_000, 0, Gtcc),
            ],
        )]));

        let where_: Vec<_> = report
            .flags
            .iter()
            .map(|f| (f.code, f.line_item_id.as_deref(), f.line_index))
            .collect();
        assert_eq!(
            where_,
            [
                (FlagCode::UnallowableCharge, Some("dup"), Some(1)),
                (FlagCode::UnallowableCharge, Some("dup"), Some(2)),
                (FlagCode::OverLodgingCap, Some("dup"), Some(3)),
            ]
        );
        // A flag about a whole receipt or the whole trip names no line.
        let missing = evaluate(
            &week(vec![receipt(
                "garage",
                vec![line("a", Parking, "2026-01-12", 8_000, 0, Gtcc)],
            )]),
            &for_both(rules()),
            &["garage".to_string()],
        );
        assert_eq!(
            the_flag(&missing, FlagCode::MissingReceipt).line_index,
            None
        );
    }

    #[test]
    fn a_missing_receipt_file_is_flagged_at_the_threshold_or_for_a_required_category() {
        let trip = week(vec![
            receipt(
                "parking-at",
                vec![line("p1", Parking, "2026-01-12", 7_000, 500, Gtcc)],
            ),
            receipt(
                "parking-under",
                vec![line("p2", Parking, "2026-01-12", 7_499, 0, Gtcc)],
            ),
            receipt(
                "flight",
                vec![line("f1", Airfare, "2026-01-12", 2_000, 0, Gtcc)],
            ),
            receipt(
                "tolls-here",
                vec![line("t1", Tolls, "2026-01-12", 9_000, 0, Gtcc)],
            ),
            receipt("not-parsed", vec![]),
        ]);
        // One receipt split into two lines that are each under $75.00 but add up to $80.00.
        let mut trip = trip;
        trip.receipts.push(receipt(
            "taxi-split",
            vec![
                line("fare", Transit, "2026-01-12", 6_800, 0, Personal),
                line("tip", Transit, "2026-01-12", 1_200, 0, Personal),
            ],
        ));
        let missing = [
            "parking-at",
            "parking-under",
            "flight",
            "not-parsed",
            "taxi-split",
        ]
        .map(String::from);

        let report = evaluate(&trip, &for_both(rules()), &missing);

        let flagged: Vec<_> = report
            .flags
            .iter()
            .map(|f| {
                (
                    f.code,
                    f.severity,
                    f.receipt_id.as_deref(),
                    f.line_item_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            flagged,
            [
                (
                    FlagCode::MissingReceipt,
                    Severity::Flag,
                    Some("parking-at"),
                    None
                ),
                (
                    FlagCode::MissingReceipt,
                    Severity::Flag,
                    Some("flight"),
                    None
                ),
                (
                    FlagCode::MissingReceipt,
                    Severity::Flag,
                    Some("taxi-split"),
                    None
                ),
            ]
        );
        let parking = &report.flags[0].message;
        assert!(
            parking.contains("parking-at.pdf") && parking.contains("an expense of $75.00 or more"),
            "{parking}"
        );
        assert!(report.flags[1].message.contains("Airfare"));
        let split = &report.flags[2].message;
        assert!(
            split.contains("a receipt total of $75.00 or more"),
            "{split}"
        );
        // A missing file is a flag only; the amounts still count.
        assert_eq!(report.split.total_non_reimbursable_cents, 0);
    }

    #[test]
    fn meals_are_covered_by_mie_and_left_out_unless_allowed_with_a_note() {
        let mut working_lunch = line("lunch", Meal, "2026-01-13", 1_800, 0, Personal);
        working_lunch.override_note =
            Some("Conference fee did not include it; AO approved.".to_string());
        let report = check(&week(vec![receipt(
            "food",
            vec![
                line("dinner", Meal, "2026-01-12", 2_000, 0, Personal),
                line("breakfast", RoomService, "2026-01-13", 1_500, 0, Gtcc),
                working_lunch,
                line("ride", Transit, "2026-01-12", 1_000, 0, Personal),
            ],
        )]));

        let noted: Vec<_> = report
            .flags
            .iter()
            .map(|f| (f.code, f.severity, f.line_item_id.as_deref()))
            .collect();
        assert_eq!(
            noted,
            [
                (FlagCode::CoveredByMie, Severity::Info, Some("dinner")),
                (FlagCode::CoveredByMie, Severity::Info, Some("breakfast")),
                (FlagCode::UnallowableAllowed, Severity::Info, Some("lunch")),
            ]
        );
        // Nothing here needs fixing, so nothing is counted as a flag.
        assert_eq!(report.flag_count, 0);
        let dinner = &report.flags[0].message;
        assert!(
            dinner.contains("Meal of $20.00") && dinner.contains("M&IE"),
            "{dinner}"
        );
        assert_eq!(report.split.total_claimed_cents, 6_300);
        assert_eq!(report.split.total_reimbursable_cents, 2_800);
        assert_eq!(report.split.personal_reimbursement_cents, 2_800);
        assert_eq!(report.split.total_non_reimbursable_cents, 3_500);
        // The flat allowance is paid whatever was spent on meals.
        assert_eq!(report.split.expected_mie_allowance_cents, 22_500);
    }

    #[test]
    fn lodging_far_over_the_cap_gets_its_own_kind_of_flag_at_each_tier() {
        // Cap $120.00: 200% is $240.00 and 300% is $360.00.
        let report = check(&week(vec![receipt(
            "hotel",
            vec![
                line("at-200", Lodging, "2026-01-12", 24_000, 0, Gtcc),
                line("over-200", Lodging, "2026-01-13", 24_001, 0, Gtcc),
                line("at-300", Lodging, "2026-01-14", 36_000, 0, Gtcc),
                line("over-300", Lodging, "2026-01-15", 36_001, 0, Gtcc),
            ],
        )]));

        let nights: Vec<_> = report
            .flags
            .iter()
            .map(|f| (f.code, f.severity, f.line_item_id.as_deref()))
            .collect();
        // One flag per night, the highest kind it reaches; the serious ones come first.
        assert_eq!(
            nights,
            [
                (
                    FlagCode::OverLodgingCapTier2,
                    Severity::Flag,
                    Some("over-200")
                ),
                (
                    FlagCode::OverLodgingCapTier2,
                    Severity::Flag,
                    Some("at-300")
                ),
                (
                    FlagCode::OverLodgingCapTier3,
                    Severity::Flag,
                    Some("over-300")
                ),
                (FlagCode::OverLodgingCap, Severity::Warning, Some("at-200")),
            ]
        );
        let second = &report.flags[0].message;
        assert!(
            second.contains("$240.01") && second.contains("200%"),
            "{second}"
        );
        assert!(report.flags[2].message.contains("300%"));
        assert_eq!(report.flag_count, 4);
    }

    #[test]
    fn a_missing_receipt_marked_for_a_memo_becomes_a_reminder_to_write_it() {
        let mut flight = receipt(
            "flight",
            vec![line("f1", Airfare, "2026-01-12", 2_000, 0, Gtcc)],
        );
        flight.missing_receipt_memo = true;
        // Ticked on a receipt whose file is there: nothing to remind about.
        let mut taxi = receipt(
            "taxi",
            vec![line("t1", Transit, "2026-01-12", 9_000, 0, Gtcc)],
        );
        taxi.missing_receipt_memo = true;
        let trip = week(vec![flight, taxi]);

        let report = evaluate(&trip, &for_both(rules()), &["flight".to_string()]);

        let memo = the_flag(&report, FlagCode::MissingReceiptMemo);
        assert_eq!(memo.severity, Severity::Info);
        assert_eq!(memo.receipt_id.as_deref(), Some("flight"));
        assert!(
            memo.message.contains("missing receipt memo"),
            "{}",
            memo.message
        );
        assert_eq!(report.flags.len(), 1);
        assert_eq!(report.flag_count, 0);
    }

    #[test]
    fn split_disbursement_adds_up_by_payment_method_in_whole_cents() {
        let report = check(&week(vec![
            receipt(
                "hotel",
                vec![
                    line("room", Lodging, "2026-01-12", 11_000, 1_433, Gtcc),
                    line("valet", Valet, "2026-01-12", 3_500, 0, Gtcc),
                ],
            ),
            receipt(
                "taxi",
                vec![
                    line("ride", Transit, "2026-01-12", 2_301, 0, Personal),
                    line("wine", Alcohol, "2026-01-12", 999, 0, Personal),
                    // A refund comes off the total it was paid from.
                    line("refund", Transit, "2026-01-13", -301, 0, Personal),
                ],
            ),
        ]));

        assert_eq!(
            report.split,
            SplitDisbursement {
                total_claimed_cents: 18_932,
                total_reimbursable_cents: 14_433,
                total_non_reimbursable_cents: 4_499,
                gtcc_reimbursement_cents: 12_433,
                personal_reimbursement_cents: 2_000,
                expected_mie_allowance_cents: 22_500,
            }
        );
        let split = &report.split;
        assert_eq!(
            split.total_claimed_cents,
            split.total_reimbursable_cents + split.total_non_reimbursable_cents
        );
        assert_eq!(
            split.total_reimbursable_cents,
            split.gtcc_reimbursement_cents + split.personal_reimbursement_cents
        );
    }

    #[test]
    fn the_trips_ruleset_picks_which_rules_apply() {
        let file = RulesFile {
            rulesets: Rulesets {
                jtr: rules(),
                ftr: Rules {
                    mie_first_last_day_bp: 5_000,
                    unallowable_categories: vec![],
                    ..rules()
                },
            },
        };
        let jtr = week(vec![receipt(
            "bar",
            vec![line("wine", Alcohol, "2026-01-12", 1_000, 0, Gtcc)],
        )]);
        let ftr = TripWorkspace {
            ruleset: Ruleset::Ftr,
            ..jtr.clone()
        };

        let under_jtr = evaluate(&jtr, &file, &[]);
        let under_ftr = evaluate(&ftr, &file, &[]);

        assert_eq!(under_jtr.ruleset, Ruleset::Jtr);
        assert_eq!(codes(&under_jtr), [FlagCode::UnallowableCharge]);
        assert_eq!(under_jtr.split.total_reimbursable_cents, 0);
        assert_eq!(under_jtr.split.expected_mie_allowance_cents, 22_500);
        assert_eq!(under_ftr.ruleset, Ruleset::Ftr);
        assert!(under_ftr.flags.is_empty());
        assert_eq!(under_ftr.split.total_reimbursable_cents, 1_000);
        assert_eq!(under_ftr.split.expected_mie_allowance_cents, 20_000);
    }

    #[test]
    fn receipts_not_verified_yet_get_one_info_note_and_serious_flags_come_first() {
        let mut parsed = receipt(
            "bar",
            vec![line("wine", Alcohol, "2026-01-12", 1_000, 0, Gtcc)],
        );
        parsed.status = ReceiptStatus::NeedsReview;
        let mut pending = receipt("new", vec![]);
        pending.status = ReceiptStatus::Pending;

        let report = check(&week(vec![parsed, pending, receipt("done", vec![])]));

        assert_eq!(
            codes(&report),
            [FlagCode::UnallowableCharge, FlagCode::UnverifiedReceipts]
        );
        let note = the_flag(&report, FlagCode::UnverifiedReceipts);
        assert_eq!(note.severity, Severity::Info);
        assert!(note.message.contains("2 of 3"), "{}", note.message);
        assert_eq!(report.flag_count, 1);
    }

    #[test]
    fn the_report_reaches_the_window_in_the_shape_the_frontend_reads() {
        let report = check(&week(vec![receipt(
            "bar",
            vec![line("wine", Alcohol, "2026-01-12", 1_000, 0, Gtcc)],
        )]));

        let json = serde_json::to_value(&report).unwrap();

        assert_eq!(json["ruleset"], "JTR");
        assert_eq!(json["flags"][0]["code"], "UNALLOWABLE_CHARGE");
        assert_eq!(json["flags"][0]["severity"], "Flag");
        assert_eq!(json["flags"][0]["receipt_id"], "bar");
        assert_eq!(json["flags"][0]["line_item_id"], "wine");
        assert_eq!(json["flag_count"], 1);
        assert_eq!(json["split"]["total_non_reimbursable_cents"], 1_000);
        assert_eq!(json["split"]["expected_mie_allowance_cents"], 22_500);
        // The per-line answers are for the export and stay in Rust.
        assert!(json.get("lines").is_none());
    }

    #[test]
    fn each_line_gets_its_own_answer_and_the_notes_that_are_about_it() {
        // One folio: a night under the cap, a night of two charges that goes
        // over it together, and a drink. Its file is missing. The taxi is fine.
        let folio = receipt(
            "hotel",
            vec![
                line("l1", Lodging, "2026-01-12", 10_000, 0, Gtcc),
                line("l2", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l3", Lodging, "2026-01-13", 9_000, 0, Gtcc),
                line("l4", Alcohol, "2026-01-13", 900, 0, Gtcc),
            ],
        );
        let taxi = receipt(
            "taxi",
            vec![line("l1", Transit, "2026-01-12", 1_200, 0, Personal)],
        );

        let report = evaluate(
            &week(vec![folio, taxi]),
            &for_both(rules()),
            &["hotel".to_string()],
        );

        let missing = the_flag(&report, FlagCode::MissingReceipt).message.clone();
        let over_cap = the_flag(&report, FlagCode::OverLodgingCap).message.clone();
        let alcohol = the_flag(&report, FlagCode::UnallowableCharge)
            .message
            .clone();
        let outcome = |reimbursable_cents, notes: &[&String]| LineOutcome {
            reimbursable_cents,
            notes: notes.iter().map(|note| note.to_string()).collect(),
        };
        assert_eq!(
            report.lines,
            vec![
                outcome(10_000, &[&missing]),
                outcome(9_000, &[&missing, &over_cap]),
                outcome(9_000, &[&missing, &over_cap]),
                outcome(0, &[&missing, &alcohol]),
                outcome(1_200, &[]),
            ]
        );
    }
}
