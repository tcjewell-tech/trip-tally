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

## ADR-010: Receipt parsing through the Claude Messages API

- **Status:** Accepted (owner approved the crates and chose the model, 2026-11-30)
- **Decisions:**
  - **Crates.** `reqwest` 0.13 (`default-features = false`, features `json` and `native-tls`) makes the HTTPS call and `base64` 0.23 encodes the file. Both were already in `Cargo.lock` through Tauri. Turning on HTTPS added 13 packages (`hyper-tls`, `native-tls`, `tokio-native-tls`, `schannel`, `rustls-pki-types`, `zeroize`, and seven that only build on macOS or Linux), all MIT or Apache-2.0; nothing was downgraded. `native-tls` was chosen over `rustls` because it uses the TLS built into Windows and adds 13 packages instead of 35. No `.env` crate: `src-tauri/src/extract.rs` reads the one key itself.
  - **Model.** `claude-opus-5-5`, the `MODEL` constant in `extract.rs`. The owner chose it over cheaper models because the amounts feed a voucher.
  - **Request.** One request per receipt to `POST /v1/messages` with API version `2026-10-21`. A PDF goes as a `document` block and a picture as an `image` block, base64 encoded. The shape of the answer is enforced with structured output (`output_config.format`, a JSON schema), because this model rejects forced tool use and sampling settings. `fallbacks: "default"` with the `server-side-fallback-2026-07-01` beta lets Anthropic hand a declined request to another model in the same call.
  - **Key.** `ANTHROPIC_API_KEY` comes from the environment, else from the nearest `.env` at or above the working folder (ADR-003). It is checked before a receipt is touched; without it the command returns `MissingApiKey`.
  - **`trip.json`.** Each receipt gains `merchant`, `receipt_date`, `receipt_type`, `detected_payment_method`, `card_last4`, `overall_confidence`, `default_payment_method`, `line_items` and `extraction_error`, all optional so older files still load. A line item's `total_cents` is always `base_cents + tax_cents`, computed in Rust. Payment methods are now written `GTCC`; the older `Gtcc` is still read.
  - **Files.** The frontend gets receipt bytes only through `read_receipt_bytes`, which refuses any path that is not a file directly inside the open trip's `raw/` folder.
- **Why:** ADR-003 already put Claude calls in Rust. Structured output and whole cents keep a model's answer from becoming a silently wrong number: a total that does not equal base plus tax is flagged on the line, and every parsed receipt lands in Needs Review for the owner to check.
- **Consequences:** Each parse costs money on the owner's Anthropic account. A parse that fails for any reason is stored as `extraction_error` and the receipt can still be entered by hand. The request shape follows Anthropic's reference as of 2026-11 and has not been sent to the live API yet (`VERIFY.md`, Never Tested). Changing the model is a one-line edit, but a model that accepts different request options would need the request changed too.

## ADR-011: Content security policy for the window

- **Status:** Accepted (owner asked for it, 2026-12-01)
- **Decision:** `src-tauri/tauri.conf.json` sets `default-src 'self'`, `connect-src ipc: http://ipc.localhost`, `img-src 'self' blob:` and `frame-src blob:`. No `devCsp` is set.
- **Why:** The window shows receipt files, which come from outside the app. The policy lets the page load only the app's own files, talk only to the Rust backend, and show pictures and PDFs only from blob URLs the viewer made from a receipt. `blob:` is needed because that is how receipt bytes reach the viewer. Inline scripts and any other website are refused.
- **Consequences:** A feature that loads something new in the window (a web font, a remote image, an inline script) will fail silently in a built app until the policy allows it, while still working in dev mode, where the policy is not enforced. Test such a feature in a built copy (`VERIFY.md` row 39 shows how).

## ADR-012: The rules file, what the engine means by each check, and one new `trip.json` field

