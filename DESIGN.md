# Mini DESIGN.md — TripTally Desktop Handoff Specification
**Target Platform:** Tauri (React + TypeScript) Desktop App Window (1280×800+ widescreen-first)
**Domain:** Federal & DoD Travel Receipt Reconciliation for JTR & FTR DTS Vouchers
**Vibe:** Crisp, Ledger-Clean, High-Contrast

---

## 1. Semantic Color Tokens
High-contrast financial utility with explicit WCAG AA/AAA compliance:

| Token | Light Mode Value | Dark Mode Value | Usage / Notes |
|---|---|---|---|
| `background` | `#F8FAFC` (Slate-50) | `#0B0F19` | Main desktop app backdrop |
| `surface` | `#FFFFFF` | `#131B2E` | Window content cards, main panels |
| `surfaceSubtle` | `#F1F5F9` (Slate-100) | `#1A243B` | Table headers, secondary toolbars, side rail |
| `textPrimary` | `#0F172A` (Slate-900) | `#F8FAFC` | Primary labels, financial figures, headers |
| `textSecondary` | `#475569` (Slate-600) | `#94A3B8` | Column headers, meta dates, helper descriptions |
| `accent` | `#1D4ED8` (Blue-700) | `#3B82F6` | Primary CTAs, active selection tabs, focus rings |
| `accentSubtle` | `#EFF6FF` (Blue-50) | `#1E3A8A33` | Selected row highlight, active ruleset indicator |
| `border` | `#CBD5E1` (Slate-300) | `#2A374F` | Crisp 1px hairlines separating split-panes & tables |
| `borderSubtle` | `#E2E8F0` (Slate-200) | `#1E293B` | Internal cell borders, subtle dividers |
| `success` | `#065F46` (Emerald-800)| `#10B981` | Verified receipts, compliant expenses |
| `successBg` | `#ECFDF5` (Emerald-50) | `#064E3B4D` | Verified badges and banners |
| `warning` | `#92400E` (Amber-800)  | `#F59E0B` | Over-cap warnings, missing required data |
| `warningBg` | `#FFFBEB` (Amber-50)   | `#78350F4D` | Warning banners and pills |
| `danger` | `#991B1B` (Red-800)    | `#F87171` | Non-reimbursable items (alcohol, valet, LDW) |
| `dangerBg` | `#FEF2F2` (Red-50)     | `#7F1D1D4D` | Unallowable cost flags, error pills |

---

## 2. Typography Roles (5 Core Roles)
Font Family: System UI / Inter with `font-feature-settings: "tnum" 1, "cv05" 1` for guaranteed tabular alignment:

1. **`pageTitle`**: 18px / 1.25 / Bold (700) / Tracking -0.015em (Window title, active trip title)
2. **`sectionHeading`**: 13px / 1.3 / SemiBold (600) / Uppercase / Tracking +0.05em (Pane titles, table headers)
3. **`body`**: 13px / 1.45 / Regular (400) (Merchant names, dropdowns, general labels)
4. **`caption`**: 11px / 1.35 / Medium (500) (Sync status, ruleset badge, secondary timestamps)
5. **`figure` (Tabular Numbers)**: 13px & 15px / 1.2 / SemiBold (600) / `font-mono tabular-nums` (Amounts, lodging caps, taxes, disbursement splits)

---

## 3. Spacing Scale & Layout Grid
- **Scale:** `4px` (micro), `8px` (compact), `12px` (standard padding), `16px` (panel gutter), `24px` (view margins).
- **Desktop Window Bounds:** Min-width 1280px, Target 1440×900px, 100vh locked viewport with independent scroll areas in Left Rail, Center Receipt Viewer, and Right Line-Item Editor.

---

## 4. Three Button Tiers
- **Primary:** Solid slate-900 background (`#0F172A`), white text, crisp 4px border radius, subtle hover lift (`hover:bg-slate-800`), active scale 0.99.
- **Secondary:** White surface, slate-300 border (`#CBD5E1`), slate-800 text, hover slate-50 background.
- **Ghost:** Transparent background, slate-600 text, hover slate-100 background, zero border.

---

## 5. Compliance Status Badge Matrix
*Rule: Never rely on color alone—pair visual icon with text label.*
- `[✓ Verified]`: Emerald text + emerald icon + `#ECFDF5` pill background.
- `[⚠ Needs Review / Cap Alert]`: Amber text + alert triangle icon + `#FFFBEB` background.
- `[✕ Unallowable Item]`: Red text + slash circle icon + `#FEF2F2` background.
- `[⟳ Claude Parsing]`: Blue text + animated spin icon + `#EFF6FF` background.

