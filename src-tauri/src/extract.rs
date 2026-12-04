//! Sends one receipt file to the Claude Messages API and turns the answer into
//! line items. The API key and every Anthropic call stay in this file.

use crate::trip::{
    Confidence, DetectedPaymentMethod, LineCategory, LineItem, PaymentMethod, ReceiptItem,
    ReceiptStatus, ReceiptType, dollars, is_iso_date, line_total, read_capped,
};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

/// The Claude model that reads receipts. The owner's choice: DECISIONS.md, ADR-010.
pub const MODEL: &str = "claude-opus-5-5";
const API_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Lets Anthropic pass a request this model declines to a fallback model in the same call.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// base64 adds a third to the size, and one request may carry 32 MB.
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

const SYSTEM_PROMPT: &str = "\
You read one travel receipt for a U.S. government travel voucher and return what is printed on it as JSON. \
A person checks your answer against the receipt afterwards, so report what you see and flag what you could not read. \
Never add a charge, a date, or an amount that is not printed on the receipt.

Amounts are whole cents: $129.00 is 12900. A credit or refund is negative.

List one line item for each charge printed on the receipt. Leave out payments, deposits, and running balances.

Hotel folios: give each night's room charge its own Lodging line dated that night. Give each occupancy, sales, \
or tourism tax or fee on the room its own LodgingTax line dated the night it belongs to. Parking is Parking, \
valet is Valet, alcohol (bar, minibar, wine) is Alcohol, room service or in-room dining is RoomService. \
Anything else on the folio is Other.

Rental cars: the time and mileage charge is RentalCar. Taxes, surcharges, concession fees, and facility fees are \
RentalCarTax. A fuel or refueling charge is Fuel. A loss or collision damage waiver, or any other insurance, is LDW_CDW.

Other receipts usually need one line in the matching category. A tip is its own line in the same category, \
described as Tip.

For each line, base_cents is the amount before tax and tax_cents is tax printed for that same line, or 0. \
A tax or fee that has its own line on the receipt goes in base_cents of its own line item with tax_cents 0. \
total_cents is always base_cents plus tax_cents.

date is the date printed for that line. If the lines have no dates of their own, use the receipt's date. \
Use null only when the receipt shows no date at all.

detected_payment_method is GTCC only when the receipt says in words that a government travel card was used. \
A card brand or last four digits alone is Unknown. Cash or a card the receipt identifies as personal is Personal. \
card_last4 is the last four card digits if printed, else null. For each line's payment_method, use what the \
receipt shows; if it does not show it, use the trip's default payment method given in the user message.

overall_confidence is High when every amount is clearly legible and the lines add up to the receipt's total, \
Medium when you had to judge some of it, and Low when the image is blurry, cut off, or does not add up. \
Use notes for a short remark only when a line needs the traveler's attention, such as an unclear digit; otherwise null.

If the file is not a receipt or cannot be read, return an empty merchant, no line items, and Low confidence.";

#[derive(Debug, PartialEq, Eq)]
pub enum ExtractError {
    MissingApiKey,
    UnsupportedFile,
    TooLarge,
    Unreadable(String),
    Network(String),
    Api { status: u16, message: String },
    Refused,
    Truncated,
    BadResponse(String),
}

