# Decisions

Short records of choices that would be expensive to reverse. Newest at the bottom. Changing one needs the owner's approval and a new entry; do not edit an old entry.

ADR-001 to ADR-004 record decisions the owner made before Phase 4. Their "Why" and "Consequences" lines were written up at scaffold time; the owner should correct any that miss the real reason.

## ADR-001: Tier 1 personal desktop app on Tauri v2

- **Status:** Accepted (before Phase 4)
- **Decision:** TripTally is a Tier 1 personal desktop app built with Tauri v2: React + TypeScript for the window, Rust for everything behind it.
- **Why:** One user on two Windows machines, working with local receipt files. A desktop app reads a local folder directly, needs no hosting, and has no app store review.
- **Consequences:** No web or mobile build. Filesystem, export, and API work happen in Rust; the UI talks to Rust through Tauri commands.

## ADR-002: Laptop and desktop sync through a Google Drive trip folder

- **Status:** Accepted (before Phase 4)
- **Decision:** Each trip lives in a folder that Google Drive already syncs between the laptop and the desktop. The app keeps trip state in a `trip.json` file in that folder and checks its timestamp to detect a newer copy from the other machine. There is no cloud backend.
- **Why:** Zero servers to run, pay for, or secure. Receipts stay in storage the owner already controls.
- **Consequences:** Sync is only as fast as Google Drive. The app must handle the case where both machines changed the trip before Drive caught up. The Drive folder location is a per-machine setting and is never committed.

## ADR-003: `ANTHROPIC_API_KEY` stays in a local `.env` read only by Rust

- **Status:** Accepted (before Phase 4)
- **Decision:** The Claude API key lives in a local `.env` file that is gitignored. Only the Rust backend reads it. The frontend never receives it.
- **Why:** Anything given to the web layer can be read out of the app. Vite also ships every `VITE_`-prefixed variable to the frontend, so the key must never carry that prefix.
- **Consequences:** All Claude API calls are made from Rust. `.env.example` documents the variable name with a placeholder value. Each machine needs its own `.env`.

## ADR-004: JTR/FTR rules live in a readable JSON config, not in LLM prompts

- **Status:** Accepted (before Phase 4)
- **Decision:** Reimbursement rules (what is allowed, caps, rates) are stored in a JSON config file that a person can open and check against the regulation. The calculation code reads that file. Claude is used to read receipts, not to decide what the regulations say.
- **Why:** A rule in a prompt cannot be audited or tested, and a model can state a wrong number confidently. A rule in a file can be read, cited, diffed, and unit-tested.
- **Consequences:** Every rule value needs a source the owner has confirmed. When a regulation changes, the JSON changes and the tests show what moved.

## ADR-005: Phase 4 scaffold defaults

- **Status:** Provisional. Set while scaffolding; the owner can overturn any of them.
- **Decisions:**
  - `npm run lint` is the TypeScript type-check (`tsc --noEmit`) with the strict and unused-code flags from the starter template. ESLint is not installed because it is a new dependency and needs approval.
  - CI runs the frontend job on Linux and the Rust job on Windows, the only platform the app ships on. A newer push to the same branch cancels the older run.
  - Inter and JetBrains Mono are named in the font tokens but not bundled. Bundling them means adding font files or packages and needs approval.
  - Light or dark mode follows the operating system. No in-app switch.

## ADR-006: Contrast fixes and pill badges

- **Status:** Accepted (owner, 2026-11-29)
- **Decision:** The four status colors and the dark primary button text that missed the 4.5:1 contrast minimum were changed in `DESIGN.md` and `src/theme/tokens.css`. Status badges are pill-shaped. The old and new values, measured ratios, and the source of each value are in `DESIGN.md` section 7.
- **Why:** `DESIGN.md` section 6 requires 4.5:1 in both modes, and the Stitch handoff contradicted itself on badge shape.
- **Consequences:** `DESIGN.md` section 1 no longer matches the Stitch handoff verbatim. The dark `danger` value is the one color that did not come from the Stitch export.

## ADR-007: JTR/FTR calculation logic lives in Rust

- **Status:** Accepted (owner, 2026-11-29)
- **Decision:** The JTR/FTR calculation code is written in Rust, in `src-tauri/src/`. It stays pure (CLAUDE.md, architecture rule 2): plain data in, plain result out. The frontend displays results and never recomputes them.
- **Why:** The rules JSON file and the `.xlsx` export are already Rust-side, so the numbers never cross to the window and back, and there is one tested copy of each rule. `serde_json`, which reads the rules file, is already a dependency.
- **Consequences:** Every rule is tested with `cargo test`. The frontend needs a Tauri command for each result it shows. Moving the logic to TypeScript later would mean rewriting the rules and their tests.

## ADR-008: `trip.json` format, conflict rule, and a polling folder watcher

- **Status:** Provisional. Set while building P0 #1; the owner can overturn any of them.
- **Decisions:**
  - `trip.json` field names are snake_case and match the Rust structs in `src-tauri/src/trip.rs`. Money is whole cents (`lodging_cap_cents`, `mie_cap_cents`) and times are milliseconds since 1970 (`ingested_at_ms`), so neither passes through a floating-point number or a date library. Receipts are listed by a path relative to the trip folder (`raw/taxi.pdf`).
  - A save is refused with a `SyncConflict` when `trip.json`'s modified time on disk is not the one recorded when it was loaded. The app never merges two versions: the owner picks "Reload Latest" or "Keep Mine & Save Backup", and the second keeps the other version as `trip.backup-<time>.json`.
  - The folder watcher looks at the open trip's `raw/` folder every 2 seconds using the Rust standard library. A new file is registered once its size and modified time are the same on two looks in a row. The `notify` crate was not added because a new crate needs the owner's approval and polling needed none.
  - The trips folder path is a per-machine setting stored in the operating system's app-config folder, outside the repo and outside Google Drive.
- **Why:** These are the smallest choices that meet ADR-002 without a new dependency.
- **Consequences:** Renaming a `trip.json` field later means migrating every existing trip file on both machines. A change made on the other PC within the same clock tick as a local save would not be detected. A new receipt takes 2 to 4 seconds to appear after its file stops changing.

## ADR-009: `tauri-plugin-dialog` for the trips folder picker

- **Status:** Accepted (owner approved the dependency, 2026-11-29)
- **Decision:** The "Browse…" button uses the official Tauri dialog plugin, added as `tauri-plugin-dialog = { version = "2", default-features = false }`. Rust opens the picker (the `pick_folder` command); the frontend never calls the plugin itself, so no npm package and no capability permission were added.
- **Why:** Pasting a folder path is easy to get wrong. The default features are off because the plugin's default `gtk3` feature (its Linux dialog backend) needs an older GTK binding than Tauri 2.13 uses, and with it on Cargo downgraded `tauri` from 2.13.0 to 2.12.7 along with about 80 other packages.
- **Consequences:** `Cargo.lock` gains three packages: `tauri-plugin-dialog` 2.8.4 and `tauri-plugin-fs` 2.7.1 (Apache-2.0 OR MIT) and `rfd` 0.17.2 (MIT). None talks to a network service. There is no folder picker on Linux and the app may not compile there; it ships on Windows only (ADR-001). Turn the feature back on once the plugin and Tauri agree on a GTK binding, if Linux ever matters.
