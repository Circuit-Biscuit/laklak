# Languages: Turkish, English, German — design

Date: 2026-11-29 · Branch `i18n` (worktree `W:/Projects/laklak-i18n`) · Ships in 0.14.0

## Why

Laklak launches in Turkey within days. A Turkish gamer chat app that only speaks English is a non-starter.
German follows right behind it, and more languages may come later, so the user asked for a robust
localisation method rather than a Turkish patch.

## Goals

- The whole app in **Türkçe, English, Deutsch**: every screen, dialog, menu, toast, empty state, tooltip,
  aria-label, date, plural, server error, e-mail, What's new, desktop tray menu.
- The app follows the device language. If that's not one of the three, it falls back to English.
  Settings has a **Language** choice (Türkçe / English / Deutsch, in that order, plus "Device language").
  The choice syncs across devices.
- Adding a fourth language later means adding one locale file plus one changelog file. No code
  changes besides registering the locale.
- Turkish casing is right: i→İ and ı→I when capitalising, and search finds "kırmızı" when you type "kirmizi".

## Non-goals

- Translating content people write: messages, channel names, space names, bios.
- Re-translating messages already sent (old Daily Word posts stay as they were written).
- Right-to-left languages (none planned).
- A translation-management tool or service. The team proofreads Turkish in the app itself and asks for fixes.

## Anti-goals (would be a failure even if it "works")

- A string that silently stays English because it was missed. Missing keys must break the build.
- Server and app drifting apart: a server message changes wording and the app quietly falls back to English.
- Turkish that reads like a machine translation. Tone is casual **sen**, gamer register, close to Discord's
  Turkish. German uses **du**, same register.
- The app getting noticeably slower to load.

## Constraints

- Leptos 0.8 CSR/WASM client (`crates/app`), Tauri 2 desktop shell, axum server, shared `crates/proto`.
- Tracks A/B/C and Milestone 0 touch almost every UI file. **Build starts only after all four have merged
  into main**, as the last work before pushing 0.14.0. This branch is rebased onto that main first.
- The Laklak concept-phase rule: the Language picker in Settings is drawn on the design canvas
  (https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr) and approved before it is built.
- All three languages go into 0.14.0 (user: "German also goes into 0.14.0").
- Nobody on the team reads German. German ships as Claude's draft, unproofread.

## Approaches considered

1. **Inline pairs** (`tr("Save", "Kaydet")` at every call site). No dependency and the text sits next to
   the code, but every new language means touching every string again.
2. **leptos_i18n with JSON locale files — picked by the user.** One file per language, named keys,
   compile-time checks that every locale has every key, plurals via ICU rules, sets `<html lang>`.
   Costs: a dependency (leptos_i18n 0.6.4, which supports Leptos 0.8; brings leptos_meta, leptos-use,
   icu_plurals), about 900 keys to name, and the text lives away from the view code.
3. **Fluent (fluent-rs)**. Best grammar handling, but runtime lookups (a missing string only shows when
   someone hits it), separate .ftl files and a larger WASM.

The user picked 2. With three languages now and more possible, files plus build-time checks fit best.

## Design

### Locale files

- `crates/app/locales/{en,tr,de}.json`. English is the default and reference locale. Keys are nested by
  area (`settings.appearance.theme`, `chat.today_at`, `error.channel_not_found`…).
- `Cargo.toml` `[package.metadata.leptos-i18n]`: `default = "en"`, `locales = ["en", "tr", "de"]`.
  Features: `csr`, `plurals`. No `cookie` (Laklak persists the choice itself, see below).
- leptos_i18n's missing-key diagnostics are turned into build errors (warning → error in CI and in
  `cargo build`), so no locale can be shipped with a hole in it.