- **Status:** Provisional. The rule values are the owner's, from the P0 #3 brief (2026-12-02). The readings marked "builder's choice" were made while building and the owner can overturn any of them.
- **Decisions:**
  - **Rules file.** `src-tauri/rules/travel_rules.json` holds one block of values for `JTR` and one for `FTR`: `receipt_threshold_cents`, `receipt_always_required_categories`, `mie_first_last_day_multiplier`, `mie_single_day_multiplier`, `unallowable_categories` and `lodging_over_cap_policy` (`flag` or `off`). Both blocks start with the same values from the brief. The file is built into the app (`include_str!`); there is no per-machine override. Its `about`, `fields` and `source` lines say what each value means, that it may be edited, and that it is personal prep math, not legal or audit authority.
  - **No floats in money.** A multiplier is written `0.75` in the file and turned once into basis points (7,500). A share of a cents amount is rounded to the nearest cent with half a cent rounding up, each reduced day on its own.
  - **No date crate.** Travel days are counted with a short days-from-civil function in `rules_engine.rs`, so no dependency was added.
  - **M&IE.** First and last day at the reduced share, full cap between. A single-day trip uses `mie_single_day_multiplier`, 1.0 as the brief asks, with an Info note. The allowance is shown on its own and is in none of the totals (builder's choice).
  - **Split disbursement.** Every line item is claimed. A line in `unallowable_categories` is non-reimbursable unless it carries an override note. Reimbursable lines are added by their payment method into the GTCC and Personal figures (builder's choice: meal receipts are treated like any other line).
  - **Over Lodging Cap.** Lodging lines (not lodging tax) are added per date on the rate before tax and compared with the trip's Daily Lodging Cap. It is a flag only (builder's choice).
  - **Missing Receipt.** Flagged when a receipt's file is no longer in `raw/` and it has a line in an always-required category, a line at or above the threshold, or lines that add up to the threshold (builder's choice: every expense in the app comes from a receipt file, so this is the only way one can be missing; the brief says "an expense/receipt", so both a single line and the receipt's total are compared). A folder that cannot be read just now is not treated as a missing file.
  - **Override.** `trip.json` line items gain an optional `override_note`. A non-blank note makes an unallowable line reimbursable and leaves an Info note in the report. It is written only from the Compliance Flags panel, through `set_line_override`, which changes that one note and nothing else. The line-item editor never sends a note: a save there keeps the stored one, and drops it when the line's category changes, because the reason was given for the old category.
  - **Nothing derived is stored.** `evaluate_trip_compliance` reads `trip.json`, looks for each receipt file, and returns the report; flags and totals are never written to `trip.json`. `update_trip_setup` saves the Trip Settings form with the same sync conflict check as every other save.
- **Why:** ADR-004 and ADR-007 put the rules in a readable file and the math in pure Rust. Keeping the report out of `trip.json` means two PCs can never disagree about it and a rules change needs no migration.
- **Consequences:** Changing a rule means editing the file and rebuilding. Renaming a field in the rules file or `override_note` later means touching the file, the engine, and every existing `trip.json` that carries a note. The builder's choices above shape the numbers the owner sees; `VERIFY.md` lists each under Known gaps until the owner confirms it.

## ADR-013: Meals under M&IE, three lodging levels, and the missing receipt memo

- **Status:** Accepted (owner's answers, 2026-12-02), except the two readings marked "builder's choice".
- **Decisions:**
  - **Meals.** The rules file gains `covered_by_mie_categories` (`Meal`, `RoomService`). A line in it is left out of the reimbursable total and shown as an Info note, "Covered by M&IE", because the member is paid the flat M&IE rate whatever was spent. "Allow with Note…" claims one for a special circumstance. Room Service is in the list as the builder's choice; the owner named meals.
  - **Lodging levels.** `lodging_cap_tier_2_percent` (200) and `lodging_cap_tier_3_percent` (300) add two flag kinds above the plain "Over Lodging Cap", because the owner says those levels need different approvals. A night gets one flag, the highest it reaches. "Over 200%" is read as more than twice the cap (builder's choice). Percents are whole numbers, so no float is involved.
  - **Missing receipt memo.** Receipts in `trip.json` gain an optional `missing_receipt_memo`. Ticking the box on a "Missing Receipt" flag sets it through `set_missing_receipt_memo` and the flag becomes an Info reminder to write the memo.
  - **Single-day trips** stay at 100%: the app is meant for trips over 24 hours (owner).
- **Why:** These replace three builder's choices in ADR-012 with the owner's rules.
- **Consequences:** A meal paid on the GTCC no longer appears in GTCC Split. The `raw/` folder at the repo root now holds the owner's copies of the JTR and FTR for checking citations; git ignores everything in it but its README.

## ADR-014: Per diem rates from the GSA Per Diem API

- **Status:** Accepted (owner asked for automatic rates and created the key, 2026-12-02).
- **Decision:** "Look Up Rates" in the trip form sends a ZIP code and the trip's fiscal year to `https://api.gsa.gov/travel/perdiem/v2/rates/zip/{zip}/year/{year}` from Rust (`src-tauri/src/per_diem.rs`) and fills the two caps, which the owner can still type over. The key is `GSA_API_KEY` in the same local `.env` file as the Anthropic key, read only by Rust and sent in the `x-api-key` header. No crate was added. Only the ZIP code and the fiscal year leave the machine.
- **Why:** Typing caps by hand is the easiest place to get a trip wrong. GSA's API is the official source for the lower 48 states and DC, and it is free.
- **Consequences:** A second network service and a second key. Alaska, Hawaii, territories and foreign rates stay manual: they are DoD's and the State Department's, and no official API was found for them. A trip keeps one lodging cap, so a rate that changes mid-trip is noted, not modeled. This feature is outside the five P0s in the spec.

## ADR-015: DTS spreadsheet export with `rust_xlsxwriter`

- **Status:** Accepted (owner approved the crate and the feature brief on 2026-12-02), except the choices marked "builder's choice".
- **Decisions:**
  - **Crate.** `rust_xlsxwriter` 0.105 (MIT or Apache-2.0) writes the `.xlsx` file. It is the only new direct dependency. It adds eight crates to `Cargo.lock`: itself, `zip`, `zopfli`, `typed-path`, `constant_time_eq`, `zeroize_derive`, `cfg_aliases`, and `nix`, which is listed for macOS and BSD and not compiled on Windows. None uses the network or needs an account. The CSV file is written by hand, with no crate.
  - **Shape.** `src-tauri/src/export.rs`. `build` is pure: the trip and the rules engine's report in, two sheets of plain rows out. `to_csv` and `to_xlsx` turn rows into bytes, and `save` is the only part that touches the disk. Nothing derived is written to `trip.json`.
  - **No second pass over the rules.** The engine's report gains `lines`: one answer per line item, in the trip's own order, holding the line's reimbursable amount and the message of every flag about that line, its receipt, or its lodging night. It stays in Rust and is not sent to the window. The export reads it by position, so it never applies a rule, never matches a flag to a line by id (ids in a hand-edited `trip.json` can repeat), and cannot disagree with the engine's totals. A test holds the column's sum to the engine's total. The first build matched flags to lines by id and put a several-charge night's note on the wrong rows; the review of 2026-12-02 caught it (`VERIFY.md` row 57).
  - **Values, not formulas.** Money goes from whole cents to a number shown as `$#,##0.00` in the workbook and to two-decimal text in the CSV. Text is always written as text. In the CSV, text that starts with `=`, `+`, `-` or `@` gets a leading apostrophe, because Excel would run it and the text comes off receipts. The CSV starts with a UTF-8 byte-order mark so Excel reads accented names correctly.
  - **A row for every receipt.** A receipt with no line items gets one row that says so; otherwise an unparsed receipt would vanish from the sheet.
  - **Where the files go.** `<trip>/exports/<trip name>_DTS_Export_<YYYY-MM-DD>.xlsx` and `.csv`. A second export on the same day replaces the first. `output_path` names a folder, not a file, because "Both" writes two files (builder's choice). A folder inside the trip's `raw/` is refused. Before anything is written, every file that would be replaced is tried; if one is open in another program the export stops with a message and no file changes. Each file is then written through a temp file and renamed into place.
  - **The date comes from the window** (builder's choice). `export_trip_spreadsheet` takes `export_date`, today on this PC. Rust's standard library only knows the date in UTC, which on a US evening is already tomorrow, and a date crate would be one more dependency. Rust accepts nothing but `YYYY-MM-DD` there.
  - **"Open Exports Folder"** opens the folder the last export wrote to, which Rust remembers. The command takes no path from the window.
  - **"DTS Category"** holds TripTally's own category names (builder's choice). DTS's own list of expense types was not in hand, and guessing one would break the Stop & Ask rule.
- **Why:** The owner types the voucher into DTS by hand; a sheet with one row per expense, the engine's notes beside it, and the split totals is what he reads from. Keeping `build` pure lets every cell be tested without a file, and reading the engine's answers keeps the sheet from ever disagreeing with the Trip Dashboard.
- **Consequences:** Renaming or reordering a column later breaks anything that reads the CSV. Exports sit inside the trip folder, so Google Drive syncs them with the trip. `.gitignore` already keeps `*.xlsx` out of the repo; a `.csv` is not ignored, and no export belongs in the repo. If DTS's expense type names are wanted in the sheet, that mapping has to come from the owner.

## ADR-016: Receipt bundle in `dts-upload/`

- **Status:** Accepted (owner's feature brief, 2026-12-02), except the choices marked "builder's choice".
- **Decisions:**
  - **Shape.** `src-tauri/src/bundle.rs`, no new crate. `upload_stem` and `plan` are pure: a receipt in, its name out; the trip and the rules engine's report in, the list of copies and warnings out. `write` is the only part that touches the disk. Nothing is written to `trip.json`.
  - **The name.** `<YYYY-MM-DD>_<Category>_<Merchant>_<Amount>.<ext>`, from the brief, for example `2026-11-14_Lodging_Courtyard_Marriott_189.50.pdf`. Missing parts read `UNDATED`, `Uncategorized`, `Unknown_Merchant` and `0.00`. The extension is the stored file's, in lowercase. The amount is the sum of the receipt's line totals, tax included.
  - **Date and category** (builder's choice). The date is the receipt's date, or else its earliest line item's date. The category is that of the largest line item, and the type the parse read only when there are no line items. The brief says "primary receipt type"; that field is not shown or editable in the window, while line categories are what the owner verifies, so a wrong parse could otherwise never be corrected in the name.
  - **Safe names** (builder's choice, stricter than the brief's nine characters). Only letters, digits and hyphens are kept; an apostrophe is dropped; any run of anything else becomes one underscore. Accented letters stay. The merchant is cut at 60 characters and 150 bytes, so a name stays under 255 bytes. Only a real `YYYY-MM-DD` date and a letters-and-digits extension get through, so nothing from a hand-edited `trip.json` can put a path into a name.
  - **Add only.** The bundler never renames, replaces or deletes a file, in `raw/` or in `dts-upload/`. A name is reserved with create-new. When a name is taken by another receipt of the same bundle, or by a different file already in the folder, the copy gets `_2`, `_3` before the extension. Names are compared without case, as Windows does.
  - **Building again makes no second copies** (builder's choice). A file already in the folder under the wanted name with the same bytes as the receipt is used as it is. Without this, every press of the button would double the folder. The cost: a copy made before a receipt was edited stays under its old name. It is not deleted; the report lists it under "Already in the Folder" so the owner can remove it.
  - **Whole files only.** Each copy is written under `<name>.tmp`, then the name is reserved and the temp file renamed over the empty file just made. A copy that stops part way leaves nothing under a receipt's name.
  - **A real folder only.** If `<trip>/dts-upload` is a link or a junction, the bundle is refused: the copies would land somewhere else, `raw/` included.
  - **Which receipts.** Verified ones by default; "Include Unverified Receipts" adds the rest. A receipt whose file is gone, or whose path is not a receipt-type file directly inside `raw/` (the same `receipt_file` guard the viewer uses), is skipped and listed. A file that cannot be read stops the bundle with a message that says how many receipts were bundled before it.
  - **Warnings come from the engine.** The report lists each receipt that is not Verified and each open Flag or Warning the engine tied to a receipt, by receipt id as the engine itself does. Info notes are left out. The bundler applies no rule.
  - **Commands.** `build_receipt_bundle(trip_path, include_unverified)` reads the saved trip. `open_bundle_folder(trip_path)` opens `<trip>/dts-upload` and nothing else; the window names the trip, never the folder.
  - **One window** (builder's choice). "Build Receipt Bundle" in the top bar opens the same "Export & Bundle" window as "Export DTS Sheet", so the pre-flight check is seen before any file is copied. The exported spreadsheet is not put in the bundle, and no `.zip` is made: the brief asks for neither.
- **Why:** DTS takes receipts one file at a time. A folder of copies named by date, kind, merchant and amount can be matched to voucher lines without opening each file, and the originals in `raw/` stay exactly as they were ingested.
- **Consequences:** Changing the naming pattern later leaves earlier copies under the old names. The bundle sits inside the trip folder, so Google Drive syncs it to the other PC. `.gitignore` already keeps receipt formats out of the repo. Whether DTS accepts accented letters or names this long has not been checked; if it does not, the rule in `token` is the one place to tighten.

## ADR-017: The "File Copy" look replaces "Ledger Precision"

- **Status:** Accepted for the look (the owner picked it from four sketches on 2026-12-03), except the choices marked "builder's choice". The exact values are in `DESIGN.md`; the owner approved them as built on 2026-12-03, the 28px large stamp included.
- **Decisions:**
  - **The look.** The Phase 5.5 glow-up pass replaced the first design system, "Ledger Precision" from the Stitch handoff, with "File Copy": a carbon-ink header band, manila for what is in a folder (the Receipt Queue, and the Trips list on Trips Home), white work areas on a steel-gray desk, GTCC Split on canary and Personal Split on pink, and statuses drawn as rubber stamps. The owner asked for new looks, not polish of the old one, and chose from four sketches of the Trip Dashboard shown in light and dark.
  - **`DESIGN.md` was rewritten, not amended.** Every value in its sections 1 to 5 changed. The color table went from 15 tokens to 22 (`band`, `bandText`, `bandTextMuted`, `manila`, `copyCanary`, `copyPink` and `overlay` are new; the special Parsing badge tokens are gone). `src/theme/tokens.css` and `src/App.css` were rewritten to match. The old file's history is kept in `DESIGN.md` section 7.
  - **Fonts that are really there.** Franklin Gothic Medium, Consolas and Segoe UI, all shipped with Windows 10 and 11. The old system named Inter and JetBrains Mono, which were neither installed nor bundled, so the app never looked like its design. No font file and no dependency was added.
  - **A status is an outlined stamp** (builder's choice inside the look). The outline alone says which status: double for Verified, dashed for Needs Review, dotted for Pending, heavy for Unallowable. The glyph and the words stay, so color is a third signal, never the only one.
  - **Buttons stay in view.** A window is a title, a scrolling body and a pinned row of buttons; the Line Items pane is a scrolling body over pinned actions. A result that lands below the fold is scrolled into view.
  - **A line item takes two rows** (builder's choice): Date, Description, Total; then DTS Category, Base, Tax, Card. One row could not show every value at the 1280-pixel minimum window without scrolling sideways.
  - **Three departures from the chosen sketch** (builder's choice): the large status stamp sits in the Receipt Viewer's header and never on the receipt; dropdowns are set in Segoe UI, not Consolas, so their choices fit; statuses keep their text glyphs (✓ ⚠ ✕) instead of drawn icons, because the tests and the screen-reader wording rely on them.
  - **Contrast is a test.** `src/theme/tokens.test.ts` reads the color table in `DESIGN.md` and fails the build when a listed text color falls under 4.5:1 on a listed ground, in light or dark.
  - **The two open design questions are closed.** The dark-mode Parsing badge keeps readable text (the owner's answer), which the new Parsing stamp does by itself. The light-mode primary button question lapsed with the blue it was about: the primary button is the ink color.
  - **How the look was found.** With the Impeccable design skill, at the owner's request. `PRODUCT.md` holds the product context it asked for (who uses TripTally, where, and what it must never do), and `.impeccable/surfaces/src-tripdashboard-tsx.md` holds the direction and its reasons.
- **Why:** The five P0 features were built with polish held back on purpose (`CLAUDE.md`, UI guardrail). The first system was a generic dashboard look; File Copy takes its type, colors and one signature move (the stamp) from the paperwork the app prepares, while layout and controls stay standard, because this is a tool for finishing a voucher, not a showpiece.
- **Consequences:** Going back to the old look means restoring `DESIGN.md`, `src/theme/tokens.css` and `src/App.css` from before this branch; the markup changes (the window frame, the two-row table, the split bar, the viewer header) do not depend on the palette and would stay. A PC without the three fonts falls back to Segoe UI, Cascadia Mono or the system fonts; only Windows is supported (ADR-009). A new color, size or font still goes into `DESIGN.md` first with the owner's approval.

## ADR-018: Lodging caps by month in `trip.json`

- **Status:** Accepted (the owner chose per-month caps over a warning-only option on 2026-12-04), except the choices marked "builder's choice".
- **Decisions:**
  - **The field.** `trip.json` gains `lodging_caps_by_month`: a daily lodging cap in whole cents for each month of the trip, keyed `YYYY-MM`, for a trip whose GSA rate changes on the way (a new month, or a new fiscal year on October 1). `lodging_cap_cents` stays and is the trip's own cap.
  - **By month, not by night** (builder's choice). GSA publishes lodging rates by month within a fiscal year, so a month is the finest step a rate takes. A handful of numbers can be read and typed over; one per night could not.
  - **None, or one for every month** (builder's choice). Rust saves monthly caps only when every month from the trip's start to its end has one. It drops a cap for a month the trip does not touch, and refuses a save that leaves a trip month without one, naming the month. So a month of the trip never falls back to the trip's own cap unseen.
  - **Older files are untouched.** The field is left out of the file when it is empty, so a trip with one cap is written as before, and a `trip.json` from before this change loads as a trip with one cap.
  - **The check.** The rules engine holds each lodging night to the cap of the month its date falls in, and to `lodging_cap_cents` when the charge has no date or its month has no cap (a night dated outside the trip). The 200% and 300% levels use that same night's cap. Each flag names the cap it used and, for a monthly one, the month. The engine stays pure.
  - **The lookup.** "Look Up Rates" asks GSA once for each fiscal year the trip touches, 24 months at most, and returns a rate for every month. Only the request for the year the trip starts in can fail the lookup. A later year that is not published yet, or cannot be reached, leaves its months without a rate; the form names those months and leaves them empty for the owner to type, and will not save while one is blank: no rate is guessed.
  - **The form.** When the rate varies, New Trip and Trip Settings show "Lodging Cap by Month" with one field per month, and "Use One Cap" goes back to a single cap. Monthly caps come from a lookup or from a trip that already has them; there is no button to add them by hand (builder's choice, see Consequences).
  - **M&IE keeps one cap.** A trip across October 1 can have two M&IE rates. The form says so when GSA's two answers differ; the allowance is still the trip's days times one Daily M&IE Cap (ADR-012).
  - **The export** lists the monthly caps in one row, "Lodging Cap by Month", under "Daily Lodging Cap" on the summary sheet.
- **Why:** With one cap, a night in a dearer month was flagged as over the cap when it was not, and a night in a cheaper month passed when it should have been flagged. The owner reads these flags before typing the voucher into DTS.
- **Consequences:** Both PCs must run a version that knows the field: an older copy of the app reads the trip but drops the monthly caps the next time it saves it. Changing a trip's dates into a new month needs a new lookup (the ZIP code is not saved with the trip) or "Use One Cap". A trip outside GSA's coverage (Alaska, Hawaii, territories, foreign) can only be given monthly caps by editing `trip.json` by hand. Going back to one cap per trip means removing the field and the per-night choice of cap in `rules_engine.rs`; files that hold the field would still load, because unknown fields are ignored.

## ADR-019: A finished parse is kept, not merged, when the trip changed outside

- **Status:** Builder's choice on 2026-12-04, made against the letter of the audit brief; for the owner to confirm.
- **Decision:** When `trip.json` was changed outside the app while Claude was reading a receipt, the reading is not written onto the changed file. The sync conflict is raised as for any other save, the owner chooses "Reload Latest" or "Keep Mine & Save Backup", and the reading waits in memory (`Parses.kept` in `src-tauri/src/lib.rs`): the next parse of that receipt uses it without calling Claude. One exception: when the outside file says exactly what this app last saved (same contents, new time stamp), the reading is saved at once (`trip::save_parse`). The same holds without any outside change: a reading is not written over a receipt that was edited or verified while Claude was reading it; it is kept, and "Re-Parse" uses it. Running parses are tracked in memory as well, which is how a receipt left as Parsing by a closed app is told from one being read now.
- **Why:** The audit brief asked for the reading to be written onto the latest file whenever that one receipt was untouched. An independent review of that first version (model: Opus) showed it acts as an unasked "Reload Latest": the outside file can be older than this PC's own last saves, which would then be gone with no backup and no banner. ADR-008's rule is that nothing is overwritten unless the owner chooses. Keeping the reading costs one more click and no second charge.
- **Consequences:** The kept reading is lost if TripTally is closed before that receipt is parsed again; the next parse is then paid for. Nothing about a kept reading or a running parse is in `trip.json`. A receipt the other PC is parsing right now looks the same on this PC as one left behind by a closed app, because `trip.json` does not say which PC marked it; the recovery banner says so in words.
