# DESIGN.md — TripTally "File Copy"
**Target Platform:** Tauri (React + TypeScript) Desktop App Window (1280×800+ widescreen-first)
**Domain:** Federal & DoD Travel Receipt Reconciliation for JTR & FTR DTS Vouchers
**Look:** File Copy: the federal office's own paperwork. Carbon ink, a manila folder, colored copies and rubber stamps.

The owner chose this look on 2026-12-03 from four sketches and approved the values in this file, as built, the same day. It replaces the earlier "Ledger Precision" system (section 7 keeps the history).

---

## 1. Semantic Color Tokens
Every text color is checked against every ground it sits on by `src/theme/tokens.test.ts` (4.5:1 or better, both modes).

| Token | Light Mode Value | Dark Mode Value | Usage / Notes |
|---|---|---|---|
| `background` | `#D9DDE6` (steel desk) | `#090B14` | App backdrop; the ground the receipt lies on |
| `surface` | `#FFFFFF` (bond paper) | `#151A2D` | Work areas, windows, fields |
| `surfaceSubtle` | `#F0F1F6` | `#1C2238` | Hover, quiet fills, the Pending stamp's ground |
| `textPrimary` | `#1B2036` (carbon ink) | `#ECEEF7` | Text, figures, the primary button |
| `textSecondary` | `#565D7E` | `#A6ADCE` | Labels, captions, the Pending stamp, field boxes |
| `accent` | `#4338A8` (stamp-pad violet) | `#A9AEFF` | Focus ring, the chosen ruleset, the Parsing stamp, checked boxes |
| `accentSubtle` | `#E8E7F8` | `#2B2D60` | The chosen ruleset's fill, notices |
| `border` | `#B5BBCF` | `#3A4268` | Hairlines between panes and on panels |
| `borderSubtle` | `#DADDE8` | `#252C48` | Dividers inside a pane |
| `success` | `#1E6B45` (green ink) | `#62D6A0` | The Verified stamp, in sync, saved |
| `successBg` | `#E4F1E9` | `#12301F` | Success banners |
| `warning` | `#7A4D00` (amber-brown ink) | `#F0C050` | The Needs Review stamp, warnings |
| `warningBg` | `#FBF0D2` | `#3A2C06` | Warning banners |
| `danger` | `#B3261E` (red ink) | `#FF8F85` | The Unallowable stamp, errors |
| `dangerBg` | `#FBE7E5` | `#3D1512` | Error banners |
| `band` | `#1B2036` | `#04050B` | The header band across the top of every screen |
| `bandText` | `#FFFFFF` | `#FFFFFF` | Titles and buttons on the band |
| `bandTextMuted` | `#C7CCE8` | `#C7CCE8` | Dates, sync status and quiet buttons on the band |
| `manila` | `#F1E3B8` (folder) | `#211D10` | What is in a folder: the Receipt Queue, and the Trips list on Trips Home |
| `manilaTextMuted` | `#6B5A33` (pencil on the folder) | `#BFAF85` | Takes the place of `textSecondary` on manila: labels, captions, the dropzone, the Pending stamp, quiet buttons |
| `copyCanary` | `#FFF1A6` (card copy) | `#4A4208` | GTCC Split |
| `copyPink` | `#FFD6DE` (traveler copy) | `#4B1524` | Personal Split |
| `overlay` | `#1B203699` | `#04050BB3` | The dimmed area behind a window (the band color at 60% and 70%) |

