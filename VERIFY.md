# Verification Register

Every claim about this project carries one of two tags:

- **[verified]**: the command was run and its output was read. The date and environment are recorded.
- **[asserted]**: read, inferred, or expected. Nobody has proven it by running something.

A claim moves from asserted to verified only when someone runs the check and records the result here. Anything in "Never Tested" is unknown, not assumed fine.

## Verified

Environment for rows 1 to 16: Windows 10, Node 26.13.0, npm 11.20.0, rustc and cargo 1.98.1, on 2026-11-29, against the uncommitted Phase 4 working tree.

| # | Check | Result |
|---|---|---|
| 1 | `npm run lint` | [verified] exit 0. `tsc --noEmit` reported no errors. |
| 2 | `npm test` | [verified] exit 0. 3 test files, 8 tests, all passed. |
| 3 | `npm run build` | [verified] exit 0. 19 modules; `dist/` holds index.html, one CSS file (4.45 kB), one JS file (220.58 kB). |
| 4 | `cargo fmt --check` in `src-tauri/` | [verified] exit 0, no output. |
| 5 | `cargo clippy -- -D warnings` in `src-tauri/` | [verified] exit 0, no warnings. |
| 6 | `cargo test` in `src-tauri/` | [verified] exit 0. 1 passed: `tests::backend_status_reports_ready`. |
| 7 | `cargo check` and `cargo build` in `src-tauri/` | [verified] exit 0. `target/debug/triptally.exe` was produced. |
| 8 | Rows 4 to 7 with no `dist/` folder present | [verified] exit 0. The Rust CI job does not need a frontend build first. |
| 9 | `node scripts/bundle-review.mjs --out /tmp/review-bundle-check.md` (Git Bash) | [verified] exit 0, 30 files bundled, 0 skipped, 0 secret/PII warnings. The output file was read, then deleted. The first run raised one false alarm (the icon name `128x128@2x.png` read as an email address); the pattern was corrected and that name added to the scanner's test. |
| 10 | Bundler flags on a throwaway fixture repo | [verified] `--root`, `--out`, `--ignore`, `--only`, `--diff`, `--max-bytes` each did what `--help` says. A planted fake API key gave exit 1 and a warning naming the file and line. A bad `--diff` ref, a bad `--max-bytes`, and an unknown flag each gave exit 2. A folder that is not a git repo was bundled by a plain walk that skipped `node_modules` and `.env`. |
| 11 | The token guard fails when it should | [verified] Adding `color: #ff0000` to `src/App.css` made `npm test` fail in "no hardcoded colors outside tokens.css". The line was removed and the suite passed again. |
| 12 | Hello World screen renders from tokens | [verified] Opened `npm run dev` in a Chromium browser pane, light and dark. Computed styles matched `DESIGN.md`: background `#F8FAFC` / `#0B0F19`, card `#FFFFFF` / `#131B2E` with a 1px `#CBD5E1` / `#2A374F` border and 4px radius, title 700 18px, section heading 600 13px uppercase, figures 600 15px and 13px in the mono stack with `tabular-nums`, all three button tiers in both modes. No console errors. |
| 13 | `.gitignore` | [verified] `git check-ignore` reports `.env`, `.env.local`, `receipt.pdf`, `scan.jpg`, `docs/shot.png`, `node_modules/`, `dist/`, `src-tauri/target/`, and `review-bundle.md` as ignored. `.env.example`, `src-tauri/icons/*`, `package-lock.json`, and `src-tauri/Cargo.lock` are trackable. |
| 14 | Contrast of the `DESIGN.md` color pairs | [verified] Computed with the WCAG formula. 20 of 26 pairs passed 4.5:1 at the scaffold. The 6 that failed were changed; see row 19. |
| 15 | `npm install` | [verified] "found 0 vulnerabilities" across 100 packages. |
| 16 | GitHub Action versions in `ci.yml` | [verified] `actions/checkout` v7, `actions/setup-node` v7, and `Swatinem/rust-cache` v2 were the latest release lines on the GitHub API. |
| 17 | GitHub Actions CI on the first push (commit `11fbf3b`, 2026-11-29, GitHub-hosted `ubuntu-latest` and `windows-latest` runners) | [verified] Both jobs succeeded: "Frontend (lint, test, build)" and "Rust (fmt, clippy, test)". Run: https://github.com/tcjewell-tech/trip-tally/actions/runs/46302771036. The Windows runner did ship clippy and rustfmt. |
| 18 | `npm run tauri dev` on Windows 10, 2026-11-29 (owner's screenshot of the running window) | [verified] The window rendered the "TripTally — Workshop Ready" card in dark mode and its bottom line read "Rust backend ready", so the round trip from the window to the Rust `backend_status` command works. The screenshot did not include the title bar, so the window title "TripTally" was not confirmed. |
| 19 | Contrast after the 2026-11-29 color changes (`DESIGN.md` section 7, "Contrast changes") | [verified] Recomputed with the WCAG formula. The six pairs that failed in row 14 now measure 7.29, 6.84, 7.60, 5.67, 5.21 and 6.04. The new status colors also pass on `surface`, `background` and `surfaceSubtle`. Not looked at on screen in the real window. |

Rows 20 to 25: P0 #1 (trip workspace and receipt ingestion), branch `feat/workspace-ingestion`, 2026-11-29, same machine and tool versions as rows 1 to 16, against the uncommitted working tree.

| # | Check | Result |
|---|---|---|
| 20 | `npm run lint` | [verified] exit 0. |
| 21 | `npm test` | [verified] exit 0. 5 test files, 21 tests, all passed. They cover the Trips Home empty state, saving a trips folder, the missing-folder banner, New Trip form validation and the payload it sends (caps in cents), Receipt Queue grouping and badges, a watcher update, a simulated file drop, and the Sync Conflict banner with both of its buttons. |
| 22 | `npm run build` | [verified] exit 0. 30 modules; one CSS file (8.37 kB), one JS file (249.97 kB). |
| 23 | `cargo fmt --check` and `cargo clippy -- -D warnings` in `src-tauri/` | [verified] both exit 0. |
| 24 | `cargo test` in `src-tauri/` | [verified] exit 0. 8 passed: trip creation, bad input refused, `trip.json` round trip, name collisions suffixed `_2` and `_3` without overwriting, unsupported files ignored, `SyncConflict` on an outside change plus the backup save, the watcher's two-look rule, trip listing. The Phase 4 `backend_status` command and its test were removed with the Hello World screen. |
| 25 | Screens in a Chromium browser pane with a stand-in backend, dark and light | [verified] Trips Home, the New Trip form (opens as a true modal, shows its six errors, closes on Escape), the Trip Dashboard with all four status badges, and the conflict banner rendered from tokens with no console errors. Not compared side by side with the Stitch screens. |
| 26 | The real window, end to end: `npm run tauri dev` on Windows 10, driven by a script over WebView2 remote debugging, with the trips folder on a local NTFS disk | [verified] All 9 steps passed. A fresh install showed the onboarding card. A missing folder was refused and a real one saved. The New Trip form created the trip folder, `raw/`, and `trip.json`. The trip opened as "In sync". A file written into `raw/` appeared in the queue as Pending by itself after 3.6 seconds, and a `.txt` beside it was ignored. `ingest_receipt_files` stored a same-named file as `_2` and left the first untouched. Rewriting `trip.json` from outside raised the conflict banner, `save_trip` was refused without overwriting, "Reload Latest" cleared it, and "Keep Mine & Save Backup" kept the other version as a `trip.backup` file. "← All Trips" went back and the watcher stopped. The test settings file and folders were deleted afterwards. |

Rows 27 to 29: the "Browse…" button for the trips folder, branch `feat/trips-folder-browse`, 2026-11-29, same machine and tool versions, against the uncommitted working tree.

| # | Check | Result |
|---|---|---|
| 27 | The six checks | [verified] `npm run lint` exit 0. `npm test` exit 0, 22 tests passed (one new: Browse fills the path, and a cancelled picker leaves it alone). `npm run build` exit 0. `cargo fmt --check` and `cargo clippy -- -D warnings` exit 0. `cargo test` exit 0, 8 passed. |
| 28 | What adding `tauri-plugin-dialog` does to `Cargo.lock` | [verified] With `default-features = false`: 441 packages become 444. Added: `tauri-plugin-dialog` 2.8.4, `tauri-plugin-fs` 2.7.1, `rfd` 0.17.2. Changed: none; `tauri` stays 2.13.0. With default features on, Cargo changed 80 packages, including `tauri` 2.13.0 to 2.12.7 and `wry` 0.58.2 to 0.57.4, so that form was not kept. Licenses read from `cargo metadata`: Apache-2.0 OR MIT for the two plugins, MIT for `rfd`. |
| 29 | "Browse…" in the real window (`npm run tauri dev`, Windows 10, driven by a script) | [verified] Clicking "Browse…" opened the Windows folder picker titled "Choose your trips folder". Cancelling it left the path field unchanged and the window responsive. |
| 30 | "Browse…" used by hand in the real window (owner, Windows 10, 2026-11-29 and 2026-11-30) | [verified] by the owner's report, not by a script: he picked a folder with "Browse…", saved it with "Use this folder", closed the app, and on reopening it showed the same folder. This is the first check of the app reading its saved trips folder at startup. |

Rows 31 to 36: P0 #2 (receipt parsing, receipt viewer, line-item editor), branch `feat/claude-extraction`, 2026-11-30, same machine and tool versions, against the uncommitted working tree. No Anthropic API key was present, so no row here involves a live API call.

| # | Check | Result |
|---|---|---|
| 31 | `npm run lint`, `npm test`, `npm run build` | [verified] all exit 0. 7 test files, 35 tests passed. New tests cover the line-item editor (rendering, add, edit, delete, dollars to whole cents, Mark Verified, a bad amount blocking the save, the failed-parse banner with manual entry, Re-Parse asking first), the receipt viewer (zoom, rotate, embedded PDF, system-viewer button, HEIC message, a refused read), and Parse All Pending (one receipt at a time; stops on a missing key). Build: 33 modules, CSS 9.96 kB, JS 260.16 kB. |
| 32 | `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` in `src-tauri/` | [verified] all exit 0. 20 tests passed, 12 of them new: a hotel folio response split into Lodging, LodgingTax and Valet lines; a rental car response split into RentalCar, RentalCarTax, LDW_CDW and Fuel; malformed, refused and cut-off answers returned as errors; a missing or placeholder API key; whole-cent totals with a mismatch flagged on the line; PDFs sent as documents and pictures as images; every value the schema allows parses into the app's types; API error codes turned into instructions; 13 path-traversal attempts refused; edits saved with Rust's totals; a pre-parsing `trip.json` still loads. |
| 33 | What adding `reqwest` (json, native-tls) and `base64` does to `Cargo.lock` | [verified] 444 packages become 459. 13 added, licenses read from `cargo metadata`: all MIT or Apache-2.0. Two packages (`foreign-types`, `foreign-types-shared`) gained a second, older version for the Linux-only OpenSSL binding; nothing was downgraded and `tauri` stays 2.13.0. The same change with `rustls` added 35 packages and was not kept. |
| 34 | The API key stays out of the frontend | [verified] After `npm run build`, no file in `dist/` or `src/` contains `ANTHROPIC` or `api.anthropic.com`. The key is read only in `src-tauri/src/extract.rs`. |
| 35 | The real window, end to end, with no API key: `npm run tauri dev` on Windows 10, driven by a script over WebView2 remote debugging | [verified] All 6 steps passed. A new trip was written with `"GTCC"`. A generated PNG, a one-page PDF and a fake HEIC were registered by the watcher. The PNG arrived from `read_receipt_bytes` as raw bytes and drew at its real size; zoomed and rotated a quarter turn it filled a box twice as wide as tall. `extract_receipt` returned `MissingApiKey`, every receipt stayed Pending, and "Parse All Pending" stopped with the instructions on screen. A line typed as 6.5 and 0.55 was saved by Rust as 650 + 55 = 705 cents and the receipt became Verified. `read_receipt_bytes` refused four paths outside `raw/`, and `save_receipt_edits` refused to set a receipt back to Pending. The PDF showed in an embedded frame from a blob URL. The HEIC showed the system-viewer message. |
| 36 | Screenshots of the real window from row 35 (dark mode, 1440 by 900) | [verified] Looked at four: the three panes (queue, receipt, line items) lay out side by side; the rotated photo and the PDF render; the line-item table is narrow in its pane and scrolls sideways. One fix came out of it: the dropdowns in the table were squeezed to an arrow with no value showing, and now keep their own width. Not compared with the Stitch screens, and light mode was not looked at. |
| 37 | One live parse through the real window, 2026-11-30, with the owner's API key in `.env` (the key was not read or printed) | [verified] A made-up one-page hotel folio PDF (two nights at $129.00, occupancy tax $16.77 each night, valet $35.00, wine $14.50, paid with a card ending 1234) was sent with "Parse All Pending". It came back in 8.1 seconds as 6 lines: Lodging, LodgingTax, Lodging, LodgingTax, Valet, Alcohol, each on the right date with the right amount in whole cents, summing to the folio's 34104. The payment line was left out. Merchant "Test Inn & Suites", receipt date 2026-01-14, type Lodging, card ending 1234, confidence High. The card was reported as Unknown, as the prompt asks when a receipt shows only a card brand, so the lines took the trip's default, GTCC. The receipt moved to Needs Review and the editor showed the lines beside the PDF. One test file only; not a real receipt, a photo, or a rental car agreement. |
| 38 | The two fixes from the automated security review of P0 #2 (commit `53edb0c`), 2026-11-30 | [verified] `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` exit 0 with 21 tests; `npm run lint`, `npm test` (35 tests) and `npm run build` exit 0. `receipt_file` now refuses any file in `raw/` that is not a receipt type, so "Open in System Viewer" cannot be made to run a program file: the path test now refuses 15 paths, including a `.exe` and a `.txt` that exist in `raw/`. Receipt files are read through `read_capped`, which never loads more than 20 MB into memory, for parsing and for the viewer; a test reads a 10-byte file with limits of 10 and 9. Neither fix was exercised in the real window. |
| 39 | The content security policy in a built copy of the app (`npm run tauri build -- --debug --no-bundle`, exit 0), branch `fix/content-security-policy`, 2026-12-01, Windows 10, driven by a script over WebView2 remote debugging | [verified] The policy is active: a script injected into the page did not run, and a request to another website was blocked by `connect-src`. Under it the app still worked: backend calls succeeded, the folder watcher registered two files and the window updated, a PNG receipt drew at its real size, "Rotate 90°" applied, and a PDF receipt showed in its embedded frame (looked at in a screenshot). The only policy messages in the console were the two probes. This is also the first time a non-dev build of the app was run. |
| 40 | The same script against `npm run tauri dev` with the policy in the config | [verified] Dev mode still works exactly as before (same backend calls, watcher, photo, rotate and PDF). The policy is not enforced there: the injected script ran. In dev mode the page comes from the Vite dev server, which Tauri does not add the policy to. |

## Asserted

- [asserted] **Photos are sent correctly.** Row 37 proved the live API accepts the request for a PDF. A picture goes as an `image` block built the same way, but none has been sent live.
- [asserted] **Fonts fall back cleanly.** Inter and JetBrains Mono are not bundled. On a machine without them the app uses the system UI and monospace fonts; the look on such a machine has not been compared with the Stitch screens.
- [asserted] **Node 24.2 is the minimum for the bundler.** It uses `import.meta.main`. Only Node 26.13.0 was actually run.

## Never Tested

- `npm run tauri build` as a release with an installer. Row 39 built a debug copy without one; nothing has been installed.
- The second machine: clone, install, build, run.
- macOS and Linux.
- The window's 1280 by 800 minimum size, the light theme inside WebView2 (dark was seen in row 18), and switching the OS theme while the app runs.
- Keyboard focus rings, screen readers, and high-DPI displays.
- The bundler on a large repo, and how many real secrets its pattern scan would miss. It knows common key formats, email addresses, and home-folder paths. It cannot recognise a bare name or a machine name.
- A real Google Drive folder. Row 26 used a local disk. Unknown: how long Drive takes to deliver a receipt or a changed `trip.json` (sync latency), whether Drive's virtual drive reports modified times finely enough for the conflict check, how Drive treats the save (a temp file renamed over `trip.json`), and two PCs changing the same trip close together.
- Dragging real files from File Explorer onto the window. The drop handler was tested with a simulated event (row 21) and the Rust command it calls was run for real (row 26), but nobody has dropped a file.
- HEIC files from a phone, very large files, and a trip with hundreds of receipts.
- Real receipts through the live API. Row 37 sent one clean, made-up PDF. Not yet sent: a real multi-page folio, a phone photo, a rental car agreement, a faded or crooked scan. The cost of a parse has not been read from the Anthropic Console.
- "Open in System Viewer" in the real window. It was tested with a stand-in backend only, because the real thing opens another program on the owner's screen.
- A parse interrupted by closing the trip or the app, and a parse that finishes after `trip.json` changed on the other PC.
- The three P0 features that do not exist yet: JTR/FTR engine, `.xlsx` export, receipt bundler.

## Known gaps

- The content security policy (DECISIONS.md, ADR-011) protects built copies of the app only. `npm run tauri dev`, which is how the app is run today, is not covered (row 40).
- The starter template's opener plugin (`tauri-plugin-opener`, `opener:default` permission) is installed and unused.
- `npm run lint` is a type-check only (DECISIONS.md, ADR-005).
- Two design questions are open: the light-mode primary button color and the dark-mode Parsing badge text (`DESIGN.md` section 7).
- The folder picker has no Linux backend: `tauri-plugin-dialog` is added with its default `gtk3` feature off (DECISIONS.md, ADR-009). The app ships on Windows only.
- The folder watcher polls every 2 seconds instead of using the `notify` crate named in the feature brief (DECISIONS.md, ADR-008).
- The conflict check compares modified times only. An outside change in the same clock tick as a local save, or on a disk that keeps 2-second times, would be missed.
- A trip whose `trip.json` cannot be read is left out of the trips list without a message.
- A file drop anywhere on the window is ingested, not only on the dropzone.
- A receipt stays "Parsing" if the trip or the app is closed while Claude is working. "Re-Parse" in the editor recovers it; "Parse All Pending" does not pick it up.
- If `trip.json` changes on the other PC while a parse is running, the answer cannot be saved (sync conflict) and that receipt has to be parsed, and paid for, again.
- No automatic retry when Anthropic is rate-limited or overloaded; the owner presses "Retry Parse".
- The `.env` file is found by looking upward from the working folder, which suits `npm run tauri dev`. An installed build has no agreed place for the key yet.
- A `.heic` photo can be ingested but not previewed or sent to Claude; it has to be converted or entered by hand.
- Files over 20 MB are refused before sending. Anthropic's own limits on the size of a single picture are not checked locally; the API's error is shown instead.
- The editor shows a line's total as base plus tax while typing; Rust recomputes the stored total on save. A receipt line whose printed total differs from base plus tax gets a note, not a separate total field.
- The line-item table is cramped in the right-hand pane and scrolls sideways (left for the Phase 5.5 pass).
- The New Trip form's backdrop is the browser default; `DESIGN.md` has no overlay token.
- No test recomputes contrast; a later color change could drop below 4.5:1 without failing the build.