/// Words for the owner: what went wrong and what to do next.
impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingApiKey => write!(
                f,
                "No Anthropic API key was found. Copy .env.example to .env in the project folder, put your key after ANTHROPIC_API_KEY=, and try again."
            ),
            Self::UnsupportedFile => write!(
                f,
                "This file type cannot be sent to Claude. Convert a .heic photo to JPG or PNG first, or enter its line items by hand."
            ),
            Self::TooLarge => write!(
                f,
                "This file is over 20 MB, too large to send to Claude. Shrink or split it, or enter its line items by hand."
            ),
            Self::Unreadable(detail) => write!(f, "The receipt file could not be read ({detail})."),
            Self::Network(detail) => write!(
                f,
                "Could not reach Anthropic ({detail}). Check the internet connection and try again."
            ),
            Self::Api {
                status: 401 | 403, ..
            } => write!(
                f,
                "Anthropic rejected the API key. Check ANTHROPIC_API_KEY in the .env file."
            ),
            Self::Api { status: 429, .. } => write!(
                f,
                "Anthropic's rate limit or your spending limit was reached. Wait a minute and try again."
            ),
            Self::Api { status: 413, .. } => write!(
                f,
                "Anthropic said this file is too large. Shrink or split it, or enter its line items by hand."
            ),
            Self::Api { status, .. } if *status >= 500 => write!(
                f,
                "Anthropic is having trouble right now (error {status}). Try again in a minute."
            ),
            Self::Api { status, message } => {
                write!(f, "Anthropic returned an error ({status}): {message}")
            }
            Self::Refused => write!(
                f,
                "Claude declined to read this receipt. Enter its line items by hand."
            ),
            Self::Truncated => write!(
                f,
                "This receipt has more detail than fits in one answer. Split the file, or enter its line items by hand."
            ),
            Self::BadResponse(detail) => write!(
                f,
                "Claude's answer could not be understood ({detail}). Try again, or enter the line items by hand."
            ),
        }
    }
}

/// The key from the `ANTHROPIC_API_KEY` environment variable, else from the
/// nearest `.env` file at or above the working folder. It is never logged.
pub fn api_key() -> Result<String, ExtractError> {
    let dotenv = std::env::current_dir().ok().and_then(|cwd| {
        cwd.ancestors()
            .find_map(|dir| std::fs::read_to_string(dir.join(".env")).ok())
    });
    resolve_api_key(std::env::var("ANTHROPIC_API_KEY").ok(), dotenv.as_deref())
}

/// Another key kept the same way (for example `GSA_API_KEY`): the environment
/// variable, else the nearest `.env` file. `None` if it is missing or a placeholder.
pub fn key_named(name: &str) -> Option<String> {
    let dotenv = std::env::current_dir().ok().and_then(|cwd| {
        cwd.ancestors()
            .find_map(|dir| std::fs::read_to_string(dir.join(".env")).ok())
    });
    let usable = |key: String| {
        let key = key.trim().to_string();
        (!key.is_empty() && key != "your_key_here").then_some(key)
    };
    std::env::var(name).ok().and_then(usable).or_else(|| {
        dotenv
            .as_deref()
            .and_then(|text| key_from_dotenv(text, name))
            .and_then(usable)
    })
}

fn resolve_api_key(from_env: Option<String>, dotenv: Option<&str>) -> Result<String, ExtractError> {
    // The placeholder from .env.example counts as no key.
    let usable = |key: String| {
        let key = key.trim().to_string();
        (!key.is_empty() && key != "your_key_here").then_some(key)
    };
    from_env
        .and_then(usable)
        .or_else(|| {
            dotenv
                .and_then(|text| key_from_dotenv(text, "ANTHROPIC_API_KEY"))
                .and_then(usable)
        })
        .ok_or(ExtractError::MissingApiKey)
}

/// The value of the variable `name` in the text of a `.env` file.
// shortcut: no comment after the value and no escapes; use the dotenvy crate if .env grows past one key.
fn key_from_dotenv(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let value = line
            .strip_prefix(name)?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        Some(value.trim_matches(['"', '\'']).to_string())
    })
}