Color has jobs here, and only these: the band says "TripTally", manila says "what is in the folder" (the trips, then a trip's receipts), canary and pink say whose money, and the four inks say a status. Nothing is tinted for decoration.

---

## 2. Typography Roles
Three voices, each with one job. All three ship with Windows; no font file is bundled.

- **Franklin Gothic Medium**: what is printed on the form. Titles, headings, labels, stamps.
- **Consolas**: what is typed onto the form. Field values, file paths, every figure. `font-variant-numeric: tabular-nums`.
- **Segoe UI**: what the app says. Messages, helper text, buttons.

1. **`pageTitle`**: 22px / 1.2 / Franklin Gothic Medium / Tracking +0.01em (the trip name, "TripTally", a window's title)
2. **`sectionHeading`**: 13px / 1.3 / Franklin Gothic Medium / Uppercase / Tracking +0.09em (pane titles)
3. **`label`**: 11px / 1.35 / Franklin Gothic Medium / Uppercase / Tracking +0.08em (field labels, column heads, group heads, stamps)
4. **`body`**: 13px / 1.45 / Segoe UI Regular (messages, buttons, list rows)
5. **`caption`**: 11px / 1.35 / Segoe UI Medium (500) (helper sentences, counts)
6. **`typed`**: 13px / 1.45 / Consolas Regular (everything typed into a field; a dropdown's choice is the app's wording, so it takes `body`)
7. **`figure`**: 13px & 15px / 1.2 / Consolas Bold (amounts, dates, totals)
8. **`stampLarge`**: 28px / 1 / Franklin Gothic Medium / Uppercase / Tracking +0.09em (the status stamped in the Receipt Viewer's header; the largest type on the screen, as the chosen sketch drew it)

---

## 3. Spacing Scale & Layout Grid
- **Scale:** `4px` (micro), `8px` (compact), `12px` (standard padding), `16px` (panel gutter), `24px` (view margins).
- **Corners:** `2px` everywhere, stamps included. Hairlines are `1px`.
- **Desktop Window Bounds:** Min-width 1280px, Target 1440×900px, 100vh locked viewport with independent scroll areas in the Receipt Queue, the Receipt Viewer, and the Line Items.
- **Buttons stay in view.** In the Line Items pane and in every window, the fields scroll and the row of buttons under them does not.
- **Fields are form blocks:** the label sits inside the box, top left, with the typed value under it.
- **Trips Home:** the trips folder is one ruled line on the desk (its label, its path, "Change"); the trips lie on manila, one ruled row each. Both are at most `1232px` wide (the width they have at the 1280px minimum) and centered on the desk, so a wide window looks like the minimum one.
- **Receipt Viewer header:** the file name with its stamp at the right, then the row of tools from the left.
- **Compliance Flags:** one set of columns for every row (stamp, message, "Go to Receipt", the row's own action), so each button keeps its place down the list. A list longer than three rows shows the first three whole, says "Showing 3 of N rows.", and has an Expand All button; expanded, the list scrolls on its own at up to 40% of the window, so the panes below keep their buttons in view.
- **A line item takes two rows** and never scrolls sideways: Date, Description, Total; then DTS Category, Base, Tax, Card. Every field shows its whole value at the 1280px minimum.

---

## 4. Three Button Tiers
- **Primary:** solid `textPrimary` with `surface` text (ink on paper; in dark mode, paper on ink). One per screen or window: the thing to do next. Active scale 0.99.
- **Secondary:** `surface` fill, `border` hairline, `textPrimary` text, hover `surfaceSubtle`.
- **Ghost:** transparent, `textSecondary` text, hover `surfaceSubtle`, no border.
- **On the band:** primary turns over (`bandText` fill, `band` text); secondary is transparent with a `bandText` outline at 40% and `bandText` text; ghost is `bandTextMuted`.
- A button's label stays on one line. The Receipt Viewer's row of tools wraps its buttons when the pane is too narrow for them.

---

## 5. Status Stamp Matrix
*Rule: never rely on color alone. Each stamp pairs a glyph with words, and its outline says the state with no color at all.*

A stamp is an outlined box, never filled: uppercase `label` type in the ink color, tilted 1.5 degrees.

| Status | Glyph | Ink | Outline |
|---|---|---|---|
| Verified | ✓ | `success` | double rule, 3px |
| Needs Review, and every warning | ⚠ | `warning` | dashed, 1.5px |
| Pending, and every note | ○ / ℹ | `textSecondary` (`manilaTextMuted` on manila) | dotted, 1.5px |
| Unallowable, and every flag | ✕ | `danger` | solid, 2px |
| Parsing | ⟳ (turns) | `accent` | solid, 1.5px |

The ruleset on a trip row (JTR or FTR) is a plain box, not a stamp: it is not a status.

In the Receipt Viewer's header the open receipt's status is stamped large (`stampLarge`). It lands with one short press (160ms) and never covers the receipt.

---

## 6. Accessibility & Tauri Guidelines
- Keyboard navigation: `Tab` reaches every control; each line item reads Date, Description, DTS Category, Base, Tax, Card, Delete in that order.
- Focus ring: 2px solid `accent`, 2px offset; on the band, `bandText`.
- WCAG AA 4.5:1 minimum contrast for text, in light and dark. The pairs are listed and tested in `src/theme/tokens.test.ts`.
- A running job is announced to a screen reader, and so is its result. In a window whose body scrolls, the result is scrolled into view.
- Motion is one stamp press and the Parsing glyph's turn; both stop when the system asks for reduced motion.
- Clear empty, parsing, and sync conflict states.

---

## 7. Implementation Notes

### Code tokens

`src/theme/tokens.css` is the single code tokens file. Token names become CSS variables in kebab-case with a `--color-` prefix (`copyCanary` is `--color-copy-canary`). The spacing scale is `--space-xs` 4px, `--space-sm` 8px, `--space-md` 12px, `--space-lg` 16px, `--space-xl` 24px. Typography roles are the classes `text-page-title`, `text-section-heading`, `text-label`, `text-body`, `text-caption`, `text-figure` (13px) and `text-figure-lg` (15px); a field takes `typed` through the class `input`. Button tiers are `btn btn-primary`, `btn btn-secondary`, `btn btn-ghost`. A stamp is `badge` with `badge-verified`, `badge-needs-review`, `badge-pending`, `badge-unallowable` or `badge-parsing`; `stamp-lg` makes it large.

Light or dark follows the operating system setting. There is no in-app switch. Dark mode is the carbon sheet: blue-black grounds with the same inks lightened.

### Derived values

Seven values are mixed from the tokens in section 1 rather than listed there, so they follow light and dark by themselves. All seven are variables in `src/theme/tokens.css`. A new one needs the owner's approval like any other value.

| Variable or place | Mix | Job |
|---|---|---|
| `--field-box` | `textSecondary` at 70% over `surface` | A field's outline (3:1 on paper) |
| `--rule-on-color` | `textPrimary` at 16% | A divider that reads on white, manila, canary or pink |
| `--button-primary-bg-hover` | `textPrimary` at 86% over `surface` | The primary button under the pointer |
| `--band-outline`, `--band-hover` | `bandText` at 40% and at 14% | A secondary button's outline on the band; any band button under the pointer |
| `--banner-outline` | the banner's own ink at 35% | The edge of a success, warning or error slip |
| `--rail-row-hover` | `surface` at 55% over `manila` | A Receipt Queue row under the pointer lightens toward the paper it becomes when chosen |

### Fonts

Franklin Gothic Medium, Consolas and Segoe UI ship with Windows 10 and 11. Each role names a fallback (`Segoe UI`, `Cascadia Mono`, the system fonts) for a machine without them. Bundling a font file needs the owner's approval.

### History

- 2026-11-29: the first system, "Ledger Precision" from the Stitch handoff (slate grounds, one blue accent, pill badges, Inter and JetBrains Mono, neither of them installed or bundled). Six contrast pairs were corrected with the owner that day.
- 2026-12-03: the owner asked for new looks, saw four sketches of the Trip Dashboard in light and dark, and chose File Copy. Every value in sections 1 to 5 changed. The direction and its reasons are in `.impeccable/surfaces/src-tripdashboard-tsx.md`. The owner approved the values as built the same day, with the large stamp at 28px (it was first built at 18px; the chosen sketch drew it at about 30px).
- 2026-12-04: UI polish after the outside audit. The owner approved `manilaTextMuted` (`#6B5A33` light, `#BFAF85` dark): quiet text on manila had been the cool blue-gray `textSecondary`, which passed but read as a different paper. It is tested on manila, on `surface` (a chosen row) and on `surfaceSubtle` (a hovered quiet button). The same day the owner chose a cap on Trips Home's width (section 3) and an Expand All on a long Compliance Flags list.

### Questions settled on 2026-12-03

1. **Parsing badge text in dark mode.** The owner's answer under the old system was to keep readable text over the design's blue. In File Copy the Parsing stamp is `accent` ink on `surface` or `manila`, which passes in both modes, so the special token is gone.
2. **Primary button color in light mode.** The old question (near-black or blue) was left open by the owner and lapsed with the old palette: there is no blue. The primary button is `textPrimary`.
3. **The area behind a window.** `overlay` is new: the band color at 60% in light and 70% in dark.

### Known departures

- Statuses use text glyphs (✓ ⚠ ✕ ○ ⟳ ℹ) rather than drawn icons. The tests and the screen-reader wording rely on them.
- The large stamp sits in the Receipt Viewer's header, not on the receipt as the sketch drew it: nothing on a receipt may be covered.
- Dropdowns are set in Segoe UI, not Consolas as the sketch drew them: in Consolas the longer choices did not fit their columns at the 1280px minimum.
