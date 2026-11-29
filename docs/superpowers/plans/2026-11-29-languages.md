# Languages (Türkçe, English, Deutsch) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Laklak fully usable in Turkish, English and German, with a language system that takes a fourth language as one new file.

**Architecture:** All text lives in `locales/{en,tr,de}.json` at the workspace root. The Leptos app compiles them with leptos_i18n (`t!` macros). A tiny shared lookup in `laklak-proto` reads the same files at runtime for the few places that need dynamic keys: server error codes in the app, and e-mails, starter space names and Daily Word posts on the server. The server sends error codes and the app translates them.

**Tech Stack:** Rust, Leptos 0.8 CSR (WASM), leptos_i18n 0.6.4 (`csr`, `plurals`, no default features), axum + sqlx/SQLite, Tauri 2.

**Spec:** `docs/superpowers/specs/2026-11-29-languages-design.md`

## Global Constraints

- Start only after tracks A, B, C and Milestone 0 (`m0-quick-fixes`) are merged into main. Rebase `i18n` onto that main first (Task 0). Don't merge into main or push without the user.
- Locales: `en` (default/reference), `tr`, `de`. Picker order and labels: "Device language" (translated), "Türkçe", "English", "Deutsch (beta)".
- Turkish: casual **sen**, gamer register, close to Discord's Turkish. German: **du**, same register. Product names stay: Laklak, Daily Word.
- `Settings.lang`: `""` = follow device, else `"tr"|"en"|"de"`. `Settings.ui_lang`: the language actually shown (hidden).
- Pre-sign-in storage key: `laklak.lang`.
- Server language for a user = `lang` if set, else `ui_lang`, else the request's `lang`, else `en`.
- No sentence is glued together from fragments. Use whole patterns with `{{ var }}` placeholders.
- Never translate user-written content (messages, names, bios). Messages already sent stay as written.
- Turkish casing: upper-casing visible text in `tr` maps i→İ, ı→I. Search and filters treat i/ı/İ/I as one letter, in every language.
- The Language picker look comes from the design canvas (https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr), approved by the user before Task 3 builds it.
- WASM: gzipped app size may grow ≤ ~10% over the Task 0 baseline. Beyond that, stop and tell the user.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- CI command (must stay green): `cargo test --locked -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`.

## Glossary (use consistently; the team corrects Turkish in the app)

| English | Türkçe | Deutsch |
|---|---|---|
| space | alan | Space |
| server (a Laklak instance) | sunucu | Server |
| channel / text channel / voice channel | kanal / yazı kanalı / ses kanalı | Kanal / Textkanal / Sprachkanal |
| category | kategori | Kategorie |
| message / reply / pin | mesaj / yanıtla / sabitle | Nachricht / antworten / anheften |
| mention | bahsetme | Erwähnung |
| stream / go live / watch | yayın / yayına geç / izle | Stream / live gehen / ansehen |
| mute / deafen | sustur / sağırlaştır | stummschalten / taub schalten |
| online / idle / do not disturb / invisible | çevrimiçi / boşta / rahatsız etmeyin / görünmez | online / abwesend / nicht stören / unsichtbar |
| friend / block / report | arkadaş / engelle / bildir | Freund / blockieren / melden |
| settings / sign in / sign out | ayarlar / giriş yap / çıkış yap | Einstellungen / anmelden / abmelden |
| invite | davet | Einladung |

## Review Focus

1. Device language strings like `tr-TR`, `TR`, `de-AT`, `fr-FR` or none at all → tr, tr, de, en, en (Task 2 test `resolve_lang_cases`).
2. Turkish casing: "istanbul" upper-cased in `tr` → "İSTANBUL", in `en` → "ISTANBUL"; typing "kirmizi" finds "KIRMIZI" and "kırmızı" (Task 2 `fold_turkish`, `upper_turkish`; Task 8 server search test).
3. Newer server or older app: an unknown error code shows the server's English text, never a raw key or a blank toast (Task 6 `unknown_code_falls_back`).
4. A key or a `{{ placeholder }}` present in en.json but missing or misspelt in tr/de → test failure, not a half-English screen at runtime (Task 1 `locales_same_keys`, `locales_same_placeholders`).
5. Language chosen on the login screen, then sign-in on an account whose synced `lang` differs → the synced choice wins and is mirrored to `laklak.lang`. With `lang == ""` the device or login choice stays (Task 2 `effective_lang_cases`).