/// The type Claude accepts for this file, or `None` (for example `.heic`).
fn media_type(file: &Path) -> Option<&'static str> {
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "pdf" => Some("application/pdf"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// The shape Claude's answer must have. The lists match the enums in `trip.rs`;
/// a test checks every value still parses.
fn schema() -> Value {
    let nullable = |inner: Value| json!({ "anyOf": [inner, { "type": "null" }] });
    let one_of = |values: &[&str]| json!({ "type": "string", "enum": values });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": [
            "merchant", "receipt_date", "receipt_type", "detected_payment_method",
            "card_last4", "overall_confidence", "line_items"
        ],
        "properties": {
            "merchant": { "type": "string" },
            "receipt_date": nullable(json!({ "type": "string", "format": "date" })),
            "receipt_type": one_of(&[
                "Lodging", "RentalCar", "Airfare", "Parking", "Tolls", "Fuel", "Meal",
                "Transit", "Baggage", "Other"
            ]),
            "detected_payment_method": one_of(&["GTCC", "Personal", "Unknown"]),
            "card_last4": nullable(json!({ "type": "string" })),
            "overall_confidence": one_of(&["High", "Medium", "Low"]),
            "line_items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "date", "category", "description", "base_cents", "tax_cents",
                        "total_cents", "payment_method", "notes"
                    ],
                    "properties": {
                        "date": nullable(json!({ "type": "string", "format": "date" })),
                        "category": one_of(&[
                            "Lodging", "LodgingTax", "RentalCar", "RentalCarTax", "Airfare",
                            "Parking", "Tolls", "Fuel", "Baggage", "Transit", "Meal", "Alcohol",
                            "RoomService", "Valet", "LDW_CDW", "Other"
                        ]),
                        "description": { "type": "string" },
                        "base_cents": { "type": "integer" },
                        "tax_cents": { "type": "integer" },
                        "total_cents": { "type": "integer" },
                        "payment_method": one_of(&["GTCC", "Personal"]),
                        "notes": nullable(json!({ "type": "string" }))
                    }
                }
            }
        }
    })
}

/// The JSON body of the Messages API request for one receipt file.
fn request_body(media_type: &str, file_base64: &str, trip_default: PaymentMethod) -> Value {
    // PDFs go as a document block, pictures as an image block.
    let block_type = if media_type == "application/pdf" {
        "document"
    } else {
        "image"
    };
    let default_name = match trip_default {
        PaymentMethod::Gtcc => "GTCC",
        PaymentMethod::Personal => "Personal",
    };
    json!({
        "model": MODEL,
        "max_tokens": 16000,
        "output_config": {
            "effort": "medium",
            "format": { "type": "json_schema", "schema": schema() }
        },
        "fallbacks": "default",
        "system": SYSTEM_PROMPT,
        "messages": [{
            "role": "user",
            "content": [
                {
                    "type": block_type,
                    "source": { "type": "base64", "media_type": media_type, "data": file_base64 }
                },
                {
                    "type": "text",
                    "text": format!(
                        "Read this receipt. The trip's default payment method is {default_name}."
                    )
                }
            ]
        }]
    })
}

/// What Claude returns for one receipt, before it is stored.
#[derive(Debug, Deserialize)]
pub struct Extraction {
    merchant: String,
    receipt_date: Option<String>,
    receipt_type: ReceiptType,
    detected_payment_method: DetectedPaymentMethod,
    card_last4: Option<String>,
    overall_confidence: Confidence,
    line_items: Vec<ExtractedLine>,
}

#[derive(Debug, Deserialize)]
struct ExtractedLine {
    date: Option<String>,
    category: LineCategory,
    description: String,
    base_cents: i64,
    tax_cents: i64,
    total_cents: i64,
    payment_method: PaymentMethod,
    notes: Option<String>,
}

