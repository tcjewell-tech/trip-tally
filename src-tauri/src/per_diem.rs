//! Per diem rates from the GSA Per Diem API (https://open.gsa.gov/api/perdiem/),
//! which covers the lower 48 states and DC. Alaska, Hawaii, US territories and
//! foreign rates are DoD's and the State Department's and are not looked up.
//! Everything but `fetch` is pure: text in, plain result out.

use crate::trip::{trip_months, year_month};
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
    /// The lodging rate is not the same for every month the trip touches, or a
    /// month's rate could not be had. The form then keeps a cap for each month.
    pub lodging_varies: bool,
    /// GSA has no special rate for this place; this is the standard rate.
    pub standard_rate: bool,
    /// Every month the trip touches with its lodging rate, first to last.
    pub lodging_by_month: Vec<MonthRate>,
    /// A later fiscal year of the trip has a different M&IE rate. A trip keeps
    /// one M&IE cap, so the form only says so.
    pub mie_varies: bool,
}

/// One month of a trip and GSA's lodging rate for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonthRate {
    /// `YYYY-MM`.
    pub month: String,
    /// `None` when GSA's answer for that month's fiscal year was not to be had:
    /// not published yet, or that request failed.
    pub cap_cents: Option<i64>,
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

/// The federal fiscal year a date falls in: October 2026 is already fiscal year 2027.
pub fn fiscal_year(date: &str) -> Option<i32> {
    let (year, month) = year_month(date)?;
    Some(if month >= 10 { year + 1 } else { year })
}

/// The longest trip a lookup covers: three requests to GSA at most.
const MAX_MONTHS: usize = 24;

fn unreadable() -> String {
    "GSA's answer could not be read. Type the caps in by hand.".to_string()
}

/// The months a lookup covers, as `YYYY-MM`. With no usable end date yet, the
/// trip's first month alone.
fn lookup_months(start_date: &str, end_date: &str) -> Result<Vec<String>, String> {
    let months: Vec<String> = trip_months(start_date, end_date)
        .or_else(|| trip_months(start_date, start_date))
        .ok_or("Enter the trip's start date first.")?
        .take(MAX_MONTHS + 1)
        .collect();
    if months.len() > MAX_MONTHS {
        return Err(format!(
            "Look Up Rates covers a trip of up to {MAX_MONTHS} months. Type the caps in by hand."
        ));
    }
    Ok(months)
}

/// The fiscal year a `YYYY-MM` month falls in.
fn fiscal_year_of(month: &str) -> Option<i32> {
    fiscal_year(&format!("{month}-01"))
}

/// The fiscal years a trip touches, first to last: GSA is asked once for each.
pub fn fiscal_years(start_date: &str, end_date: &str) -> Result<Vec<i32>, String> {
    let mut years: Vec<i32> = lookup_months(start_date, end_date)?
        .iter()
        .filter_map(|month| fiscal_year_of(month))
        .collect();
    years.dedup();
    Ok(years)
}

/// The rate and the state in one of GSA's answers. A ZIP code can map to more
/// than one rate area; the first is used.
fn read_answer(body: &str) -> Result<(Rate, String), String> {
    let response: Response = serde_json::from_str(body).map_err(|_| unreadable())?;
    let area = response
        .rates
        .unwrap_or_default()
        .into_iter()
        .find(|area| !area.rate.is_empty())
        .ok_or("No rate was found for that ZIP code. Check it, or type the caps in by hand.")?;
    let state = area.state.unwrap_or_default();
    let rate = area.rate.into_iter().next().ok_or_else(unreadable)?;
    Ok((rate, state))
}

/// Reads GSA's answers for one ZIP code, one `(fiscal year, body)` for each
/// fiscal year the trip touches, and picks the rates for the trip. The answer
/// for the year the trip starts in must be readable; a later one that is
/// missing or unreadable leaves its months without a rate. The error is worded
/// for the owner.
pub fn lookup_from_responses(
    answers: &[(i32, String)],
    start_date: &str,
    end_date: &str,
) -> Result<PerDiemLookup, String> {
    let months = lookup_months(start_date, end_date)?;
    let first_year = fiscal_year(start_date).ok_or_else(unreadable)?;
    let (first, state) = answers
        .iter()
        .find(|(year, _)| *year == first_year)
        .map(|(_, body)| read_answer(body))
        .ok_or_else(unreadable)??;
    let mut rates = vec![(first_year, first)];
    for (year, body) in answers {
        if *year != first_year
            && let Ok((rate, _)) = read_answer(body)
        {
            rates.push((*year, rate));
        }
    }
    let lodging = |year: i32, number: u32| {
        let (_, rate) = rates.iter().find(|(held, _)| *held == year)?;
        let entry = rate.months.month.iter().find(|e| e.number == number)?;
        Some(entry.value.saturating_mul(100))
    };

    let mut lodging_by_month = Vec::new();
    for month in months {
        let year = fiscal_year_of(&month);
        let number = month[5..7].parse::<u32>().ok();
        let cap_cents = year
            .zip(number)
            .and_then(|(year, number)| lodging(year, number));
        // The first year's answer was read, so a month it does not hold means it is broken.
        if cap_cents.is_none() && year == Some(first_year) {
            return Err(unreadable());
        }
        lodging_by_month.push(MonthRate { month, cap_cents });
    }
    // The trip's first month is always in its first fiscal year, checked above.
    let first_cap = lodging_by_month
        .first()
        .and_then(|month| month.cap_cents)
        .ok_or_else(unreadable)?;
    let first = &rates[0].1;

    Ok(PerDiemLookup {
        city: first.city.clone().unwrap_or_default(),
        county: first.county.clone().unwrap_or_default(),
        state,
        fiscal_year: first_year,
        lodging_cap_cents: first_cap,
        mie_cap_cents: first.meals.saturating_mul(100),
        lodging_varies: lodging_by_month
            .iter()
            .any(|month| month.cap_cents != Some(first_cap)),
        standard_rate: first.standard_rate.as_deref() == Some("true"),
        mie_varies: rates.iter().any(|(_, rate)| rate.meals != first.meals),
        lodging_by_month,
    })
}