---

### Task 0: Prerequisites (no code)

- [ ] **Step 1:** Confirm with the main session or the user that tracks A/B/C and `m0-quick-fixes` are merged into `main`. If they aren't, stop and wait.
- [ ] **Step 2:** `git -C W:/Projects/laklak-i18n rebase main`. Expected: only the spec and plan commits replay, with no conflicts.
- [ ] **Step 3:** Baseline WASM size: `cd crates/app && trunk build --release`, then record `gzip -c dist/*_bg.wasm | wc -c` in the plan's commit message, or as a note at the bottom of this file.
- [ ] **Step 4:** Draw the Language picker (Settings row with four choices, plus a compact login-screen switch) on the design canvas. Ask the user to approve it. Task 3 waits for that approval. Tasks 1, 2 and 4–8 don't.

### Task 1: Locale files and shared lookup

**Files:**
- Create: `locales/en.json`, `locales/tr.json`, `locales/de.json` (start with the `lang.*` keys: `lang.device`, `lang.tr` = "Türkçe", `lang.en` = "English", `lang.de` = "Deutsch (beta)", identical in all three files except `lang.device`)
- Create: `crates/proto/src/i18n.rs`; Modify: `crates/proto/src/lib.rs` (`pub mod i18n;`)

**Interfaces:**
- Produces: `laklak_proto::i18n::LANGS: [&str; 3] = ["tr", "en", "de"]` (picker order)
- Produces: `laklak_proto::i18n::text(lang: &str, key: &str, args: &[(&str, &str)]) -> Option<String>`. Dotted key into the nested JSON. Unknown `lang` → `en`. A key missing in `lang` → the `en` value. Fills each `{{ name }}` (spaces optional) from `args`. Returns `None` only if `en` lacks the key.
- Produces: `laklak_proto::i18n::normalize(lang: &str) -> &'static str`: prefix match on lowercase `tr`/`de`/`en`, else `"en"`.
- Files embedded with `include_str!("../../../locales/xx.json")`, parsed once (`std::sync::OnceLock<serde_json::Value>` per locale).

- [ ] **Step 1: Write failing tests** in `i18n.rs`:
  - `text_basic`: `text("tr", "lang.tr", &[]) == Some("Türkçe")`
  - `text_args`: with a test-only key, or by checking substitution on a literal through an internal `fill(pattern, args)` fn: `fill("{{ n }} yeni mesaj", &[("n","3")]) == "3 yeni mesaj"`
  - `text_fallbacks`: unknown lang `"fr"` → English value; unknown key → `None`
  - `normalize_cases`: `"tr-TR"→"tr"`, `"TR"→"tr"`, `"de-AT"→"de"`, `"fr"→"en"`, `""→"en"`
  - `locales_same_keys`: the flattened key sets of en, tr and de are equal. On failure it lists the keys missing per file.
  - `locales_same_placeholders`: for every key, the set of `{{ x }}` names is equal across the three files
- [ ] **Step 2:** `cargo test -p laklak-proto i18n`. Expected: FAIL (module missing).
- [ ] **Step 3:** Implement `text`, `fill`, `normalize`, `LANGS` and the flatten helper used by the tests. leptos_i18n plural keys (`foo_one`, `foo_other`) are ordinary keys to this lookup.
- [ ] **Step 4:** `cargo test -p laklak-proto`. Expected: PASS.
- [ ] **Step 5:** Commit "Locale files and shared text lookup".

### Task 2: leptos_i18n in the app; language choice; casing helpers

