# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

TripTally is a Windows desktop app (Tauri v2). Its screens are HTML and CSS drawn in the system WebView, so the design language is the web's, inside one desktop window.

## Users

Federal and DoD travelers back from an official trip. First the owner, then coworkers in the owner's office (owner, 2026-12-03), so the app has to make sense to someone who has never seen it.

They use it at a desk after the trip, in one longer sitting on a monitor: all of a trip's receipts at once, then the export, then the voucher is typed into DTS (owner, 2026-12-03).

## Product Purpose

Reconcile a trip's receipts against the JTR/FTR travel rules before a DTS voucher is filed. Success is a voucher the traveler can file without surprises: every receipt read into line items, every line checked, the card and personal split worked out, and the files ready to attach.

## Positioning

The receipt and its line items sit side by side, and the person does the checking. TripTally reads the receipt, applies an editable rules file, flags what needs a look and never decides for the traveler. Everything stays in local files the traveler owns.

## Operating Context

- The Defense Travel System (DTS) voucher, typed by hand from TripTally's exported sheet.
- The Joint Travel Regulations (JTR) and Federal Travel Regulation (FTR); GSA per diem rates for lodging and M&IE.
- The Government Travel Charge Card (GTCC) beside personal payment; the split between them matters.
- Receipts as they come: hotel folios, rental car agreements, fuel, parking, phone photos, PDFs.
- A trips folder that may be shared between two Windows PCs through a synced drive.
- Excel, for reading the exported sheet.

## Capabilities and Constraints

- Trip workspaces, receipt ingestion (drop or watched folder), receipt parsing into line items, a line-item editor beside the receipt, compliance flags with notes, trip settings with per diem lookup, the DTS spreadsheet export, and the receipt bundle with upload-ready names.
- Windows only. Light or dark follows the operating system; there is no in-app switch. Minimum window 1280 by 800.
- No font files are bundled. A new font file is a dependency and needs the owner's approval; otherwise type comes from fonts Windows ships.
- Every color, size and spacing value lives in `src/theme/tokens.css`, which implements `DESIGN.md`. No UI component library.
- The numbers are personal prep math, not a ruling. DTS and the approving official decide what is paid.
- The original receipt files are never changed or deleted.
- Open: how coworkers receive the app. No installer has been built or tested.

## Brand Commitments

- The name is TripTally.
- Interface text is plain English with Title Case labels for buttons, panes and statuses.

## Evidence on Hand

No real receipts, trips or names are in the repository, and none may be added. Any sample data shown in a design or a test is made up and must not be presented as real.

## Product Principles

1. The receipt stays in view beside its numbers; the person checks, the app assists.
2. Say what needs a look and why, in words. A flag never stops the traveler from exporting.
3. Prep math, not authority: never present a figure as a ruling.
4. Never touch the original receipts.
5. A coworker opening it for the first time can tell what to do next.

## Accessibility & Inclusion

- WCAG AA contrast, 4.5 to 1 minimum, in both light and dark.
- Status is never carried by color alone: a glyph and words go with it.
- Everything is reachable by keyboard, with a visible focus ring.
