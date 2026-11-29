# Track C: People, search, app shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship tester items #26 (search filters), #30 (profile per space), #32 (privacy, with the user's "no Anyone" decision) and #33 (mouse back/forward), released as Track C's own version.

**Architecture:** Each feature is a server half (proto fields, SQL, e2e test in its own `#[tokio::test]` in `crates/server/tests/api.rs`) followed by a client half (Leptos UI from the approved board, plain-Rust helpers unit-tested natively). The search tokenizer lives once in `laklak-proto` and is used by both sides. Privacy settings live in the synced `Settings` JSON the server already stores; the server reads them with `json_extract`. Back/forward is a pure `NavHistory` struct in `store.rs` fed from the one place `nav` is set.

**Tech Stack:** Rust, Leptos 0.8 (CSR/WASM), glue.js, axum + sqlx (SQLite, FTS5), Trunk.

**Spec:** `docs/superpowers/specs/2026-11-28-tester-feedback-roadmap.md` (Track C, "Decided by the user" #1, Constraints). Boards on https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr: **FixSearch** (#26), **FixStatus** right half "Profile per space" (#30), **FeatPrivacy** (#32). #33 has no board.

## Global Constraints

- Start after Milestone 0 is on main (it adds `## Unreleased` to CHANGELOG.md, `Settings.whats_new` and the "What's new" settings tab). Work in worktree `W:/Projects/laklak-track-c` on branch `track-c-people` (Task 1 creates it). This plan file is untracked in the main checkout; read it from there.
- Green before every commit: `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`; touching app code also `cargo check -p laklak-app --target wasm32-unknown-unknown`; touching UI also `cd crates/app && NO_COLOR=true trunk build --release`.
- Manual checks run the web build on a throwaway server: `LAKLAK_BIND=127.0.0.1:8091 LAKLAK_DATA=./laklak-data-c powershell -NoProfile -File scripts/dev.ps1` (open sign-up; serves `crates/app/dist`), then http://127.0.0.1:8091 with two browser profiles.
- Old clients keep working (Android lags a release): every new proto field is `#[serde(default)]` / `Option`; `SearchQuery.has_file` stays; settings keys missing from the JSON mean today's behaviour.
- Migration: only `crates/server/migrations/0015_member_profile.sql` (track B owns 0014).
- Shared files: `store.rs` `Settings` fields go in a `// people` block at the end of the struct; in `menu.rs` this track touches only `space_menu` / `user_menu`; proto additions stay inside this track's structs and functions; the settings nav gets "Privacy & safety" right after "Profile" ("What's new" from M0 stays last).
- Boards are the UI source of truth; copy their text exactly (quoted in each task). Menu items keep the menu's Title Case ("Privacy in This Space"), as "Edit Space Profile" already does against the board's sentence case.
- CHANGELOG: each user-visible task adds its entry (text given in the task) under `## Unreleased`, in `### Added` / `### Changed`; every entry starts with a bold lead phrase that reads on its own; operator text under `### For people who run or build Laklak`.
- One commit per task; every message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ponytail: shortest working diff, reuse what exists, no speculative abstractions; mark deliberate ceilings with a `ponytail:` comment.
- Line refs are against main at 0.13.3 (`a8d3ac7`). M0 shifts some (settings.rs, store.rs, chat.rs, menu.rs): find the place by the named function, not the number.
- Cross-track touches (small, deliberate; name them in the commit body so the other track expects the merge): `crates/app/glue.js` (track A's) gets one appended export in Task 2; `crates/app/src/ui/composer.rs` (track B's) gets one branch before `can_post` in Task 6; `crates/app/src/voice.rs` `call_dm` (voice area, track A) changes order in Task 6.

## Review Focus

1. Search text that is only a left-out word or stray quotes (`-pool`, `"`, `""`). FTS5 rejects a query that starts with NOT, so this must be a 400 "type something to search for", never a 500. (Task 1: `fts_query` unit asserts + API asserts.)
2. `on:` / `after:` on a month's last day and across a DST change. Expected: the next local midnight comes from JS `Date` normalising day 32, not from +24 h. (Task 2: `params` test with 2026-01-31.)
3. An Android app (no privacy UI) or a fresh account: settings JSON without `dm_from` / `calls_from` / `dm_blocked_spaces`. Expected: today's rules exactly (space-mates can DM and ring). (Task 5: users with `{}` settings; Task 6: `Settings` from `{}` test.)
4. Someone leaves, is kicked from, or deletes a space while a space avatar is set. Expected: the picture is released for the uploads GC, not kept forever. (Task 3: `used` asserts after leave and delete.)
5. Back/forward to a channel that was deleted, or a space you left, since you visited it. Expected: skipped, no dead screen. (Task 7: `NavHistory` test with a `valid` filter.)

---

### Task 1: Search filters on the server (#26)

**Files:**
- Modify: `crates/proto/src/lib.rs` (near `id_time` :20; `SearchQuery` :1105; tests module)
- Modify: `crates/server/src/messages.rs:588-655` (`fts_query`, `search_where!`, `search`), tests :945-952
- Modify: `crates/server/tests/api.rs` (append helpers + `search_filters`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces (proto):
  - `pub fn id_at(ms: Millis) -> Id` — `(ms - EPOCH_MS) << 10`, the smallest id made at `ms`.
  - `#[derive(Debug, Clone, PartialEq)] pub struct SearchTerm { pub text: String, pub phrase: bool, pub not: bool }`
  - `pub fn search_terms(q: &str) -> Vec<SearchTerm>` — a `"` anywhere opens a phrase that runs to the next `"` (or the end); outside phrases split on whitespace; a leading `-` (on a word, or right before a `"`) sets `not`; empty texts and a bare `-` are dropped; at most 16 terms.
  - `SearchQuery` gains, each `#[serde(default)]`: `has: Option<String>` (`image` | `file` = any attachment | `link` | `video`), `mentions: Option<Id>`, `pinned: Option<bool>`, `since: Option<Millis>` (inclusive), `until: Option<Millis>` (exclusive). `before` stays the paging cursor.
- Produces (api.rs, for Tasks 3 and 5): `async fn open_server() -> (Router, laklak_server::St, std::path::PathBuf)` (Config as in `open_signup_confirms_email` but `smtp_url: None`, `smtp_from: None`, so no e-mail codes); `async fn signup(app: &Router, username: &str, display: &str) -> (String, Id)`; `async fn upload_png(app: &Router, token: &str) -> Id` (the 2×3 PNG bytes from `full_flow`, no `x-channel-id`).

- [ ] **Step 1: Create the worktree and check `## Unreleased`**

```bash
cd W:/Projects/laklak && git worktree add W:/Projects/laklak-track-c -b track-c-people main
```
All later paths are in `W:/Projects/laklak-track-c`. If `CHANGELOG.md` has no `## Unreleased` under `# Changelog`, add it.

- [ ] **Step 2: Write the failing unit tests**

In proto's tests module:
```rust
#[test]
fn search_terms_and_ids() {
    let got: Vec<(String, bool, bool)> = search_terms(r#"map -pool "exact one" -"no way" hello"wor"ld"#)
        .into_iter().map(|t| (t.text, t.phrase, t.not)).collect();
    let want = [("map", false, false), ("pool", false, true), ("exact one", true, false), ("no way", true, true),
                ("hello", false, false), ("wor", true, false), ("ld", false, false)];
    assert_eq!(got, want.map(|(t, p, n)| (t.to_string(), p, n)));
    assert!(search_terms(r#" - "" "#).is_empty());
    assert_eq!(id_time(id_at(EPOCH_MS + 86_400_000)), EPOCH_MS + 86_400_000);
}
```
In `messages.rs` `upload_names_and_queries`, replace the two `fts_query` asserts with:
```rust
assert_eq!(fts_query(r#"hello "wor"ld  "#).as_deref(), Some(r#""hello"* "wor" "ld"*"#));
assert_eq!(fts_query(r#"map -pool "exact one""#).as_deref(), Some(r#""map"* "exact one" NOT "pool"*"#));
assert_eq!(fts_query("-pool"), None, "FTS5 can't start with NOT");
assert_eq!(fts_query("   "), None);
```

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test -p laklak-proto search_terms_and_ids` → FAIL (not defined). `cargo test -p laklak-server upload_names_and_queries` → FAIL (old output).

- [ ] **Step 4: Implement `id_at`, `SearchTerm`, `search_terms`, the `SearchQuery` fields, and `fts_query` on top of `search_terms`**

`fts_query`: positive terms in input order (`"w"*` for a word, `"phrase"` for a phrase), then ` NOT ` + the same form for each negative term; `None` when there is no positive term (negatives alone are dropped: `// ponytail: "-word" alone finds nothing; NOT IN (fts) if people ask`). Run both tests → PASS.

- [ ] **Step 5: Write the failing API test `search_filters`** (plus the three helpers above)

Setup: alice (`"Alice"`) creates a space (`general`), creates text channel `other` (`POST /api/spaces/{sid}/channels {"name":"other","kind":"text"}`), bob joins by invite. With a 2 ms sleep between posts: `m1` alice in general `"map callouts https://example.test/x"`; `m2` alice in general `"map pool"` with `attachments: [upload_png]`; `m3` alice in other `"map <@{bob}>"`, then pinned (`PUT /api/channels/{other}/pins/{m3}`); `m4` bob in general `"map for tonight"`. Helper `ids(qs) -> (StatusCode, Vec<Id>, i64 total)` = alice `GET /api/search?space_id={sid}&{qs}`; add `id_time` to the file's `laklak_proto` import. Assert (ids newest first):
```rust
assert_eq!(ids("q=map&has=link").await.1, [m1]);
assert_eq!(ids("q=map&has=image").await.1, [m2]);
assert_eq!(ids("q=map&has=image").await.2, 1, "COUNT gets the same filters");
assert_eq!(ids("q=map&has=file").await.1, [m2]);
assert!(ids("q=map&has=video").await.1.is_empty());
assert_eq!(ids(&format!("q=&mentions={bob}")).await.1, [m3]);
assert_eq!(ids("q=&pinned=true").await.1, [m3]);
assert_eq!(ids(&format!("q=map&author_id={bob}")).await.1, [m4]);
assert_eq!(ids("q=map%20-pool").await.1, [m4, m3, m1]);
assert_eq!(ids("q=%22map%20pool%22").await.1, [m2]);
assert_eq!(ids(&format!("q=map&channel_id={other}")).await.1, [m3]);
assert_eq!(ids(&format!("q=map&since={}", id_time(m3))).await.1, [m4, m3]);
assert_eq!(ids(&format!("q=map&until={}", id_time(m3))).await.1, [m2, m1]);
assert_eq!(ids("q=-pool").await.0, StatusCode::BAD_REQUEST);
assert_eq!(ids("q=%22").await.0, StatusCode::BAD_REQUEST);
assert_eq!(ids("q=map&has=gif").await.0, StatusCode::BAD_REQUEST);
```

- [ ] **Step 6: Run it to see it fail**

Run: `cargo test -p laklak-server --test api search_filters` → FAIL (filters ignored).

- [ ] **Step 7: Extend `search_where!` and `search`**

New WHERE lines, numbered after `?7`; the rows query's tail becomes `?13` (before) / `?14` (limit); both queries bind `?8..?12` (spec: "each new filter is bound twice"):
```sql
AND (?8 IS NULL OR (?8 = 'file' AND EXISTS(SELECT 1 FROM uploads u WHERE u.message_id = m.id))
     OR (?8 IN ('image', 'video') AND EXISTS(SELECT 1 FROM uploads u WHERE u.message_id = m.id AND u.content_type LIKE ?8 || '/%'))
     OR (?8 = 'link' AND (m.content LIKE '%http://%' OR m.content LIKE '%https://%')))
AND (?9 IS NULL OR EXISTS(SELECT 1 FROM pings p WHERE p.message_id = m.id AND p.user_id = ?9))
AND (?10 IS NULL OR ?10 = 0 OR m.pinned_at IS NOT NULL)
AND (?11 IS NULL OR m.id >= ?11)
AND (?12 IS NULL OR m.id < ?12)
```
`?11`/`?12` bind `q.since.map(id_at)` / `q.until.map(id_at)`. An unknown `has` → `bad("has: is image, file, link or video")`. "Type something" now passes when any of `fts`, `author_id`, `has_file == Some(true)`, `has`, `mentions`, `pinned == Some(true)`, `since`, `until` is set. (`has:image` covers uploads only; a GIF sent as a link is `has:link`. `mentions:` reads `pings`, so a mention sent silently isn't found and an @everyone ping is: `// ponytail: mentions = pings`.)

- [ ] **Step 8: Run the tests**

Run: `cargo test -p laklak-server --test api search_filters` → PASS; then the full green command from Global Constraints.

- [ ] **Step 9: CHANGELOG** under `### For people who run or build Laklak`:
`- **Search API filters:** \`/api/search\` also takes \`has\` (image, file, link, video), \`mentions\` (a user id), \`pinned=true\`, and \`since\` / \`until\` (unix ms); \`q\` understands "quoted phrases" and -word. \`before\` is still the paging cursor.`

- [ ] **Step 10: Commit**

```bash
git add crates/proto/src/lib.rs crates/server/src/messages.rs crates/server/tests/api.rs CHANGELOG.md
git commit -m "Search: has, mentions, pinned, dates, phrases and -word on the server

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Search box with chips, suggestions and highlights (#26, board FixSearch)

**Files:**
- Create: `crates/app/src/search.rs` (+ `mod search;` in `crates/app/src/main.rs`)
- Modify: `crates/app/src/ui/chat.rs:118-205` (`ChannelHeader` search box), `:922-950` (`SearchPanel`)
- Modify: `crates/app/glue.js` (append one export at the end)
- Modify: `crates/app/style.css:370-373` (`.search-box`) and new rules
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 1's query params; `laklak_proto::search_terms`.
- Produces (`crate::search`, plain Rust, no Leptos):
  - `pub const FILTERS: [(&str, &str); 6] = [("from:", "a person"), ("in:", "a channel"), ("has:", "image, file, link, video"), ("mentions:", "a person"), ("before: / after: / on:", "a date"), ("pinned:", "yes")];` (board rows, in order)
  - `pub const HAS: [&str; 4] = ["image", "file", "link", "video"];`
  - `#[derive(Debug, Clone, PartialEq)] pub struct Chip { pub key: &'static str, pub label: String, pub value: String }` — key is one of `from in has mentions before after on pinned`; value = user/channel id, has kind, `YYYY-MM-DD`, or `true`.
  - `pub fn split_filter(word: &str) -> Option<(&'static str, &str)>` — `"from:gr"` → `Some(("from", "gr"))`; case-insensitive key; anything else `None`.
  - `pub fn parse_day(s: &str) -> Option<(i32, u32, u32)>` — `YYYY-MM-DD` only, month 1–12, day 1–31.
  - `pub fn params(chips: &[Chip], midnight: impl Fn(i32, u32, u32) -> Millis) -> String` — `&`-prefixed pairs: from→`author_id`, in→`channel_id`, has→`has`, mentions→`mentions`, pinned→`pinned=true`, before:D→`until=midnight(D)`, after:D→`since=midnight(D+1)`, on:D→`since=midnight(D)&until=midnight(D+1)` (day+1 may be 32: JS `Date` rolls it over, which also gets DST right).
- glue.js: `export function highlightWords(root, words)` — if `!window.CSS?.highlights` return; else walk `root`'s text nodes, add a `Range` per case-insensitive match of each word, `CSS.highlights.set('search', new Highlight(...ranges))`; with `words` empty, `CSS.highlights.delete('search')`. CSS: `::highlight(search) { background: rgba(246, 195, 68, .3); }` (board colour). The Custom Highlight API marks text without touching the DOM Leptos owns.

- [ ] **Step 1: Write the failing tests** (`search.rs` `#[cfg(test)]`)

```rust
#[test]
fn filters_and_params() {
    assert_eq!(split_filter("From:gr"), Some(("from", "gr")));
    assert_eq!(split_filter("map"), None);
    assert_eq!(parse_day("2026-11-28"), Some((2026, 11, 28)));
    assert_eq!(parse_day("2026-13-01"), None);
    let chip = |key, value: &str| Chip { key, label: value.into(), value: value.into() };
    let mid = |y: i32, m: u32, d: u32| (y as i64) * 10_000 + (m as i64) * 100 + d as i64; // fake, readable
    assert_eq!(params(&[chip("from", "7"), chip("has", "image"), chip("pinned", "true")], mid), "&author_id=7&has=image&pinned=true");
    assert_eq!(params(&[chip("on", "2026-01-31")], mid), "&since=20260131&until=20260132");
    assert_eq!(params(&[chip("before", "2026-01-31"), chip("after", "2026-01-01")], mid), "&until=20260131&since=20260102");
}
```

- [ ] **Step 2: Run** `cargo test -p laklak-app filters_and_params` → FAIL (module missing).

- [ ] **Step 3: Implement `crate::search`.** Run the test → PASS.

- [ ] **Step 4: Build the box in `ChannelHeader`** (board FixSearch 1–3)

State: `query` (free text, as today), `chips: RwSignal<Vec<Chip>>` (one per key: a new chip replaces one with the same key), `open: RwSignal<bool>` (popover while focused). The box shows chips (`<span class="chip">` with the key in accent colour, the label, and an × button that removes it), then the input.
- Empty text and focused → popover "Filter by": one row per `FILTERS` (icon, bold key, muted hint; clicking puts the key into the input), a separator, then the hint line **Put words in "quotes" for an exact phrase. -word leaves a word out.** (`-word` bold).
- Last word is `from:x` / `mentions:x` → header "From" / "Mentions" and up to 8 members of this space (DM: the recipients) whose display name or username contains `x` (case-insensitive): avatar, bold name, muted username; the first row shows a `Tab` key cap. `in:x` → this space's text channels. `has:x` → `HAS`. `pinned:` → "yes". `before:` / `after:` / `on:` → a native `<input type="date">` whose change makes the chip.
- Tab, Enter or click on a suggestion → chip (label: name, `#channel`, kind, date or "yes"), the filter word leaves the text. A typed `has:image`, `pinned:yes` or `before:2026-11-28` followed by a space becomes a chip directly. Enter with no suggestion → search. Backspace in an empty input removes the last chip. Escape clears text and chips (as today).
- Search URL: `/api/search?q={enc(text)}&limit=50` + scope as today + `search::params(&chips, midnight)` where `midnight(y, m, d) = js_sys::Date::new_with_year_month_day(y as u32, m as i32 - 1, d as i32).get_time() as i64`. Nothing typed and no chips → `s.search.set(None)`. The `(String, SearchResult)` title is the chip labels with their keys plus the text, e.g. `in:#general from:Grace map`.
- CSS: `.search-box:focus-within` grows to `min(520px, 45vw)`; chips scroll inside the box rather than wrapping. Board's "Newest first ⌄" is left out (user OK'd 2026-11-29): the server sorts newest first only.

- [ ] **Step 5: Highlight hits.** In `SearchPanel`, an `Effect` on `s.search`: after the next animation frame, `highlightWords(<.search-results element>, words)` with `words` = the non-`not` texts of `search_terms(text)`; on panel cleanup call it with no words. Declare the import with `#[wasm_bindgen(module = "/glue.js")]` in `chat.rs` as `desktop.rs` does.

- [ ] **Step 6: Build checks** — `cargo check -p laklak-app --target wasm32-unknown-unknown`; `cd crates/app && NO_COLOR=true trunk build --release`.

- [ ] **Step 7: Manual check (preview, two users in one space, a few messages incl. an image and a link)** — empty box shows the six filters and the hint; `from:` + two letters lists matching people, Tab makes the chip; `has:image map` finds only the image message and "map" is highlighted; `on:` with today's date finds today's messages; × and Backspace remove chips; Escape clears.

- [ ] **Step 8: CHANGELOG** under `### Added`:
`- **Search filters you can type:** from:, in:, has: (image, file, link, video), mentions:, before: / after: / on: a date, and pinned:. Each turns into a chip, with people and channels suggested as you type. Put words in "quotes" for an exact phrase, -word leaves a word out, and the words you looked for are highlighted in the results.`

- [ ] **Step 9: Commit** (`git add crates/app/src/search.rs crates/app/src/main.rs crates/app/src/ui/chat.rs crates/app/glue.js crates/app/style.css CHANGELOG.md`), message `Search box: filter chips, suggestions, highlighted words` + the Co-Authored-By line.

---

### Task 3: Space profile on the server (#30)

**Files:**
- Create: `crates/server/migrations/0015_member_profile.sql`
- Modify: `crates/proto/src/lib.rs:171-183` (`Member`), `:1059-1066` (`UpdateMember`), test helpers `:1273`, `:1298`
- Modify: `crates/server/src/db.rs:390-404` (members query)
- Modify: `crates/server/src/spaces.rs:553-598` (`update_member`), `:601` (`remove_from_space`), `:293` (`delete_space`)
- Modify: `crates/server/tests/api.rs` (append `space_profile`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 1's `open_server`, `signup`, `upload_png`.
- Produces: `Member.avatar: Option<String>` (file URL, same form as `User.avatar`) and `Member.about: Option<String>`, both `#[serde(default)]`; `UpdateMember.avatar: Option<Id>` (an image upload id; `Some(0)` clears) and `UpdateMember.about: Option<String>` (`Some("")` clears), both `#[serde(default)]`. Only the member themself may set them.

Migration:
```sql
-- Per-space profile (#30): a picture and About me shown in one space instead of your own.
ALTER TABLE members ADD COLUMN avatar_id INTEGER REFERENCES uploads(id) ON DELETE SET NULL;
ALTER TABLE members ADD COLUMN about TEXT;
```

- [ ] **Step 1: Write the failing API test `space_profile`**

alice creates a space; `a1`, `a2`, `a3` = `upload_png(alice)`. `me = /api/spaces/{sid}/members/{alice}`. `patch(path, token, body)` = `call(&app, "PATCH", path, Some(token), Some(body)).await.0`; `used(id)` = `SELECT used FROM uploads WHERE id = ?` on `st.db`; `joined` = bob's `POST /api/invites/{code}` response (a `Space` with `members`).
```rust
assert_eq!(patch(&me, &ta, json!({"avatar": a1, "about": "Support main"})).await, StatusCode::NO_CONTENT);
// bob joins: the space he gets shows alice's space picture and about
let alice_m = &joined["members"].as_array().unwrap().iter().find(|m| m["user_id"] == alice).unwrap();
assert!(alice_m["avatar"].as_str().unwrap().starts_with("/files/"));
assert_eq!(alice_m["about"], "Support main");
assert_eq!(patch(&me, &tb, json!({"about": "hacked"})).await, StatusCode::FORBIDDEN);
assert_eq!(patch(&me, &ta, json!({"about": "x".repeat(191)})).await, StatusCode::BAD_REQUEST);
assert_eq!(patch(&me, &ta, json!({"avatar": a2})).await, StatusCode::NO_CONTENT);
assert_eq!((used(a1).await, used(a2).await), (0, 1), "the replaced picture goes to the GC");
assert_eq!(patch(&me, &ta, json!({"avatar": 0, "about": ""})).await, StatusCode::NO_CONTENT);
// avatar_id and about are NULL again; used(a2) == 0
// b1 = upload_png(bob); bob sets b1 as his space picture (PATCH .../members/{bob}), then leaves (DELETE /api/spaces/{sid}/members/{bob} with his token): used(b1) == 0
// alice sets a3, deletes the space: used(a3) == 0
```

- [ ] **Step 2: Run** `cargo test -p laklak-server --test api space_profile` → FAIL.

- [ ] **Step 3: Implement**
  - Migration file above; proto fields; the two proto test helpers get `avatar: None, about: None`.
  - `db.rs` members query: `LEFT JOIN uploads up ON up.id = members.avatar_id`, selecting `about`, `up.token`, `up.filename`, `up.url`; `avatar` = `url.or_else(|| token.zip(filename).map(|(t, n)| file_url(&t, &n)))` (as `UserRow`).
  - `update_member`: `about` and `avatar` only when `target == auth.user` (else `forbidden("only they can change their space profile")`). `about`: trimmed, longer than `MAX_ABOUT_LEN` → `bad`, empty → NULL. `avatar`: copy `update_me`'s block (auth.rs:905-928) against `members.avatar_id`: read old, if different `release_upload(old)`, `own_image_upload` the new one (0 → None), mark it `used = 1`, update. `member_changed` already broadcasts.
  - `remove_from_space`, before its `DELETE FROM members`: `UPDATE uploads SET used = 0, created_at = 0 WHERE id = (SELECT avatar_id FROM members WHERE space_id = ? AND user_id = ?)`. `delete_space`, next to `release_upload(icon)`: the same with `WHERE id IN (SELECT avatar_id FROM members WHERE space_id = ?)`.

- [ ] **Step 4: Run** the test → PASS; then the full green command.

- [ ] **Step 5: CHANGELOG** under `### For people who run or build Laklak`:
`- **Migration 0015** adds \`members.avatar_id\` and \`members.about\` (profile per space). \`Member\` and \`PATCH /api/spaces/{id}/members/{user}\` gain \`avatar\` and \`about\`.`

- [ ] **Step 6: Commit** (migration, proto, db.rs, spaces.rs, api.rs, CHANGELOG), message `Space profile: avatar and about per space on the server` + Co-Authored-By line.

---

### Task 4: Space profile editor and display (#30, board FixStatus "Profile per space")

**Files:**
- Modify: `crates/app/src/store.rs` (new lookup next to `status_text` :607)
- Modify: `crates/app/src/ui/mod.rs:346-369` (`Avatar`)
- Modify: `crates/app/src/ui/modals.rs:59-101` (`SpaceProfile`)
- Modify: `crates/app/src/ui/members.rs:80` (`MemberRow`), `:104-180` (`Profile` popout)
- Modify: `crates/app/src/ui/chat.rs:506`, `:628`, `:750`; `crates/app/src/ui/sidebar.rs:353`
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 3's `Member.avatar` / `Member.about`, `UpdateMember.avatar` / `.about`.
- Produces: `Store::avatar(&self, user: Id, space: Option<Id>) -> Option<String>` (space picture, else their own); `Avatar` gains `#[prop(default = None)] space: Option<Id>` and uses `s.avatar(user, space)`.

- [ ] **Step 1: Avatar in space context.** Add `Store::avatar` and the prop; pass `space=space` at the call sites listed above (each already has `space` in scope, sidebar.rs:353 uses `s.nav.get().space`). The popout (`members.rs` `Profile`) passes `space` and shows `member.about` when set, else the user's about, under the existing "About me" label.

- [ ] **Step 2: Rewrite `SpaceProfile` to the board.** Two columns (form | 280 px preview), stacking at phone width; the modal widens to fit (`.space-profile` CSS). Copy, exactly:
  - Title **"Your profile in {space name}"**; note **"Only people in this space see these. Leave a field empty to use your main profile."**
  - 64 px avatar (pending pick, else space picture, else own), **"Change avatar"** (file input as `ProfileTab` does: `api::upload(&f, &f.name(), None)`, keep the id and URL as pending) and the muted link **"Use main avatar"** (pending = clear).
  - Fields **"Nickname"** (maxlength 32), **"About me"** (textarea, maxlength 190, placeholder = your main about), **"Status in this space"** (maxlength 128); placeholders as today for the other two.
  - Buttons **"Reset to main profile"** (empties the three fields and sets the picture to main, in the form only) and **"Save"** (PATCH with `nickname`, `custom_status`, `about`, and `avatar` only when changed: the pending id, or `0` to clear; then close and toast "Space profile saved." as today).
  - Preview (label **"Preview"**): banner, avatar, name (nickname or display name), `{username} · in {space name}`, status line, a separator, **"About me"** and the text, reusing the popout's `profile-*` classes. It reads the form's signals, so it updates as you type.

- [ ] **Step 3: Build checks** (wasm check + trunk build).

- [ ] **Step 4: Manual check** — right-click a space › Edit Space Profile: the preview follows typing; pick a picture, Save; your messages, member row, voice row and popout in that space show it, other spaces and DMs still show your main picture; the second user sees it live; Reset to main profile + Save brings the main one back.

- [ ] **Step 5: CHANGELOG** under `### Added`:
`- **A profile per space:** right-click a space › Edit Space Profile to give yourself a different picture and About me there, next to the nickname and status you could already set, with a preview. Only people in that space see them; Reset to main profile goes back to your usual ones.`

- [ ] **Step 6: Commit** (store.rs, ui/mod.rs, modals.rs, members.rs, chat.rs, sidebar.rs, style.css, CHANGELOG), message `Space profile editor with preview; space pictures in that space` + Co-Authored-By line.

---

### Task 5: Privacy on the server (#32)

**Files:**
- Modify: `crates/server/src/moderation.rs` (new fn after `between` :245; `check_dm` :257)
- Modify: `crates/server/src/spaces.rs:1522-1590` (`create_dm`)
- Modify: `crates/server/src/voice.rs:293-312` (`ring`)
- Modify: `crates/server/tests/api.rs` (append `privacy`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Reads `users.settings` keys written by Task 6: `dm_from` (`"spaces"` default | `"nobody"`), `calls_from` (`"same"` default | `"nobody"`), `dm_blocked_spaces` (array of space ids, default `[]`).
- Produces: `pub async fn refusal(st: &St, from: Id, to: Id, call: bool, existing: bool) -> R<Option<String>>` in `moderation.rs` — `None` = allowed; `existing` = their 1:1 DM already has messages. Refusals are `ApiErr { code: Some("dm_closed") | Some("call_closed"), ..forbidden(line) }`; Task 6 reads these codes.

Rules, in order (`name` = `to`'s `display_name`; user decision #1: no "Anyone"):
1. `call` and `calls_from == "nobody"` → `"{name} isn't taking calls."`
2. `existing` → allowed ("Chats you already have stay open").
3. `dm_from == "nobody"` → **"{name} isn't taking messages."**
4. Only when `dm_blocked_spaces` is non-empty: not sharing a space outside it, and no DM channel with messages in common → **"{name} only accepts messages from people in their spaces."**
5. Otherwise allowed. (With the list empty, rule 4 is skipped: `create_dm`'s `user_audience` check already is today's rule, and running the stricter "DM with messages" query anyway would refuse today's empty DMs between people who no longer share a space, breaking Review Focus 3.)

Settings read: `SELECT display_name, COALESCE(json_extract(settings, '$.dm_from'), 'spaces'), COALESCE(json_extract(settings, '$.calls_from'), 'same'), COALESCE(json_extract(settings, '$.dm_blocked_spaces'), '[]') FROM users WHERE id = ?`. Sharing:
```sql
SELECT EXISTS(SELECT 1 FROM members a JOIN members b ON b.space_id = a.space_id
              WHERE a.user_id = ?1 AND b.user_id = ?2 AND a.space_id NOT IN (SELECT value FROM json_each(?3)))
    OR EXISTS(SELECT 1 FROM dm_members a JOIN dm_members b ON b.channel_id = a.channel_id
              JOIN channels c ON c.id = a.channel_id
              WHERE a.user_id = ?1 AND b.user_id = ?2 AND c.last_message_id IS NOT NULL)
```

- [ ] **Step 1: Write the failing API test `privacy`**

alice (`"Alice"`), bob, carol; alice's space S1 (`s1`), both join. Local closures, each `-> (StatusCode, Value)` via `call`: `put(t, v)` = `PUT /api/me/settings`; `dm(t, ids)` = `POST /api/dms {"recipients": ids}`; `send(t, ch, text)` = `POST /api/channels/{ch}/messages {"content": text}`. `PUT /api/me/settings` replaces the whole JSON (auth.rs `put_settings`), so each `put` below resets the keys it doesn't name; the asserts rely on that.
```rust
let (s, d) = dm(&tb, json!([alice])).await; assert_eq!(s, StatusCode::OK); let d_ab = d["id"].as_i64().unwrap();
put(&ta, json!({"dm_from": "nobody"})).await;
let (s, e) = send(&tb, d_ab, "hi").await;
assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("dm_closed")));
assert_eq!(e["error"], "Alice isn't taking messages.");
assert_eq!(dm(&tc, json!([alice])).await.0, StatusCode::FORBIDDEN);
assert_eq!(dm(&tc, json!([alice, bob])).await.0, StatusCode::FORBIDDEN, "group DMs too");
assert_eq!(send(&ta, d_ab, "hey bob").await.0, StatusCode::OK, "she can still write");
assert_eq!(send(&tb, d_ab, "hi").await.0, StatusCode::OK, "chats you already have stay open");
put(&ta, json!({"dm_blocked_spaces": [s1]})).await;
let (s, e) = dm(&tc, json!([alice])).await;
assert_eq!((s, e["error"].as_str()), (StatusCode::FORBIDDEN, Some("Alice only accepts messages from people in their spaces.")));
// alice makes S2 and carol joins it → dm(&tc, [alice]) is OK ("unless you share another space")
put(&ta, json!({"calls_from": "nobody"})).await;
let (s, e) = call(&app, "POST", &format!("/api/channels/{d_ab}/ring"), Some(&tb), None).await;
assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("call_closed")));
put(&ta, json!({})).await;
assert_eq!(call(&app, "POST", &format!("/api/channels/{d_ab}/ring"), Some(&tb), None).await.0, StatusCode::NO_CONTENT, "{{}} = today's rules");
```

- [ ] **Step 2: Run** `cargo test -p laklak-server --test api privacy` → FAIL.

- [ ] **Step 3: Implement `refusal` and wire it in**
  - `create_dm`: after the existing-DM lookup (an existing 1:1 is returned as today), for each recipient: `refusal(&st, me, o, false, false)` → `dm_closed`.
  - `check_dm`: after the block check, for a 1:1 `Dm`: `refusal(st, me, other, false, ch.last_message_id.is_some())` → `dm_closed`.
  - `ring`: for each recipient not blocked, `refusal(&st, caller, r, true, acc.ch.last_message_id.is_some())`; in a 1:1 `Dm` a refusal returns `call_closed`; in a group DM that recipient is skipped, as blocked ones are.

- [ ] **Step 4: Run** the test → PASS; then the full green command.

- [ ] **Step 5: CHANGELOG** under `### For people who run or build Laklak`:
`- **Privacy is enforced by the server:** the synced settings \`dm_from\`, \`calls_from\` and \`dm_blocked_spaces\` are checked when a DM is opened, on its first message and on rings; refusals are 403 with \`code\` \`dm_closed\` or \`call_closed\`. Without them (older apps) nothing changes.`

- [ ] **Step 6: Commit** (moderation.rs, spaces.rs, voice.rs, api.rs, CHANGELOG), message `Privacy: who can message and call you, enforced on the server` + Co-Authored-By line.

---

### Task 6: Privacy & safety tab, per-space switch, typing, closed DMs (#32, board FeatPrivacy)

**Files:**
- Modify: `crates/app/src/store.rs` (`Settings` + `Default`; `Store.dm_closed`; `Modal::SpacePrivacy`; `post_message` error arm :1125)
- Modify: `crates/app/src/ui/settings.rs:35-37` (nav), `:66-76` (tab match), `:199-209` (Blocked moves out), new `PrivacyTab`, new `SpacePrivacy`
- Modify: `crates/app/src/ui/modals.rs:20-43` (dispatch arm)
- Modify: `crates/app/src/ui/menu.rs:305-347` (`space_menu`)
- Modify: `crates/app/src/gateway.rs:186` (`typing`)
- Modify: `crates/app/src/ui/composer.rs:582` (locked branch), `crates/app/src/ui/chat.rs:162-172` (DM call buttons)
- Modify: `crates/app/src/voice.rs:400-405` (`call_dm`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 5's keys and error codes.
- Produces: in `Settings`, a `// people` block at the end: `pub dm_from: String` (`"spaces"` | `"nobody"`), `pub calls_from: String` (`"same"` | `"nobody"`), `pub typing: bool`, `pub dm_blocked_spaces: Vec<Id>`; defaults `"spaces"`, `"same"`, `true`, `[]` (doc comment: "read by the server, moderation::refusal"). `Store.dm_closed: RwSignal<HashMap<Id, String>>` (DM channel → the server's line). `Modal::SpacePrivacy(Id)`.

- [ ] **Step 1: Write the failing test** (store.rs has no test module yet: add `#[cfg(test)] mod tests { use super::*; … }` at the end of the file; Task 7 adds to it)

```rust
#[test]
fn privacy_defaults_for_old_settings() {
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!((old.dm_from.as_str(), old.calls_from.as_str(), old.typing), ("spaces", "same", true));
    assert!(old.dm_blocked_spaces.is_empty());
}
```
Run `cargo test -p laklak-app privacy_defaults_for_old_settings` → FAIL; add the fields → PASS.

- [ ] **Step 2: `PrivacyTab`** — nav item `{item("privacy", "Privacy & safety")}` right after Profile; match arm `"privacy"`. Content, copy exactly:
  - `<h2>"Privacy & safety"</h2>`
  - **"Who can message you"**, hint **"New DMs only. Chats you already have stay open. Turn off one space from its right-click menu."**, a `.seg` with **"People in your spaces"** · **"Nobody"** (`dm_from`).
  - **"Who can call you"**, `.seg` **"Same as messages"** · **"Nobody"** (`calls_from`).
  - Switch row **"Show when I'm typing"**, hint `Others see “{your display name} is typing…” in DMs and channels.` (inline `switch-row` markup: the `switch` helper takes only `&'static str`).
  - **"Blocked"** with muted `{n} people` / `1 person`, hint **"They can't message or call you, and their messages in spaces are hidden."**, then the rows moved verbatim from `AccountTab` (delete them there). The board's "· moved here from My account" is a board annotation, not UI.

- [ ] **Step 3: Per-space switch.** `space_menu`: `MenuItem::new("Privacy in This Space", …)` after "Edit Space Profile", opening `Modal::SpacePrivacy(id)`. `SpacePrivacy` (in settings.rs, to reuse `switch`): `<h2>` **"Privacy in {space name}"**, then `switch("Allow messages from members of this space", "Off: people here can't DM or call you, unless you share another space with them.", …)` bound to `!dm_blocked_spaces.contains(&space)`; the setter adds or removes `space` through `s.update_settings(|st| …)`, which saves and syncs as the other switches do. The Privacy tab's controls save the same way.

- [ ] **Step 4: Typing.** `gateway::typing` returns early when `!settings.typing`.

- [ ] **Step 5: Closed DMs** (board 3: composer off, call button dimmed, one plain line).
  - `post_message` `Err(e)` arm: when `e.code.as_deref() == Some("dm_closed")` (`api::Error.code` is `Option<String>`), `dm_closed.update(|m| { m.insert(channel, e.message.clone()); })` before `s.error(e)`. `open_dm`'s refusal already toasts the server's line.
  - Composer: before `can_post`, if `dm_closed` has this channel and the channel's `last_message_id` is `None`, render `<div class="composer locked">` with the line (lock icon as today). Once the other side writes, the DM has messages and the composer comes back on its own.
  - `ChannelHeader` DM call buttons: `prop:disabled` under the same condition.
  - `call_dm`: ring first; on `Err` with `code.as_deref() == Some("call_closed")` toast the message (error) and don't join; otherwise `join(channel)`.

- [ ] **Step 6: Build checks** (wasm check + trunk build).

- [ ] **Step 7: Manual check (users A and B sharing one space)** — the tab sits after Profile with the board's text; Blocked is gone from My account; A sets Nobody → B opens a new DM with A: toast "A isn't taking messages."; with an existing empty DM, B's first message fails, the composer turns into that line and the call buttons dim; A writes first → B can reply. A turns typing off → B sees no "A is typing…". A turns the space off in Privacy in This Space → B gets "…only accepts messages from people in their spaces." A sets calls to Nobody → B's call is refused with a toast and B doesn't join the call.

- [ ] **Step 8: CHANGELOG** under `### Added`:
`- **Privacy & safety** in Settings: choose who can message you (people in your spaces, or nobody) and who can call you (same as messages, or nobody), and whether others see you typing. Chats you already have stay open. The Blocked list moved here from My account.`
`- **Quiet a big space:** right-click a space › Privacy in This Space to stop DMs and calls from its members, unless you share another space with them.`

- [ ] **Step 9: Commit** (store.rs, settings.rs, modals.rs, menu.rs, gateway.rs, composer.rs, chat.rs, voice.rs, CHANGELOG), message `Privacy & safety tab, per-space switch, typing off, closed DMs` + Co-Authored-By line.

---

### Task 7: Mouse back and forward (#33)

**Files:**
- Modify: `crates/app/src/store.rs:256-261` (next to `Nav`), `:818-876` (`open_space` / `open_channel` set nav)
- Modify: `crates/app/src/ui/mod.rs:540` (next to the other window listeners)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces:
  - `#[derive(Default)] pub struct NavHistory { back: Vec<Nav>, fwd: Vec<Nav> }` with `pub fn visit(&mut self, from: Nav, to: Nav)` (no-op when equal; pushes `from`, clears `fwd`, keeps the last 50: `// ponytail: 50 steps, in memory`), `pub fn back(&mut self, current: Nav, valid: impl Fn(&Nav) -> bool) -> Option<Nav>` and `pub fn forward(…)` (same shape): pop until a `valid` entry, push `current` onto the other stack, return it; invalid entries are dropped; when no valid entry is left, return `None` and push nothing.
  - The one history lives in a `thread_local!` `HISTORY: RefCell<NavHistory>` next to `SAVING` in store.rs, with the `REPLAYING: Cell<bool>` flag.
  - `pub fn nav_step(forward: bool)` in store.rs: takes the target (valid = its channel still in `s.channel`, or no channel and its space still in `s.space`/Home), then `open_channel` / `open_space` while a thread-local `REPLAYING` flag is set.
  - Private `fn set_nav(nav: Nav)`: replaces both `s.nav.set(…)` in `open_space` and `open_channel`; calls `visit(old, nav)` unless `REPLAYING`.

- [ ] **Step 1: Write the failing test** (store.rs tests)

```rust
#[test]
fn nav_history_steps() {
    let n = |c: Id| Nav { space: Some(1), channel: Some(c) };
    let all = |_: &Nav| true;
    let mut h = NavHistory::default();
    h.visit(n(1), n(2));
    h.visit(n(2), n(3));
    h.visit(n(3), n(3));
    assert_eq!(h.back(n(3), all), Some(n(2)));
    assert_eq!(h.back(n(2), all), Some(n(1)));
    assert_eq!(h.back(n(1), all), None);
    assert_eq!(h.forward(n(1), all), Some(n(2)));
    h.visit(n(2), n(4));
    assert_eq!(h.forward(n(4), all), None, "a new visit drops the forward steps");
    let mut h = NavHistory::default();
    h.visit(n(1), n(2));
    h.visit(n(2), n(3));
    assert_eq!(h.back(n(3), |x| x.channel != Some(2)), Some(n(1)), "deleted channel skipped");
}
```
Run `cargo test -p laklak-app nav_history_steps` → FAIL; implement `NavHistory` → PASS.

- [ ] **Step 2: Wire it.** `set_nav`, `REPLAYING`, `nav_step` as above. In `App`: `window_event_listener(ev::mouseup, …)`: `e.button() == 3` → `e.prevent_default(); nav_step(false)`, `4` → `nav_step(true)`. Browser history and Android back stay as they are (spec).

- [ ] **Step 3: Build checks** (wasm check + trunk build).

- [ ] **Step 4: Manual check** — web build in Chrome and the desktop app: visit three channels across two spaces, mouse back twice and forward once land where expected; the page never leaves Laklak (prevent_default works); delete a visited channel, back skips it.

- [ ] **Step 5: CHANGELOG** under `### Added`:
`- **Mouse back and forward buttons** move between the channels and spaces you visited, like a browser.`

- [ ] **Step 6: Commit** (store.rs, ui/mod.rs, CHANGELOG), message `Mouse back/forward through visited channels` + Co-Authored-By line.

---

## After the last task

Run the full green command and the web build once more, then use superpowers:finishing-a-development-branch. The release (bump, move `## Unreleased` to the version, push) follows the spec's order: 0.15 / 0.16 / 0.17 in finishing order.
