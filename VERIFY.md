# Verification Register

Every claim about this project carries one of two tags:

- **[verified]**: the command was run and its output was read. The date and environment are recorded.
- **[asserted]**: read, inferred, or expected. Nobody has proven it by running something.

A claim moves from asserted to verified only when someone runs the check and records the result here. Anything in "Never Tested" is unknown, not assumed fine.

## Verified

Environment for every row: Windows 10, Node 26.13.0, npm 11.20.0, rustc and cargo 1.98.1, on 2026-11-29, against the uncommitted Phase 4 working tree.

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
| 14 | Contrast of the `DESIGN.md` color pairs | [verified] Computed with the WCAG formula. 20 of 26 pairs pass 4.5:1. The 6 that fail are listed in `DESIGN.md` section 7. |
| 15 | `npm install` | [verified] "found 0 vulnerabilities" across 100 packages. |
| 16 | GitHub Action versions in `ci.yml` | [verified] `actions/checkout` v7, `actions/setup-node` v7, and `Swatinem/rust-cache` v2 were the latest release lines on the GitHub API. |

## Asserted

- [asserted] **CI will be green on GitHub.** The workflow runs the same commands that pass locally, but nothing has been pushed, so it has never run. It also assumes GitHub's Windows runner ships Rust with clippy and rustfmt.
- [asserted] **The desktop window shows "Rust backend ready".** The Rust command is unit-tested and the UI call is tested against a mock, but the real round trip between the window and Rust has not been watched. In a plain browser the line reads "Rust backend not connected", which is correct there.
- [asserted] **The API key cannot reach the frontend.** Vite only exposes variables that start with `VITE_`, and no code reads `ANTHROPIC_API_KEY` yet. There is nothing to test until the Claude client exists.
- [asserted] **Fonts fall back cleanly.** Inter and JetBrains Mono are not bundled. On a machine without them the app uses the system UI and monospace fonts; the look on such a machine has not been compared with the Stitch screens.
- [asserted] **Node 24.2 is the minimum for the bundler.** It uses `import.meta.main`. Only Node 26.13.0 was actually run.

## Never Tested

- `npm run tauri dev`: the real desktop window has not been opened.
- `npm run tauri build`: no installer has been built or installed.
- The GitHub Actions workflow.
- The second machine: clone, install, build, run.
- macOS and Linux.
- The window's 1280 by 800 minimum size, the dark theme inside WebView2, and switching the OS theme while the app runs.
- Keyboard focus rings, screen readers, and high-DPI displays.
- The bundler on a large repo, and how many real secrets its pattern scan would miss. It knows common key formats, email addresses, and home-folder paths. It cannot recognise a bare name or a machine name.
- Every P0 feature, because none exists: folder watcher, Claude API client, JTR/FTR engine, `.xlsx` export, receipt bundler, Google Drive sync.

## Known gaps

- `src-tauri/tauri.conf.json` still has the starter template's `"csp": null` (no Content Security Policy). Set one before the window renders receipt content or anything from the network.
- The starter template's opener plugin (`tauri-plugin-opener`, `opener:default` permission) is installed and unused.
- `npm run lint` is a type-check only (DECISIONS.md, ADR-005).
- Six color pairs miss the 4.5:1 contrast minimum, and two design questions are open (`DESIGN.md` section 7).
