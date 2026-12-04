# TripTally

Personal desktop app (Tier 1) that reconciles travel receipts against JTR/FTR rules for DTS vouchers.

Status: Phase 5.5. Built: P0 #1, trip workspaces (`trip.json` in a trips folder), receipt ingestion by drag-and-drop and by a folder watcher, and the sync conflict check (DECISIONS.md, ADR-008); and P0 #2, receipt parsing through the Claude API with a side-by-side receipt viewer and line-item editor (ADR-010); and P0 #3, Trip Settings, the JTR/FTR rules engine with compliance flags, and split disbursement (ADR-012), plus a lodging and M&IE rate lookup by ZIP code from the GSA Per Diem API (ADR-014); and P0 #4, the DTS spreadsheet export to `.xlsx` and `.csv` (ADR-015); and P0 #5, the receipt bundler, which copies receipts into the trip's `dts-upload/` folder under upload-ready names (ADR-016). All five P0 features are built. The Phase 5.5 glow-up pass restyled every screen in the "File Copy" look that `DESIGN.md` now describes (ADR-017). The bundle for the outside audit was made on 2026-12-03 (`npm run bundle` wrote `review-bundle.md`, which stays out of the repo). The outside audit came back; its Section #1 (reliability and logic) fixes are on the branch `fix/logic-hardening`: flags and overrides that tell apart two line items with the same id, recovery for a receipt left as Parsing, a paid parse kept across a sync conflict (ADR-019), compliance flags that follow the files in `raw/`, a notice on an out-of-date export or bundle result, and lodging caps by month (ADR-018). Next: the audit's remaining sections, starting with UI polish.

## Stack (locked)

Tauri v2, React + TypeScript (Vite), Rust. Package manager: npm. Tests: Vitest + React Testing Library for the frontend, `cargo test` for Rust.

## Commands

Frontend, from the repo root:

| Command | What it does |
|---|---|
| `npm run tauri dev` | Run the desktop app with live reload |
| `npm run dev` | Run only the web UI in a browser (no Rust backend) |
| `npm run lint` | Type-check (`tsc --noEmit`) |
| `npm test` | Run the Vitest suite once |
| `npm run build` | Type-check and build the web UI into `dist/` |
| `npm run bundle` | Write `review-bundle.md` for an outside review |

Rust, from `src-tauri/`:

| Command | What it does |
|---|---|
| `cargo fmt --check` | Fail if Rust code is not formatted (`cargo fmt` fixes it) |
| `cargo clippy -- -D warnings` | Lint; any warning fails |
| `cargo test` | Run the Rust tests |
| `cargo check` | Fast compile check |

The six checks (lint, test, build, fmt, clippy, cargo test) must pass locally and CI must be green before a branch is merged.

## Architecture rules

1. **Rust owns the outside world.** Filesystem reads and writes, folder watching, `.xlsx` export, and every Claude API call live in `src-tauri/src/`. The frontend never touches files, the network, or secrets. It asks Rust through Tauri commands (`invoke`).
2. **JTR/FTR calculation logic is pure.** Plain data in, plain result out: no file access, no network, no clock, no Tauri types. Every rule has a unit test. Rule values come from the JSON rules config (DECISIONS.md, ADR-004), never from constants in code and never from an LLM answer.
3. **The API key stays in Rust.** `ANTHROPIC_API_KEY` lives only in a local `.env` file that only the Rust backend reads. Never give it a `VITE_` prefix, never pass it to the frontend, never log it.

The calculation logic lives in Rust (DECISIONS.md, ADR-007). The frontend only displays results it gets through Tauri commands; it never recomputes them.

## UI guardrail: DESIGN.md tokens only

- Every color, font, size, and spacing value comes from `src/theme/tokens.css`, which implements `DESIGN.md`.
- No hardcoded colors (hex, `rgb()`, `hsl()`) and no off-scale spacing anywhere else. `src/theme/tokens.test.ts` fails the build on a hardcoded color.
- A new value goes into `DESIGN.md` first (owner approves), then `tokens.css`, then the component.
- No UI component library and no pixel-tweaking mid-feature. The Phase 5.5 glow-up pass is done (DECISIONS.md, ADR-017); a later feature follows `DESIGN.md` as it stands.

## Build rules

- One P0 feature per branch.
- After each feature, give the owner a 3 to 5 bullet plain-English summary of what changed for the user.
- Tag every claim `[verified]` (the command was run, output seen) or `[asserted]` (read or inferred) and keep `VERIFY.md` current.
- Record any decision that would be expensive to reverse in `DECISIONS.md`.

## 3-Strikes Reset

After 2 or 3 failed attempts at the same bug: stop. Explain the root cause in plain English, then offer to revert the branch or to bundle it (`npm run bundle`) for an outside audit. Do not try a fourth patch first.

## Stop & Ask Owner

Never do any of these without the owner's explicit approval:

- Change the stack (Tauri v2 + React + TypeScript + Rust).
- Add a dependency: an npm package, a Rust crate, a UI library, a font file.
- Add a paid account, paid API, or any new network service.
- Invent or guess a JTR/FTR rule, rate, cap, or citation. If the regulation text is not in hand, ask.
- Change a value in `DESIGN.md`.

## Public repo hygiene

This repo is treated as public from the first commit. Never commit a real name, machine name, local path, receipt, trip data, or API key. `.gitignore` blocks `.env` files and receipt formats; `npm run bundle` scans for secrets and personal data before a bundle leaves the machine.
