# TripTally

A personal desktop app for reconciling travel receipts against JTR/FTR rules before filing a DTS voucher. Built with Tauri v2 (React + TypeScript + Rust).

**Status:** early build. You can pick a trips folder, create and open trips, and add receipt files by dropping them on the window or by putting them in the trip's `raw/` folder. Claude can read a receipt into line items (this needs your own Anthropic API key in a local `.env` file; see `.env.example`), and you check or type the line items beside the receipt. TripTally then checks the line items against an editable rules file (`src-tauri/rules/travel_rules.json`), flags what needs a look, and shows the GTCC and personal split with the expected M&IE allowance. In the trip form, "Look Up Rates" fills the lodging and M&IE caps for a ZIP code from the GSA Per Diem API (this needs your own free GSA API key in the same `.env` file). The rules file holds working defaults, not regulation text: this is personal prep math, not legal or audit authority. "Export DTS Sheet" writes an itemized Excel file (`.xlsx`), a `.csv` file, or both into the trip's `exports/` folder, for reading while you type the voucher into DTS. "Build Receipt Bundle" copies the receipts into the trip's `dts-upload/` folder, each renamed by date, category, merchant and amount (for example `2026-11-14_Lodging_Courtyard_Marriott_189.50.pdf`), ready to attach in DTS. The files in `raw/` are never changed. The window follows one written design, `DESIGN.md` (the "File Copy" look: an ink header, a manila receipt queue and statuses drawn as stamps), in light and dark to match Windows, and fits a 1280 by 800 window.

## Run it

You need [Node.js](https://nodejs.org) 24.2 or newer and the [Rust toolchain](https://rustup.rs). On Windows, Tauri also needs the Microsoft C++ Build Tools and WebView2 ([Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```
npm install
npm run tauri dev
```

## Check it

```
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

## Where things are

| File | What it is |
|---|---|
| `CLAUDE.md` | Rules for anyone (person or AI) changing this code |
| `DESIGN.md` | The design system; `src/theme/tokens.css` implements it |
| `DECISIONS.md` | Why the big choices were made |
| `VERIFY.md` | What has actually been tested, and what has not |
| `scripts/bundle-review.mjs` | Packs the code into one file for an outside review (`npm run bundle`) |
| `.github/workflows/ci.yml` | The checks GitHub runs on every push |

To use the Claude API later, copy `.env.example` to `.env` and put your own key in it. `.env` is never committed.