/// Asks GSA for one ZIP code's rates in one fiscal year. Returns the raw answer.
/// The key goes in a header and never into an error message.
pub async fn fetch(api_key: &str, zip: &str, fiscal_year: i32) -> Result<String, String> {
    let unreachable = "GSA's per diem service could not be reached. Check your internet connection, or type the caps in by hand.";
    let response = crate::extract::http_client()
        .map_err(|_| unreachable.to_string())?
        .get(format!("{API_URL}/zip/{zip}/year/{fiscal_year}"))
        .timeout(Duration::from_secs(30))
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

    /// A lookup from the one answer a trip inside fiscal year 2027 needs.
    fn lookup_from_response(body: &str, start: &str, end: &str) -> Result<PerDiemLookup, String> {
        lookup_from_responses(&[(2027, body.to_string())], start, end)
    }

    fn month(month: &str, cap_cents: Option<i64>) -> MonthRate {
        MonthRate {
            month: month.to_string(),
            cap_cents,
        }
    }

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
                lodging_by_month: vec![month("2027-01", Some(18_800))],
                mie_varies: false,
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
    fn a_lookup_lists_every_month_of_the_trip_with_its_own_lodging_rate() {
        let rates = answer(SEASONAL, 79, "false");
        let by_month = |start, end| {
            lookup_from_response(&rates, start, end)
                .unwrap()
                .lodging_by_month
        };

        // June at $258, July and August at $172, September at $258 again.
        assert_eq!(
            by_month("2027-06-28", "2027-09-02"),
            [
                month("2027-06", Some(25_800)),
                month("2027-07", Some(17_200)),
                month("2027-08", Some(17_200)),
                month("2027-09", Some(25_800)),
            ]
        );
        // The trip starts in the fiscal year's first quarter: December 2026 into January 2027.
        assert_eq!(
            by_month("2026-12-28", "2027-01-03"),
            [
                month("2026-12", Some(18_800)),
                month("2027-01", Some(18_800))
            ]
        );
        // No usable end date yet: the first month alone.
        assert_eq!(by_month("2027-03-02", ""), [month("2027-03", Some(25_800))]);
        assert_eq!(
            by_month("2027-03-02", "2027-02-01"),
            [month("2027-03", Some(25_800))]
        );
    }

    #[test]
    fn a_trip_into_the_next_fiscal_year_takes_those_months_from_that_years_answer() {
        let fy27 = answer(SEASONAL, 79, "false");
        let fy28 = answer([199; 12], 86, "false");
        let dates = ("2027-09-28", "2027-10-03");

        assert_eq!(fiscal_years(dates.0, dates.1).unwrap(), [2027, 2028]);
        assert_eq!(fiscal_years("2027-01-12", "2027-01-16").unwrap(), [2027]);
        assert_eq!(
            fiscal_years("2027-08-30", "2028-10-02").unwrap(),
            [2027, 2028, 2029]
        );
        assert!(
            fiscal_years("", "2027-01-16")
                .unwrap_err()
                .contains("start date")
        );

        let both =
            lookup_from_responses(&[(2027, fy27.clone()), (2028, fy28)], dates.0, dates.1).unwrap();
        assert_eq!(
            both.lodging_by_month,
            [
                month("2027-09", Some(25_800)),
                month("2027-10", Some(19_900))
            ]
        );
        assert_eq!(
            (both.lodging_cap_cents, both.mie_cap_cents),
            (25_800, 7_900)
        );
        assert_eq!(both.fiscal_year, 2027);
        assert!(both.lodging_varies);
        // $79 until September 30, $86 from October 1: the form is told, the trip keeps one M&IE cap.
        assert!(both.mie_varies);

        // Fiscal year 2028 is not published yet, or that request failed: October has no rate.
        for answers in [
            vec![(2027, fy27.clone())],
            vec![(2027, fy27.clone()), (2028, r#"{"rates":[]}"#.to_string())],
            vec![(2027, fy27.clone()), (2028, "<html>".to_string())],
        ] {
            let found = lookup_from_responses(&answers, dates.0, dates.1).unwrap();
            assert_eq!(
                found.lodging_by_month,
                [month("2027-09", Some(25_800)), month("2027-10", None)]
            );
            assert!(found.lodging_varies);
            assert!(!found.mie_varies);
        }

        // The same rates on both sides of October 1 do not vary.
        let same = lookup_from_responses(
            &[
                (2027, answer([150; 12], 79, "false")),
                (2028, answer([150; 12], 79, "false")),
            ],
            dates.0,
            dates.1,
        )
        .unwrap();
        assert!(!same.lodging_varies && !same.mie_varies);

        // Without the answer for the year the trip starts in, there is nothing to fill in.
        assert!(lookup_from_responses(&[(2028, fy27)], dates.0, dates.1).is_err());
        // A trip too long to be a trip is refused before anything is asked of GSA.
        assert!(
            fiscal_years("2027-01-01", "2030-01-01")
                .unwrap_err()
                .contains("24 months")
        );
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