---

## 6. Accessibility & Tauri Guidelines
- Keyboard navigation: `Tab` traverses interactive line-item inputs, `J`/`K` jumps receipts in left rail, `V` toggles verified state.
- WCAG AA 4.5:1 minimum contrast ratio strictly maintained across both light and dark token palettes.
- Clear empty, parsing, and sync conflict states.

---

## 7. Implementation Notes (added at the Phase 4 scaffold, not part of the Stitch handoff)

Sections 1 to 6 are the Stitch "Mini DESIGN.md" handoff, with four status colors in section 1 changed by the owner on 2026-11-29 to meet the 4.5:1 contrast minimum (see "Contrast changes" below). This section records how the sections map to code and the values the handoff left open. Every value below comes from the same Stitch export (its long-form "Ledger Precision" light and dark systems and its screen code) unless a row says otherwise.

### Code tokens

`src/theme/tokens.css` is the single code tokens file. Token names become CSS variables in kebab-case with a `--color-` prefix (`surfaceSubtle` is `--color-surface-subtle`). The spacing scale is `--space-xs` 4px, `--space-sm` 8px, `--space-md` 12px, `--space-lg` 16px, `--space-xl` 24px, matching the names in the Stitch screen code. Typography roles are the classes `text-page-title`, `text-section-heading`, `text-body`, `text-caption`, `text-figure` (13px) and `text-figure-lg` (15px). Button tiers are `btn btn-primary`, `btn btn-secondary`, `btn btn-ghost`.

Light or dark follows the operating system setting. There is no in-app switch yet.

### Values the handoff left open

| Item | Value | Source |
|---|---|---|
| Dark primary button | `accent` background, `background` text (dark text on blue), hover `#4D8EFF` | Ledger Precision Dark, dark screen code; text color changed from `textPrimary` for contrast |
| Badge shape | Pill, `9999px` radius (`--radius-pill`), status badges only | Ledger Precision Dark; owner's decision 2026-11-29 |
| Dark secondary button | `surface` background, `border` border, `textPrimary` text, hover `surfaceSubtle` | Ledger Precision Dark |
| Dark ghost button | transparent, `textSecondary` text, hover `surfaceSubtle` | Ledger Precision Dark |
| Figure font | JetBrains Mono, then the system monospace font | Ledger Precision (light and dark) |
| Focus ring | 2px solid `accent`, 2px offset | Ledger Precision (light and dark) |

Inter and JetBrains Mono are not bundled with the app. Where they are not installed, text falls back to the system UI and system monospace fonts.

### Contrast changes (owner approved, 2026-11-29)

Six pairs measured below the 4.5:1 minimum in section 6. Each was changed; ratios are WCAG contrast, badge backgrounds blended over `surface`.

| Pair | Was | Now | Ratio before → after | Source of the new value |
|---|---|---|---|---|
| Light `success` on `successBg` | `#059669` | `#065F46` | 3.58 → 7.29 | Ledger Precision (light) badge text |
| Light `warning` on `warningBg` | `#D97706` | `#92400E` | 3.07 → 6.84 | Ledger Precision (light) badge text |
| Light `danger` on `dangerBg` | `#DC2626` | `#991B1B` | 4.41 → 7.60 | Ledger Precision (light) badge text |
| Dark `danger` on `dangerBg` | `#EF4444` | `#F87171` | 4.17 → 5.67 | Not in the Stitch export. One step lighter in the same red family (Red-400). The export's own dark error color `#FFB4AB` (9.24) is the alternative |
| Dark primary button text | `textPrimary` | `background` | 3.52 → 5.21 | Existing token |
| Dark primary button text, hover | `textPrimary` | `background` | 3.03 → 6.04 | Existing token |

### Open questions for the owner

Decide each one before the feature that needs it. Until then the tokens follow sections 1 to 6 as written.

1. **Primary button color in light mode.** Section 1 lists `accent` for "Primary CTAs", section 4 makes the primary button slate-900. The tokens follow section 4. Recommendation: keep slate-900 (white text measures 17.85 on it; 6.70 on `accent`) and keep `accent` for selection, links and focus rings.
2. **Parsing badge text in dark mode.** Section 5 asks for blue text on the blue badge background. In dark mode `accent` on `accentSubtle` measures 4.30 over `surface`, under the 4.5:1 minimum (light mode measures 6.16 and passes). Until this is decided, `tokens.css` uses `textPrimary` for that text in dark mode (15.12) through `--badge-parsing-text`. No receipt can reach the Parsing status yet.