- Plurals use `_one` / `_other` keys (Turkish and German follow the same one/other split as English;
  Turkish nouns don't change after numbers, which ICU handles). This replaces the ~17 hand-written
  `== 1` sites.
- Interpolation uses `{{ name }}` variables. No sentences are built by gluing fragments together,
  because word order differs (Turkish is verb-final).

### Choosing the language

- `Settings.lang: String` in `crates/app/src/store.rs` (synced, `#[serde(default)]`). `""` = follow the device.
- Startup, before sign-in: `localStorage["laklak.lang"]` if set, else the first `navigator.languages`
  entry that matches tr/en/de by prefix, else `en`.
- After sign-in, synced `Settings.lang` wins when it isn't empty, and is mirrored to localStorage so the
  next cold start (login screen, splash) is already in the right language.
- `I18nContextProvider` sets `<html lang>`, so CSS `text-transform: uppercase` capitalises correctly
  (i→İ in Turkish). `index.html` keeps `lang="en"` only as the pre-WASM default.
- Switching language takes effect immediately, without a reload.
- Daily Word's puzzle language (`laklak.word.lang`) stays its own setting, because you might want Turkish
  UI and English puzzles. It defaults to the UI language instead of `navigator.language`. A German UI
  defaults to English puzzles, since there is no German word list. (Claude's call.)
- The server can't see the device language. So the app also syncs the language it actually shows, in a
  hidden `Settings.ui_lang` (written whenever the resolved language changes, never shown in Settings).
  Server-side language for a user = `lang` if set, else `ui_lang`, else the `lang` the request sent,
  else `en`. "Follow device" stays a real choice and isn't silently pinned at sign-up. (Claude's call.)

### Server errors → codes

- Every `ApiErr` gets a stable `code` (snake_case), sent in the existing `ApiError.code` field. The English
  `error` text stays as-is, for logs, curl users and older apps.
- Helpers change shape, e.g. `bad("name_taken", "That name is taken")`, and `not_found` takes a code such
  as `channel_not_found`. All ~150 call sites in `crates/server/src` get a code.
- Messages with variables send them in a new optional `ApiError.args: BTreeMap<String, String>`
  (e.g. `{ "max": "2000" }`), filled into the locale's `{{ max }}`.
- The app (`crates/app/src/api.rs`) shows `error.<code>` from the active locale. If the code is unknown
  (newer server, older app), it shows the server's English `error`. The client's own fallbacks
  (401/413/429/"Server error") move into locale keys too.
- A server test walks every code the server can emit (a `const` list next to the helpers) and checks
  it exists in `en.json`. This is the guard against drift between server and app.

### Server-written text

- **E-mails** (confirmation code, password reset; `crates/server/src/auth.rs`): the server embeds the same
  locale files with `include_str!` and reads `email.*` keys from them, so all text lives in one place.
  The language comes from the recipient's `users.settings` JSON `lang`. At sign-up and for password reset
  without a session, the app sends its current language in the request (`lang` field). Fallback: `en`.
- **Starter names in a new space** (`crates/server/src/spaces.rs:126-139`: "Text Channels",
  "Voice Channels", "general", "General", "Admin"): created in the creator's language from `space.*` keys.
  People can rename them afterwards. (Claude's call: they are Laklak's text, not the user's.)
- **Daily Word posts** (`crates/server/src/games.rs`): the player's share post uses the player's language.
  The daily bot recap uses the language of the space owner. Both read `games.*` keys from the embedded
  locale files.

### Dates, numbers, casing

- `crates/app/src/util.rs`: month and day names, "Today at" / "Yesterday at", and the long tooltip format
  come from locale keys (whole patterns with variables, e.g. `"{{ day }} {{ month }} {{ year }}"`). Relative
  times ("5 minutes ago", `chat.rs`) become plural keys. Numbers use the locale's decimal separator
  (`1,5 MB` in tr/de) via a small helper. No ICU datetime crate.
- Visible upper-casing done in Rust (`to_uppercase` on visible text, 4 sites) goes through one
  locale-aware helper: in Turkish it maps i→İ and ı→I.
- Client-side filters (`to_lowercase` in composer, modals, settings, members, emoji, presets) go through one
  `fold()` helper that lowercases and treats i/ı/İ/I as the same letter. Matching is deliberately lenient:
  typing "i" finds "ı" and the reverse, in any UI language.
- Server search (FTS5 `unicode61 remove_diacritics 2`) does not fold ı. The same folding is applied to the
  query and the indexed text (migration that rebuilds the FTS table). The builder confirms the mechanism
  against SQLite's tokenizer behaviour.

### What's new / changelog

- Milestone 0 bundles `CHANGELOG.md` for the What's new popup (`crates/app/src/changelog.rs` on
  `m0-quick-fixes`). Add `CHANGELOG.tr.md` and `CHANGELOG.de.md`, with the same headings and versions.
  The popup and Settings › What's new pick the file for the active language. Versions missing from a
  translated file fall back to the English entry, so only entries from 0.14.0 onward need translating.

### Other surfaces

- `glue.js` (about 5 user-visible strings): the Rust side passes the translated strings in when it calls
  into glue, or glue reads them from a small object the app sets on language change. No locale logic in JS.
- Desktop tray "Open Laklak" / "Quit Laklak" (`crates/desktop/src/lib.rs:404`) and the tray tooltip's
  unread count (`:101`): the app calls a Tauri
  command with the translated labels on startup and on language change, so the tray follows the chosen
  language, not the OS.
- **Play Store listing** (user: yes, tr and de): add `fastlane/metadata/android/tr-TR/` and `de-DE/` with
  title, short and full description. Screenshots are retaken from the localised app once it's built.
  Feature graphic and icon are reused unless they contain English text.
- Embeds keep `Accept-Language: en` on the server (link previews aren't per-user).

### Language picker (Settings)

- A row in Settings with Device language / Türkçe / English / Deutsch (beta), each language written in its
  own language. "(beta)" marks German as unproofread (user's choice); drop it once someone proofreads. The exact look is drawn on the design canvas and approved first (concept-phase rule).
- Also reachable on the login screen as a small switch, because someone on a shared or misconfigured PC
  needs to escape the wrong language before signing in. (Claude's call; drop if the canvas says otherwise.)

### Writing the Turkish and German

- Claude drafts tr.json and de.json in full: casual sen / du, gamer register, consistent terms
  (a glossary at the top of the plan: space, channel, voice, stream, mention, mute, deafen…).
  Product names stay as-is: Laklak, Daily Word.
- The team proofreads Turkish in the running app. German ships unproofread; the user decides
  whether to flag that anywhere.

## Left to the builder

- Key naming within the nested-by-area scheme.
- Which glue.js mechanism (pass-in vs. app-set object), whichever is the smaller diff.
- The exact FTS folding mechanism, plus a check that it doesn't break existing search.
- Measuring WASM size before and after. Flag it to the user if the gzipped size grows more than ~10%.