**Files:**
- Modify: `crates/app/Cargo.toml`: `leptos_i18n = { version = "0.6.4", default-features = false, features = ["csr", "plurals", "icu_compiled_data"] }`; `[package.metadata.leptos-i18n] default = "en"`, `locales = ["en", "tr", "de"]`, `locales-dir = "../../locales"`
- Create: `crates/app/src/i18n.rs` (`leptos_i18n::load_locales!();` plus helpers below); Modify: `crates/app/src/main.rs` (`mod i18n;`)
- Modify: `crates/app/src/store.rs:25` `Settings`: add `pub lang: String`, `pub ui_lang: String` (documented; `#[serde(default)]` already on the struct)
- Modify: the root component (`crates/app/src/ui/mod.rs`): wrap it in `I18nContextProvider` with `enable_cookie=false`. `set_lang_attr_on_html` stays on (default).

**Interfaces:**
- Produces: `crate::i18n::{use_i18n, t, t_string, Locale}` (leptos_i18n generated)
- Produces: `fn resolve_lang(stored: Option<&str>, navigator: &[String]) -> &'static str`: stored value if it normalizes to a known lang and is non-empty, else the first navigator entry whose prefix is tr/de/en, else `"en"`
- Produces: `fn effective_lang(settings_lang: &str, local: &str) -> &'static str`: non-empty settings lang wins, else `local`
- Produces: `fn set_lang(code: &'static str)`: sets the i18n locale, writes `laklak.lang`, and updates `Settings.ui_lang` (a synced save only if it changed). Called at startup, on sign-in (settings loaded) and from the picker.
- Produces: `fn upper(s: &str, lang: &str) -> String`: `tr` maps i→İ and ı→I, then `to_uppercase`
- Produces: `fn fold(s: &str) -> String`: lowercase, with İ/I/ı all mapped to `i`. Use it for every client-side filter.

- [ ] **Step 1: Write failing tests** in `i18n.rs`:
  - `resolve_lang_cases`: `(None, ["tr-TR"])→"tr"`, `(None, ["fr-FR","de-AT"])→"de"`, `(None, [])→"en"`, `(Some("de"), ["tr"])→"de"`, `(Some(""), ["tr"])→"tr"`
  - `effective_lang_cases`: `("de","tr")→"de"`, `("","tr")→"tr"`
  - `upper_turkish`: `upper("istanbul ılık","tr")=="İSTANBUL ILIK"`, `upper("istanbul","en")=="ISTANBUL"`
  - `fold_turkish`: `fold("KIRMIZI")==fold("kırmızı")`, `fold("İstanbul")=="istanbul"`, `fold("ISTANBUL")=="istanbul"`
- [ ] **Step 2:** `cargo test -p laklak-app i18n`. Expected: FAIL.
- [ ] **Step 3:** Implement. Startup reads `laklak.lang` and `navigator.languages` → `set_lang`. When synced settings arrive → `set_lang(effective_lang(&settings.lang, current))`.
- [ ] **Step 4:** Replace every `to_uppercase` on visible text (`settings.rs:1083`, `:1671`, `sidebar.rs:251`, `util.rs:128` `initials`) with `upper(…, current lang)`. Replace every filter `to_lowercase` (composer.rs, modals.rs, settings.rs, members.rs, emoji.rs, presets.rs; find them with `grep -n to_lowercase crates/app/src`) with `fold`. Leave non-visible uses (ids, URLs, hex) alone.
- [ ] **Step 5:** `cargo test -p laklak-app` and `cd crates/app && trunk build --release`. Expected: PASS, build OK. Record the gzipped WASM size against the baseline.
- [ ] **Step 6:** Commit "leptos_i18n, language choice, Turkish-aware casing".

### Task 3: Language picker, login switch, tray labels

Needs Task 0 Step 4 approval.

**Files:**
- Modify: `crates/app/src/ui/settings.rs` (Language row, placed where the canvas shows it), `crates/app/src/ui/login.rs` (compact switch), `style.css` as needed
- Modify: `crates/desktop/src/lib.rs`: new `#[tauri::command] fn set_tray_labels(app: AppHandle, open: String, quit: String, unread: String)`. It renames the two menu items and keeps `unread` (a pattern with `{{ count }}`) for the tooltip at `:101`. Register it in the invoke handler.
- Modify: `crates/app/src/desktop.rs`: call `set_tray_labels` from `set_lang` when running in Tauri