impl Extraction {
    /// Writes the parse onto the receipt, replacing its line items, and marks it Needs Review.
    /// The parse itself is left whole: if the save then fails, it can be written again.
    pub fn apply_to(&self, receipt: &mut ReceiptItem, trip_default: PaymentMethod, now_ms: u64) {
        let non_empty = |text: &String| Some(text.trim().to_string()).filter(|t| !t.is_empty());
        let iso = |date: &String| Some(date.clone()).filter(|d| is_iso_date(d));
        let receipt_date = self.receipt_date.as_ref().and_then(iso);

        receipt.line_items = self
            .line_items
            .iter()
            .enumerate()
            .map(|(i, line)| {
                // Base plus tax is the stored total. If Claude's own total differs, say so.
                let total = line_total(line.base_cents, line.tax_cents).unwrap_or(line.total_cents);
                let mismatch = (total != line.total_cents).then(|| {
                    format!(
                        "Claude read a line total of {} but base plus tax is {}. Check this line.",
                        dollars(line.total_cents),
                        dollars(total)
                    )
                });
                let notes = match (line.notes.as_ref().and_then(non_empty), mismatch) {
                    (Some(note), Some(mismatch)) => Some(format!("{note} {mismatch}")),
                    (note, mismatch) => note.or(mismatch),
                };
                LineItem {
                    id: format!("li-{now_ms:x}-{i}"),
                    date: line
                        .date
                        .as_ref()
                        .and_then(iso)
                        .or_else(|| receipt_date.clone())
                        .unwrap_or_default(),
                    category: line.category,
                    description: line.description.trim().to_string(),
                    base_cents: line.base_cents,
                    tax_cents: line.tax_cents,
                    total_cents: total,
                    payment_method: line.payment_method,
                    notes,
                    override_note: None,
                }
            })
            .collect();
        receipt.merchant = non_empty(&self.merchant);
        receipt.receipt_date = receipt_date;
        receipt.receipt_type = Some(self.receipt_type);
        receipt.detected_payment_method = Some(self.detected_payment_method);
        receipt.card_last4 = self.card_last4.as_ref().and_then(non_empty);
        receipt.overall_confidence = Some(self.overall_confidence);
        receipt.default_payment_method = Some(match self.detected_payment_method {
            DetectedPaymentMethod::Gtcc => PaymentMethod::Gtcc,
            DetectedPaymentMethod::Personal => PaymentMethod::Personal,
            DetectedPaymentMethod::Unknown => trip_default,
        });
        receipt.extraction_error = None;
        receipt.status = ReceiptStatus::NeedsReview;
    }
}

/// Records why parsing failed and hands the receipt to the owner for manual
/// entry. Line items already on the receipt are left alone.
pub fn record_error(receipt: &mut ReceiptItem, error: &ExtractError) {
    receipt.extraction_error = Some(error.to_string());
    receipt.status = ReceiptStatus::NeedsReview;
}

/// Reads the receipt out of a successful Messages API response body.
fn parse_response(body: &str) -> Result<Extraction, ExtractError> {
    #[derive(Deserialize)]
    struct Message {
        stop_reason: Option<String>,
        #[serde(default)]
        content: Vec<Block>,
    }
    #[derive(Deserialize)]
    struct Block {
        #[serde(rename = "type")]
        kind: String,
        text: Option<String>,
    }

    let bad = |e: serde_json::Error| ExtractError::BadResponse(e.to_string());
    let message: Message = serde_json::from_str(body).map_err(bad)?;
    // Checked before the content: a refused or cut-off answer need not match the schema.
    match message.stop_reason.as_deref() {
        Some("refusal") => return Err(ExtractError::Refused),
        Some("max_tokens") => return Err(ExtractError::Truncated),
        _ => {}
    }
    // Thinking blocks come first; the answer is the text block.
    let answer = message
        .content
        .into_iter()
        .find_map(|block| block.text.filter(|_| block.kind == "text"))
        .ok_or_else(|| ExtractError::BadResponse("no text in the answer".to_string()))?;
    serde_json::from_str(&answer).map_err(bad)
}

fn api_error(status: u16, body: &str) -> ExtractError {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| "no details given".to_string());
    ExtractError::Api { status, message }
}

/// The one HTTP client for the whole app, built on first use: receipts and rate
/// lookups share its connections instead of each setting up a new one. A
/// request sets its own timeout.
pub fn http_client() -> Result<&'static reqwest::Client, reqwest::Error> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::Client::builder().build()?;
    Ok(CLIENT.get_or_init(|| client))
}

async fn send(api_key: &str, body: &Value) -> Result<String, ExtractError> {
    let network = |e: reqwest::Error| ExtractError::Network(e.without_url().to_string());
    // shortcut: no automatic retry; the owner retries with "Retry Parse". Add backoff if rate limits bite.
    let response = http_client()
        .map_err(network)?
        .post(API_URL)
        .timeout(Duration::from_secs(300))
        .header("x-api-key", api_key)
        .header("anthropic-version", API_VERSION)
        .header("anthropic-beta", FALLBACK_BETA)
        .json(body)
        .send()
        .await
        .map_err(network)?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(network)?;
    if (200..300).contains(&status) {
        Ok(text)
    } else {
        Err(api_error(status, &text))
    }
}

