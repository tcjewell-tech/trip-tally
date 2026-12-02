//! Per diem rates from the GSA Per Diem API (https://open.gsa.gov/api/perdiem/),
//! which covers the lower 48 states and DC. Alaska, Hawaii, US territories and
//! foreign rates are DoD's and the State Department's and are not looked up.
//! Everything but `fetch` is pure: text in, plain result out.

use crate::trip::is_iso_date;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const API_URL: &str = "https://api.gsa.gov/travel/perdiem/v2/rates";

/// What the trip form fills in from a lookup. Money is whole cents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PerDiemLookup {
    pub city: String,
    pub county: String,
    pub state: String,
    /// The federal fiscal year the rates belong to (it starts on October 1).
    pub fiscal_year: i32,
    /// The lodging rate for the month the trip starts in.
    pub lodging_cap_cents: i64,
    pub mie_cap_cents: i64,
    /// The lodging rate is not the same for every month the trip touches, or
    /// the trip runs into the next fiscal year. The form's one cap cannot show that.
    pub lodging_varies: bool,
    /// GSA has no special rate for this place; this is the standard rate.
    pub standard_rate: bool,
}

// The parts of GSA's answer that are used. Dollar amounts arrive as whole numbers.
#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    rates: Option<Vec<Area>>,
}

#[derive(Deserialize)]
struct Area {
    #[serde(default)]
    rate: Vec<Rate>,
    #[serde(default)]
    state: Option<String>,
}

#[derive(Deserialize)]
struct Rate {
    months: Months,
    meals: i64,
    #[serde(default)]
    county: Option<String>,
    #[serde(default)]
    city: Option<String>,
    #[serde(default, rename = "standardRate")]
    standard_rate: Option<String>,
}

#[derive(Deserialize)]
struct Months {
    month: Vec<Month>,
}

#[derive(Deserialize)]
struct Month {
    value: i64,
    number: u32,
}

pub fn is_zip(zip: &str) -> bool {
    zip.len() == 5 && zip.bytes().all(|b| b.is_ascii_digit())
}

/// Year and month of a `YYYY-MM-DD` date.
fn year_month(date: &str) -> Option<(i32, u32)> {
    if !is_iso_date(date) {
        return None;
    }
    let (year, month) = (date[0..4].parse().ok()?, date[5..7].parse().ok()?);
    (1..=12).contains(&month).then_some((year, month))
}

/// The federal fiscal year a date falls in: October 2026 is already fiscal year 2027.
pub fn fiscal_year(date: &str) -> Option<i32> {
    let (year, month) = year_month(date)?;
    Some(if month >= 10 { year + 1 } else { year })
}

/// Reads GSA's answer for one ZIP code and picks the rates for a trip.
/// The error is worded for the owner.
pub fn lookup_from_response(
    body: &str,
    start_date: &str,
    end_date: &str,
) -> Result<PerDiemLookup, String> {
    let start = year_month(start_date).ok_or("Enter the trip's start date first.")?;
    // No usable end date yet: treat the trip as staying in its first month.
    let end = year_month(end_date)
        .filter(|end| *end >= start)
        .unwrap_or(start);
    let unreadable = || "GSA's answer could not be read. Type the caps in by hand.".to_string();

    let response: Response = serde_json::from_str(body).map_err(|_| unreadable())?;
    let area = response
        .rates
        .unwrap_or_default()
        .into_iter()
        .find(|area| !area.rate.is_empty())
        .ok_or("No rate was found for that ZIP code. Check it, or type the caps in by hand.")?;
    let state = area.state.unwrap_or_default();
    let rate = area.rate.into_iter().next().ok_or_else(unreadable)?;
    let lodging = |month: u32| {
        rate.months
            .month
            .iter()
            .find(|entry| entry.number == month)
            .map(|entry| entry.value)
            .ok_or_else(unreadable)
    };

    let first = lodging(start.1)?;
    // The answer holds one fiscal year, so a trip that runs into the next one
    // cannot be compared month by month.
    let mut lodging_varies =
        fiscal_year(start_date) != fiscal_year(end_date).or(fiscal_year(start_date));
    let (mut year, mut month) = start;
    for _ in 0..12 {
        lodging_varies |= lodging(month)? != first;
        if (year, month) == end {
            break;
        }
        (year, month) = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
    }

    Ok(PerDiemLookup {
        city: rate.city.unwrap_or_default(),
        county: rate.county.unwrap_or_default(),
        state,
        fiscal_year: fiscal_year(start_date).ok_or_else(unreadable)?,
        lodging_cap_cents: first.saturating_mul(100),
        mie_cap_cents: rate.meals.saturating_mul(100),
        lodging_varies,
        standard_rate: rate.standard_rate.as_deref() == Some("true"),
    })
}