**Interfaces:**
- Consumes: `set_lang`, `LANGS`, keys `lang.*`
- Produces: keys `tray.open`, `tray.quit`, `tray.unread` (en: "Open Laklak", "Quit Laklak", plus the current tooltip wording)

- [ ] **Step 1:** Build the picker exactly as the approved canvas shows it. Choosing "Device language" stores `lang = ""`.
- [ ] **Step 2:** `cargo test -p laklak-app -p laklak-desktop` (or `cargo check -p laklak-desktop` if it has no tests) and `trunk build --release`. Expected: PASS.
- [ ] **Step 3:** Manual check in the browser pane (`trunk serve`): switch to Türkçe and the visible picker label, `<html lang="tr">`, and `laklak.lang` all update without a reload. Reloading keeps the choice. Signing in with another device's synced `lang` overrides it.
- [ ] **Step 4:** Commit "Language picker, login switch, translated tray".

### Task 4: Dates, numbers, plurals

**Files:**
- Modify: `crates/app/src/util.rs:57-100` (`MONTHS`, `timestamp`, `long_time`, `day_label`, `file_size`), `crates/app/src/ui/chat.rs:729` (relative time), the ~17 `== 1` plural sites (`grep -n "== 1 {" crates/app/src`)

**Interfaces:**
- Produces keys: `date.month.0`…`date.month.11`, `date.weekday.0`…`date.weekday.6` (0 = Sunday), `date.today_at`, `date.yesterday_at` (`{{ time }}`), `date.long` (`{{ weekday }} {{ day }} {{ month }} {{ year }} {{ time }}`), `date.day` (`{{ day }} {{ month }} {{ year }}`), `date.short` (`{{ dd }}.{{ mm }}.{{ yyyy }} {{ time }}` in tr/de, `{{ dd }}/{{ mm }}/{{ yyyy }} {{ time }}` in en), `num.decimal` ("." en, "," tr/de), relative-time and other counts as `_one`/`_other` plural keys
- Produces: pure `fn fmt_day(lang: &str, day: u32, month0: u32, year: u32) -> String`, `fn fmt_size(lang: &str, bytes: u64) -> String` in `util.rs`. They use `laklak_proto::i18n::text`, so native tests work without a Leptos context. The `js_sys::Date` wrappers call them with the current lang.