/// Sends one receipt file to Claude and returns what it read.
pub async fn extract(
    api_key: &str,
    file: &Path,
    trip_default: PaymentMethod,
) -> Result<Extraction, ExtractError> {
    let media_type = media_type(file).ok_or(ExtractError::UnsupportedFile)?;
    let bytes = read_capped(file, MAX_FILE_BYTES)
        .map_err(|e| ExtractError::Unreadable(e.to_string()))?
        .ok_or(ExtractError::TooLarge)?;
    let file_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let body = request_body(media_type, &file_base64, trip_default);
    parse_response(&send(api_key, &body).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Messages API response whose text block carries `answer`, after a thinking block.
    fn response(answer: &Value) -> String {
        json!({
            "id": "msg_test",
            "type": "message",
            "role": "assistant",
            "model": MODEL,
            "stop_reason": "end_turn",
            "content": [
                { "type": "thinking", "thinking": "", "signature": "sig" },
                { "type": "text", "text": answer.to_string() }
            ],
            "usage": { "input_tokens": 1, "output_tokens": 1 }
        })
        .to_string()
    }

    fn line(date: &str, category: &str, description: &str, base: i64, tax: i64) -> Value {
        json!({
            "date": date, "category": category, "description": description,
            "base_cents": base, "tax_cents": tax, "total_cents": base + tax,
            "payment_method": "GTCC", "notes": null
        })
    }

    fn answer(receipt_type: &str, lines: Vec<Value>) -> Value {
        json!({
            "merchant": " Test Inn ", "receipt_date": "2026-01-14", "receipt_type": receipt_type,
            "detected_payment_method": "Unknown", "card_last4": "1234",
            "overall_confidence": "High", "line_items": lines
        })
    }

    fn parsed(answer: &Value) -> ReceiptItem {
        let mut receipt = ReceiptItem {
            extraction_error: Some("old error".to_string()),
            status: ReceiptStatus::Parsing,
            ..ReceiptItem::default()
        };
        parse_response(&response(answer)).unwrap().apply_to(
            &mut receipt,
            PaymentMethod::Personal,
            255,
        );
        receipt
    }

    #[test]
    fn the_http_client_is_built_once_and_shared() {
        assert!(std::ptr::eq(http_client().unwrap(), http_client().unwrap()));
    }

    #[test]
    fn a_parse_can_be_written_a_second_time_if_the_first_save_fails() {
        let extraction = parse_response(&response(&answer(
            "Lodging",
            vec![line("2026-01-12", "Lodging", "Room", 12_900, 0)],
        )))
        .unwrap();
        let (mut first, mut second) = (ReceiptItem::default(), ReceiptItem::default());

        extraction.apply_to(&mut first, PaymentMethod::Personal, 255);
        extraction.apply_to(&mut second, PaymentMethod::Personal, 255);

        assert_eq!(first, second);
        assert_eq!(first.line_items.len(), 1);
    }

    #[test]
    fn a_hotel_folio_splits_into_room_tax_and_valet_lines() {
        let receipt = parsed(&answer(
            "Lodging",
            vec![
                line("2026-01-12", "Lodging", "Room", 12_900, 0),
                line("2026-01-12", "LodgingTax", "Occupancy tax", 1_677, 0),
                line("2026-01-13", "Lodging", "Room", 12_900, 0),
                line("2026-01-13", "LodgingTax", "Occupancy tax", 1_677, 0),
                line("2026-01-13", "Valet", "Valet parking", 3_500, 0),
            ],
        ));

        let categories: Vec<_> = receipt.line_items.iter().map(|l| l.category).collect();
        assert_eq!(
            categories,
            [
                LineCategory::Lodging,
                LineCategory::LodgingTax,
                LineCategory::Lodging,
                LineCategory::LodgingTax,
                LineCategory::Valet
            ]
        );
        assert_eq!(receipt.line_items[1].total_cents, 1_677);
        assert_eq!(receipt.line_items[4].id, "li-ff-4");
        assert_eq!(receipt.merchant.as_deref(), Some("Test Inn"));
        assert_eq!(receipt.receipt_type, Some(ReceiptType::Lodging));
        assert_eq!(receipt.card_last4.as_deref(), Some("1234"));
        assert_eq!(receipt.status, ReceiptStatus::NeedsReview);
        assert_eq!(receipt.extraction_error, None);
        // The receipt did not say how it was paid, so the trip's default applies.
        assert_eq!(
            receipt.default_payment_method,
            Some(PaymentMethod::Personal)
        );
    }

    #[test]
    fn a_rental_car_receipt_splits_into_rate_tax_and_waiver_lines() {
        let receipt = parsed(&answer(
            "RentalCar",
            vec![
                line("2026-01-16", "RentalCar", "Time and mileage", 18_000, 0),
                line("2026-01-16", "RentalCarTax", "Concession fee", 2_015, 0),
                line("2026-01-16", "LDW_CDW", "Loss damage waiver", 4_500, 0),
                line("2026-01-16", "Fuel", "Refueling", 3_210, 0),
            ],
        ));

        let categories: Vec<_> = receipt.line_items.iter().map(|l| l.category).collect();
        assert_eq!(
            categories,
            [
                LineCategory::RentalCar,
                LineCategory::RentalCarTax,
                LineCategory::LdwCdw,
                LineCategory::Fuel
            ]
        );
        // The stored spelling the frontend and trip.json use.
        assert_eq!(
            serde_json::to_value(LineCategory::LdwCdw).unwrap(),
            json!("LDW_CDW")
        );
    }

    #[test]
    fn totals_are_whole_cents_and_a_mismatch_is_flagged_not_hidden() {
        assert_eq!(line_total(12_999, 1), Some(13_000));
        assert_eq!(line_total(-500, 0), Some(-500));
        assert_eq!(line_total(i64::MAX, 1), None);
        assert_eq!(dollars(-1_205), "-$12.05");

        let mut wrong = line("2026-01-14", "Meal", "Dinner", 2_000, 165);
        wrong["total_cents"] = json!(2_500);
        wrong["date"] = Value::Null;
        let receipt = parsed(&answer("Meal", vec![wrong]));

        let item = &receipt.line_items[0];
        assert_eq!(item.total_cents, 2_165);
        assert_eq!(
            item.notes.as_deref(),
            Some(
                "Claude read a line total of $25.00 but base plus tax is $21.65. Check this line."
            )
        );
        // No date on the line: the receipt's date is used.
        assert_eq!(item.date, "2026-01-14");
    }

    #[test]
    fn a_bad_answer_is_an_error_not_a_crash() {
        let malformed = response(&json!("not the receipt object"));
        assert!(matches!(
            parse_response(&malformed),
            Err(ExtractError::BadResponse(_))
        ));
        assert!(matches!(
            parse_response("<html>"),
            Err(ExtractError::BadResponse(_))
        ));
        let unknown_category = answer("Lodging", vec![line("2026-01-12", "Spa", "Massage", 1, 0)]);
        assert!(matches!(
            parse_response(&response(&unknown_category)),
            Err(ExtractError::BadResponse(_))
        ));
        let no_text = json!({ "stop_reason": "end_turn", "content": [] }).to_string();
        assert!(matches!(
            parse_response(&no_text),
            Err(ExtractError::BadResponse(_))
        ));
        let refusal = json!({ "stop_reason": "refusal", "content": [] }).to_string();
        assert_eq!(parse_response(&refusal).unwrap_err(), ExtractError::Refused);
        let cut_off = json!({ "stop_reason": "max_tokens", "content": [] }).to_string();
        assert_eq!(
            parse_response(&cut_off).unwrap_err(),
            ExtractError::Truncated
        );
    }

    #[test]
    fn a_failed_parse_keeps_existing_lines_and_hands_over_to_manual_entry() {
        let mut receipt = parsed(&answer(
            "Meal",
            vec![line("2026-01-14", "Meal", "Lunch", 900, 0)],
        ));

        record_error(
            &mut receipt,
            &ExtractError::Network("timed out".to_string()),
        );

        assert_eq!(receipt.line_items.len(), 1);
        assert_eq!(receipt.status, ReceiptStatus::NeedsReview);
        assert!(
            receipt
                .extraction_error
                .unwrap()
                .contains("Could not reach Anthropic")
        );
    }

    #[test]
    fn a_missing_or_placeholder_api_key_is_reported() {
        let missing = Err(ExtractError::MissingApiKey);
        assert_eq!(resolve_api_key(None, None), missing);
        assert_eq!(
            resolve_api_key(Some("  ".to_string()), Some("OTHER=1\n")),
            missing
        );
        assert_eq!(
            resolve_api_key(None, Some("ANTHROPIC_API_KEY=your_key_here\n")),
            missing
        );
        assert_eq!(
            resolve_api_key(
                None,
                Some("# ANTHROPIC_API_KEY=abc\nANTHROPIC_API_KEY_OLD=x")
            ),
            missing
        );
        assert!(ExtractError::MissingApiKey.to_string().contains(".env"));

        let from_file = "# comment\r\nexport ANTHROPIC_API_KEY = \"test-key-1\"\r\n";
        assert_eq!(
            resolve_api_key(None, Some(from_file)).unwrap(),
            "test-key-1"
        );
        // The environment wins over the file.
        let from_env = Some("test-key-2".to_string());
        assert_eq!(
            resolve_api_key(from_env, Some(from_file)).unwrap(),
            "test-key-2"
        );
    }

    #[test]
    fn the_request_sends_pdfs_as_documents_and_pictures_as_images() {
        let pdf = request_body(
            media_type(Path::new("folio.PDF")).unwrap(),
            "QUJD",
            PaymentMethod::Gtcc,
        );
        let file = &pdf["messages"][0]["content"][0];
        assert_eq!(file["type"], "document");
        assert_eq!(
            file["source"],
            json!({ "type": "base64", "media_type": "application/pdf", "data": "QUJD" })
        );
        assert_eq!(pdf["model"], MODEL);
        assert_eq!(pdf["output_config"]["format"]["type"], "json_schema");
        assert!(
            pdf["messages"][0]["content"][1]["text"]
                .as_str()
                .unwrap()
                .contains("GTCC")
        );
        // This model rejects sampling settings and forced tool use.
        assert!(pdf.get("temperature").is_none() && pdf.get("tool_choice").is_none());

        let photo = request_body(
            media_type(Path::new("taxi.jpeg")).unwrap(),
            "QUJD",
            PaymentMethod::Personal,
        );
        assert_eq!(photo["messages"][0]["content"][0]["type"], "image");
        assert_eq!(
            photo["messages"][0]["content"][0]["source"]["media_type"],
            "image/jpeg"
        );
        assert_eq!(media_type(Path::new("scan.webp")), Some("image/webp"));

        assert_eq!(media_type(Path::new("phone.heic")), None);
        assert!(ExtractError::UnsupportedFile.to_string().contains(".heic"));
    }

    #[test]
    fn every_value_the_schema_allows_is_one_the_app_can_store() {
        let schema = schema();
        let values = |pointer: &str| schema.pointer(pointer).unwrap().as_array().unwrap().clone();
        let line = "/properties/line_items/items/properties";
        for value in values("/properties/receipt_type/enum") {
            serde_json::from_value::<ReceiptType>(value).unwrap();
        }
        for value in values("/properties/detected_payment_method/enum") {
            serde_json::from_value::<DetectedPaymentMethod>(value).unwrap();
        }
        for value in values("/properties/overall_confidence/enum") {
            serde_json::from_value::<Confidence>(value).unwrap();
        }
        assert_eq!(values(&format!("{line}/category/enum")).len(), 16);
        for value in values(&format!("{line}/category/enum")) {
            serde_json::from_value::<LineCategory>(value).unwrap();
        }
        for value in values(&format!("{line}/payment_method/enum")) {
            serde_json::from_value::<PaymentMethod>(value).unwrap();
        }
    }

    #[test]
    fn api_errors_become_words_the_owner_can_act_on() {
        let rejected = api_error(
            401,
            r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
        );
        assert!(rejected.to_string().contains("rejected the API key"));
        assert!(
            api_error(529, "")
                .to_string()
                .contains("Try again in a minute")
        );
        let other = api_error(400, r#"{"error":{"message":"image too small"}}"#);
        assert_eq!(
            other.to_string(),
            "Anthropic returned an error (400): image too small"
        );
    }
}