/// Asks GSA for one ZIP code's rates in one fiscal year. Returns the raw answer.
/// The key goes in a header and never into an error message.
pub async fn fetch(api_key: &str, zip: &str, fiscal_year: i32) -> Result<String, String> {
    let unreachable = "GSA's per diem service could not be reached. Check your internet connection, or type the caps in by hand.";
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| unreachable.to_string())?
        .get(format!("{API_URL}/zip/{zip}/year/{fiscal_year}"))
        .header("x-api-key", api_key)
        .send()
        .await
        .map_err(|_| unreachable.to_string())?;
    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 401 {
        return Err(
            "GSA did not accept the API key. Check GSA_API_KEY in your .env file.".to_string(),
        );
    }
    if status.as_u16() == 429 {
        return Err("GSA's hourly limit for this key was reached. Try again later, or type the caps in by hand.".to_string());
    }
    if !status.is_success() {
        return Err(format!(
            "GSA's per diem service answered with error {}. Type the caps in by hand.",
            status.as_u16()
        ));
    }
    response.text().await.map_err(|_| unreachable.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GSA's answer for a ZIP code, in the shape its documentation shows.
    fn answer(lodging_by_month: [i64; 12], meals: i64, standard: &str) -> String {
        let months: Vec<String> = lodging_by_month
            .iter()
            .enumerate()
            .map(|(i, value)| {
                format!(
                    r#"{{"value":{value},"number":{},"short":"x","long":"x"}}"#,
                    i + 1
                )
            })
            .collect();
        format!(
            r#"{{"request":null,"errors":null,"rates":[{{"oconusInfo":null,"rate":[{{"months":{{"month":[{}]}},
            "meals":{meals},"zip":"20171","county":"Fairfax","city":"District of Columbia","standardRate":"{standard}"}}],
            "state":"VA","year":2027,"isOconus":"false"}}],"version":null}}"#,
            months.join(",")
        )
    }

    const SEASONAL: [i64; 12] = [188, 188, 258, 258, 258, 258, 172, 172, 258, 258, 188, 188];

    #[test]
    fn the_fiscal_year_starts_on_october_first() {
        assert_eq!(fiscal_year("2026-09-30"), Some(2026));
        assert_eq!(fiscal_year("2026-10-01"), Some(2027));
        assert_eq!(fiscal_year("2027-01-15"), Some(2027));
        assert_eq!(fiscal_year("Jan 15"), None);
        assert_eq!(fiscal_year("2027-13-01"), None);
    }

    #[test]
    fn a_lookup_gives_the_start_months_lodging_rate_and_the_meals_rate_in_cents() {
        let found =
            lookup_from_response(&answer(SEASONAL, 79, "false"), "2027-01-12", "2027-01-16")
                .unwrap();

        assert_eq!(
            found,
            PerDiemLookup {
                city: "District of Columbia".to_string(),
                county: "Fairfax".to_string(),
                state: "VA".to_string(),
                fiscal_year: 2027,
                lodging_cap_cents: 18_800,
                mie_cap_cents: 7_900,
                lodging_varies: false,
                standard_rate: false,
            }
        );
    }

    #[test]
    fn a_trip_across_months_with_different_rates_says_the_lodging_rate_varies() {
        let rates = answer(SEASONAL, 79, "false");
        let varies = |start, end| {
            let found = lookup_from_response(&rates, start, end).unwrap();
            (found.lodging_cap_cents, found.lodging_varies)
        };

        // February into March: $188 then $258. The form gets the first month's rate.
        assert_eq!(varies("2027-02-26", "2027-03-03"), (18_800, true));
        // January into February: both $188.
        assert_eq!(varies("2027-01-28", "2027-02-03"), (18_800, false));
        // September into October is the next fiscal year, whose rates this answer does not hold.
        assert_eq!(varies("2027-09-28", "2027-10-03"), (25_800, true));
    }

    #[test]
    fn the_standard_rate_is_marked() {
        let found =
            lookup_from_response(&answer([110; 12], 68, "true"), "2027-01-12", "2027-01-16")
                .unwrap();

        assert!(found.standard_rate);
        assert_eq!(
            (found.lodging_cap_cents, found.mie_cap_cents),
            (11_000, 6_800)
        );
    }

    #[test]
    fn an_answer_with_no_rate_or_a_broken_one_is_an_error_in_plain_words() {
        let dates = ("2027-01-12", "2027-01-16");
        let fails = |body: &str| lookup_from_response(body, dates.0, dates.1).unwrap_err();

        assert!(fails(r#"{"rates":[]}"#).contains("No rate was found"));
        assert!(fails(r#"{"rates":null,"errors":"x"}"#).contains("No rate was found"));
        assert!(fails("<html>").contains("could not be read"));
        // A month is missing from the answer.
        let eleven = answer(SEASONAL, 79, "false").replacen(
            r#"{"value":188,"number":1,"short":"x","long":"x"},"#,
            "",
            1,
        );
        assert!(fails(&eleven).contains("could not be read"));
        assert!(
            lookup_from_response(&answer(SEASONAL, 79, "false"), "", "2027-01-16")
                .unwrap_err()
                .contains("start date")
        );
    }

    #[test]
    fn only_five_digits_count_as_a_zip_code() {
        assert!(is_zip("20171"));
        for bad in ["2017", "201711", "2017a", "", "20171/../x", " 20171"] {
            assert!(!is_zip(bad), "{bad}");
        }
    }
}