- [ ] **Step 1: Failing tests** in `util.rs`: `fmt_day("tr",20,10,2026)=="20 Kasım 2026"`, `fmt_day("de",20,10,2026)=="20. November 2026"` (if de's `date.day` includes the dot), `fmt_size("tr",1536)=="1,5 KB"`, `fmt_size("en",1536)=="1.5 KB"`, `fmt_size("de",500)=="500 B"`.
- [ ] **Step 2:** `cargo test -p laklak-app util`. Expected: FAIL.
- [ ] **Step 3:** Implement. Turkish month names: Ocak Şubat Mart Nisan Mayıs Haziran Temmuz Ağustos Eylül Ekim Kasım Aralık. Days: Pazar Pazartesi Salı Çarşamba Perşembe Cuma Cumartesi. "Bugün {{ time }}", "Dün {{ time }}". German: "Heute um {{ time }}", "Gestern um {{ time }}".
- [ ] **Step 4:** `cargo test -p laklak-app`. Expected: PASS.
- [ ] **Step 5:** Commit "Dates, sizes and plurals per language".

### Task 5: Server error codes

**Files:**
- Modify: `crates/server/src/lib.rs:322-384` (`ApiErr`, helpers, `IntoResponse`), every call site in `crates/server/src/*.rs` (~150: auth 38, spaces 65, messages 23, moderation 10, db 8, nextcloud 8, voice 7, totp 6, games 5, lib 5)
- Modify: `crates/proto/src/lib.rs:1194` `ApiError`: add `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub args: BTreeMap<String, String>`
- Modify: `locales/*.json`: `error.<code>` for every code, in all three languages
- Test: `crates/server/tests/api.rs` (or a unit test in `lib.rs`)

**Interfaces:**
- Produces: `ApiErr.code: &'static str` (required, no longer `Option`), `ApiErr.args: Vec<(&'static str, String)>`
- Produces helpers: `bad(code: &'static str, msg: impl Into<String>)`, `forbidden(code, msg)`, `conflict(code, msg)`, `not_found(code: &'static str, what: &str)`, `internal(e)` (code `"internal"`), plus `ApiErr::arg(self, name: &'static str, value: impl ToString) -> ApiErr`. Existing codes keep their names (`totp_required`, `totp_wrong`, `email_code_sent`, and any others already in use).
- Message parts with variables (limits, names) → `args`, never baked into the code.

- [ ] **Step 1: Failing test** `every_error_code_has_text`: scan `crates/server/src/**/*.rs` for the first string-literal argument of `bad(`, `forbidden(`, `conflict(`, `not_found(` and `ApiErr::new(`-style constructors. Assert each code is `[a-z0-9_]+` and that `laklak_proto::i18n::text("en", &format!("error.{code}"), &[])` is `Some`. Also assert that the scan found at least 100 codes, so a broken scanner can't pass.
- [ ] **Step 2:** `cargo test -p laklak-server every_error_code_has_text`. Expected: FAIL.
- [ ] **Step 3:** Change the helpers and give every call site a code. Keep each English `msg` as it is today. Write the `error.*` texts in en/tr/de. A `{{ placeholder }}` for each arg.
- [ ] **Step 4:** `cargo test -p laklak-server -p laklak-proto`. Expected: PASS. Existing API tests that assert on messages still pass, because `error` text is unchanged.
- [ ] **Step 5:** Commit "Error codes on every server error".

### Task 6: App shows translated errors; glue.js warnings by code

**Files:**
- Modify: `crates/app/src/api.rs:100-125`
- Modify: `crates/app/glue.js` (lines 63, 220, 237 and any other user-visible `text:` in `emit` calls): send `code` (+ args) instead of English text. Rust side translates via `error.*`/`call.*` keys.

**Interfaces:**
- Consumes: `ApiError { error, code, args }`, `laklak_proto::i18n::text`
- Produces: `fn error_text(lang: &str, status: u16, parsed: Option<&ApiError>) -> String` in `api.rs` (pure, tested natively). Order: `error.<code>` with args if the key exists → the server's `error` text → the client fallbacks `error.session_ended` (401), `error.too_large` (413), `error.slow_down` (429), `error.server_status` (`{{ status }}`).

- [ ] **Step 1: Failing tests:** `known_code_translated` (tr, code `totp_wrong` → the tr text); `unknown_code_falls_back` (code `"brand_new_thing"`, error "Some English" → "Some English"); `no_body_401` (`None`, 401, tr → the tr `error.session_ended` text); `args_filled`.
- [ ] **Step 2:** `cargo test -p laklak-app api`. Expected: FAIL.
- [ ] **Step 3:** Implement and switch the glue.js warnings over.
- [ ] **Step 4:** `cargo test -p laklak-app`. Expected: PASS.
- [ ] **Step 5:** Commit "Translated errors in the app".

### Task 7: Server-written text (e-mails, starter space, Daily Word)

**Files:**
- Create: `crates/server/src/lang.rs`: `pub async fn user_lang(db: &SqlitePool, user: Id) -> &'static str` (reads `users.settings` JSON: `lang`, then `ui_lang`, else `"en"`, via `normalize`) and `pub fn pick(settings_json: &str, request: Option<&str>) -> &'static str` (pure, tested)
- Modify: `crates/proto/src/lib.rs`: `RegisterReq` and `ForgotPassword` get `#[serde(default)] pub lang: Option<String>`. The app sends its current lang (`login.rs`).
- Modify: `crates/server/src/auth.rs:528-537` (confirmation code) and `:604-613` (reset code): subject and body from `email.code_subject`, `email.code_body`, `email.reset_subject`, `email.reset_body` (`{{ code }}`, `{{ server }}`). Language: the request's `lang` for sign-up; `pick(settings, req.lang)` for forgot-password; `user_lang` for a signed-in e-mail change.
- Modify: `crates/server/src/spaces.rs:126-139`: starter names from `space.text_category`, `space.voice_category`, `space.general_text`, `space.general_voice`, `space.admin_role` in the creator's `user_lang`
- Modify: `crates/server/src/games.rs:215` (player post: `games.share`, `games.hard`, in the player's lang) and `:378` (recap: `games.recap`, in the space owner's lang)

- [ ] **Step 1: Failing tests:** `pick_cases` (`{"lang":"de"}`→de, `{"lang":"","ui_lang":"tr"}`→tr, `{}` with request `tr-TR`→tr, `{}` no request→en, invalid JSON→en). An API test where a user with `settings.lang = "tr"` creates a space and gets the Turkish starter channel names.
- [ ] **Step 2:** `cargo test -p laklak-server`. Expected: FAIL.
- [ ] **Step 3:** Implement, then write the email/space/games keys in en/tr/de.
- [ ] **Step 4:** `cargo test -p laklak-server -p laklak-proto`. Expected: PASS.
- [ ] **Step 5:** Commit "E-mails, new spaces and Daily Word posts in the user's language".

### Task 8: Search folds ı/İ

**Files:**
- Create: `crates/server/migrations/00NN_fold_search.sql` (next free number)
- Modify: the search query builder (`grep -n messages_fts crates/server/src`)

The FTS5 `unicode61 remove_diacritics 2` tokenizer folds İ (it decomposes to I + dot) but leaves ı alone. Make the indexed text and the query both fold ı→i. Suggested mechanism: a `VIRTUAL` generated column on `messages` (`replace(content, 'ı', 'i')`) that the external-content FTS table indexes, with the insert, update and delete triggers rebuilt and an FTS `rebuild` run. Apply the same replace to the query string. Choose a different mechanism if SQLite doesn't allow this one, as long as the test pins the behaviour.

- [ ] **Step 1: Failing API test** `search_folds_turkish_i`: post "kırmızı araba" and "İstanbul". Searches for "kirmizi", "KIRMIZI" and "istanbul" each find the right message. An existing English search test still passes.
- [ ] **Step 2:** `cargo test -p laklak-server search`. Expected: FAIL.
- [ ] **Step 3:** Implement the migration and the query folding.
- [ ] **Step 4:** `cargo test -p laklak-server`. Expected: PASS. Also run the migration against a copy of a real database, if the user has one at hand, to confirm the FTS rebuild completes.
- [ ] **Step 5:** Commit "Search ignores the Turkish dotless i".

### Tasks 9–12: Move every UI string into the locales

Each of these tasks has the same shape. For each file in the group, replace every user-visible literal (text, `placeholder`, `title`, `aria-label`, toasts, empty states, confirm dialogs) with `t!(i18n, key)` / `t_string!` / plural keys. Write the English to en.json under that file's area (`login.*`, `settings.*`, …), and write tr and de at the same time, following the glossary and tone. Plural `== 1` sites use `_one`/`_other`. Remove nothing behavioural.

Verification for each task:
- `cargo test -p laklak-proto -p laklak-app` → PASS (the key and placeholder parity tests cover the new keys)
- `trunk build --release` → OK
- Leftover check: `grep -nE '"[A-Z][a-z]+[ a-z,.!?]*"' <files>` lists only non-UI literals (CSS classes, keys, log text). Explain each remaining hit in the commit body.
- Manual: open each screen of the group in the browser pane in Türkçe and in Deutsch, and confirm that no English shows and no text overflows its button or row (German is longer).

- [ ] **Task 9:** `ui/login.rs`, `ui/mod.rs`, `ui/sidebar.rs`, `ui/menu.rs` → commit "Translate sign-in, shell, sidebar, menus"
- [ ] **Task 10:** `ui/settings.rs` → commit "Translate Settings"
- [ ] **Task 11:** `ui/modals.rs`, `ui/presets.rs`, plus `chat.rs:691-710` system messages (join/pin) → commit "Translate dialogs and presets"
- [ ] **Task 12:** every remaining `crates/app/src/**/*.rs` with visible text (`chat.rs`, `composer.rs`, `call.rs`, `members.rs`, `emoji.rs`, `word.rs`, `voice.rs` toasts, and any files tracks A/B/C added) → commit "Translate chat, calls and the rest". `word.rs:56`: the default puzzle language becomes `tr` for a tr UI and `en` otherwise.

### Task 13: What's new and changelog in three languages

**Files:**
- Create: `CHANGELOG.tr.md`, `CHANGELOG.de.md` (same `## x.y.z` headings and section structure as `CHANGELOG.md`; translate entries from 0.14.0 onwards)
- Modify: `crates/app/src/changelog.rs` (from m0): `pub const TEXT_TR`, `TEXT_DE`; new `pub fn releases(lang: &str) -> Vec<Release>`, which parses the language's file and, for every version in the English file that's missing from it, uses the English release. Keep the result in English file order. The What's new popup and Settings › What's new call `releases(current lang)`. Section headings ("New", "Fixed"…) come from the translated files.
- Modify: `README.md`: a short "Languages" section saying that all UI text lives in `locales/*.json`, that every change adds en/tr/de together (tests enforce it), and that every release adds its entry to all three changelogs.

- [ ] **Step 1: Failing test** `releases_fall_back_per_version`: with samples (en has 0.14.0 and 0.13.3, tr has only 0.14.0), `releases("tr")` returns the tr 0.14.0 and the en 0.13.3, in that order. An unknown lang behaves like en.
- [ ] **Step 2:** `cargo test -p laklak-app changelog`. Expected: FAIL.
- [ ] **Step 3:** Implement and write the tr/de 0.14.0 entries, including a line announcing Turkish and German.
- [ ] **Step 4:** `cargo test -p laklak-app`. Expected: PASS.
- [ ] **Step 5:** Commit "What's new in Turkish and German".

### Task 14: Play Store listings

**Files:**
- Create: `fastlane/metadata/android/tr-TR/{title,short_description,full_description}.txt`, `fastlane/metadata/android/de-DE/` (same files). Copy the `en-US` images folder only if the feature graphic has no English text. Otherwise leave it out, and Play falls back to en-US.

- [ ] **Step 1:** Translate them. Keep Play limits: title ≤ 30 characters, short description ≤ 80, full description ≤ 4000. Check them with `wc -m`.
- [ ] **Step 2:** Retake the phone screenshots in tr and de, the same way the en-US ones were made (check `git log -- fastlane/metadata/android/en-US/images` and ask the user if the method isn't recorded). If no Android device or emulator is available here, list it as open for the user instead of skipping it silently.
- [ ] **Step 3:** Commit "Play Store listing in Turkish and German".

### Task 15: Final sweep

- [ ] **Step 1:** Run the full CI command. Expected: all PASS.
- [ ] **Step 2:** Release build size: `trunk build --release`, gzip the WASM, and compare with the baseline. If the growth is over 10%, report it to the user with the numbers before going further.
- [ ] **Step 3:** In the browser pane, with device language `tr` (fresh profile, no `laklak.lang`), the login screen is Turkish. Sign up and check that the confirmation e-mail is Turkish (or check the server log/body if no mailer is set up). Create a space and check for Turkish starter channels. Trigger an error (a duplicate name) and check for a Turkish toast. Check dates and an uppercase label containing "i". Then switch to Deutsch (beta) and spot-check the same screens.
- [ ] **Step 4:** Desktop: build or run the Tauri app if the user's installed copy isn't running, and check the tray menu in tr. If it can't run here, note it as unverified.
- [ ] **Step 5:** Hand the branch to the user for review. Don't merge or push.
