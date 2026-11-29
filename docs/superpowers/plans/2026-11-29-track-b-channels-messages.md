# Track B — Channels and messages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship tester items #18 (Announcement and Rules channel types), #21 (slow mode), #27 (bot trap), #23 (remove link preview), #24 (copy message link), #25 (GIFs paused) and #20 (favorites) as release 0.15/0.16/0.17 (whichever track finishes first).

**Architecture:** One migration (`0014_channel_options.sql`) adds `channel_type`, `slow_mode`, `bot_trap` to `channels` and `suppressed` to `message_embeds`. The new fields ride on the existing `Channel` struct (`#[serde(default)]`, so old apps ignore them) and are set through the existing create/update channel calls. Slow mode and the bot trap are two checks in `messages::send`; everything else is client-side in the existing components (dialogs in `modals.rs`, menus in `menu.rs`, `composer.rs`, `sidebar.rs`, `embed.rs`) plus synced `Settings` fields.

**Tech Stack:** Rust workspace: Leptos 0.8 CSR/WASM client (`crates/app`), axum + sqlx (SQLite) server (`crates/server`), shared types (`crates/proto`).

**Spec:** `docs/superpowers/specs/2026-11-28-tester-feedback-roadmap.md` (Track B section, Builder calls on #18 and #27). UI source of truth: canvas boards **FixChannels** (#18) and **FeatBotTrap** (#27) on https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr. #21, #23, #24, #25 and #20 have no board: their copy is fixed in this plan.

## Global Constraints

- Branch `track-b-channels` in its own worktree, cut from `main` **after** Milestone 0 (release 0.14.0, which adds `## Unreleased` handling and the What's new popup) is merged.
- Old clients keep working: every new proto field is `#[serde(default)]` or `Option`; no new client message is required by the server.
- #18 builder call: the migration only tags existing `read_only=1` channels as `announcement`; `read_only` stays set and keeps enforcing. Rules = `read_only`. New Announcement channels use overwrites (deny SEND for @everyone, roles allowed in Permissions).
- #18 builder call: the client opens the space's first Rules channel (by position) on first visit after joining. The join note stays where it posts today (`spaces.rs` `admit`, first text channel).
- #27 builder call: anyone with Manage messages (owner and admins included) is never caught. Nobody else is exempt.
- `store.rs` `Settings`: Track B's fields go in one block at the **end** of the struct, commented `// channels`.
- `menu.rs`: Track B owns `message_menu` and `channel_menu` only.
- Files another track also owns, touched here on purpose (keep these diffs small, expect merge conflicts there): `settings.rs` (Track C owns the settings tabs; Track B only makes `switch` `pub(super)` and adds one row each to the existing Appearance and Notifications tabs); `store.rs` `open_space` and the start-up `take_channel_path` call (Track C's #33 feeds its back/forward stack from `open_space`/`open_channel`; Track B only changes which channel id is picked); `sidebar.rs` (Track A has a one-line PresetMenu caller ~:529; Track B touches sorting, `SpaceChannels` and `ChannelRow`).
- Migration file is `crates/server/migrations/0014_channel_options.sql` (Track C owns 0015). Write it complete in Task 1 and never edit it afterwards (sqlx checks applied migrations' checksums).
- Each task adds its CHANGELOG.md entry under `## Unreleased` (create that heading above the newest version if missing), in `### Added` / `### Changed`; operator text under `### For people who run or build Laklak`. Every entry starts with a bold lead phrase that reads on its own. The entry text is given in each task.
- One commit per task; every commit message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ponytail rule: shortest working diff, reuse what exists, no speculative abstractions; mark deliberate ceilings with a `// ponytail:` comment.
- UI text quoted in this plan is copied exactly, curly quotes included.

**Commands** (run from the worktree root):
- Tests: `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`
- WASM check: `cargo check -p laklak-app --target wasm32-unknown-unknown`
- Web build: `cd crates/app && NO_COLOR=true trunk build --release`
- **Preview recipe** (for manual checks): web build, then
  `cargo build --release -p laklak-server` and run `target/release/laklak-server` with
  `LAKLAK_BIND=127.0.0.1:8091 LAKLAK_WEB_DIR=crates/app/dist LAKLAK_DATA=<scratchpad>/laklak-b LAKLAK_REGISTRATION=open LAKLAK_PUBLIC_IP=127.0.0.1`.
  Open http://127.0.0.1:8091 in the preview, register `admin` (first account = owner), create a space, make an invite; register a second account `bob` with that invite through `curl` (`POST /api/auth/register {"username","password","invite"}`) and post as bob with `curl -H "Authorization: Bearer <token>"`.

## Review Focus

1. **A retried send in slow mode** (same `nonce`, flaky network) must hand back the stored message, not a 429. Test: Task 3, `slow_mode` (resend with the same nonce).
2. **Someone who can't post in a trap channel** (no Send messages there) gets the normal 403 and is not banned. Test: Task 4, `bot_trap` (deny SEND overwrite for bob first).
3. **Saving Edit channel on an existing (migrated) announcement channel without changing its type** must not change who can post. Test: Task 1, `channel_types` (simulated migrated channel, PATCH with the same type).
4. **Editing a message after removing its preview** must not bring the preview back. Test: Task 6, `suppress_embeds` (edit, wait, still empty).
5. **A pasted message link** must not turn into a channel card, and DM links (`@me`) must parse. Test: Task 7, `util::tests::emoticons_and_links`.

---

### Task 1: Migration, proto fields and channel types on the server (#18)

**Files:**
- Create: `crates/server/migrations/0014_channel_options.sql`
- Modify: `crates/proto/src/lib.rs` (`Channel` ~:326, `CreateChannel` ~:1017, `UpdateChannel` ~:1027, test helper ~:1292)
- Modify: `crates/server/src/db.rs:139-188` (`channel_select!`, `ChannelRow`, `into_channel`)
- Modify: `crates/server/src/spaces.rs:1091-1258` (`create_channel`, `update_channel`)
- Modify: `crates/app/src/ui/sidebar.rs:546-549` (test helper `ch`), `crates/app/src/ui/modals.rs` (`CreateChannel`/`UpdateChannel` literals, compile only), `crates/app/src/ui/menu.rs` (`channel_menu` Duplicate channel from 0.14.0: its `CreateChannel` literal)
- Test: `crates/server/tests/api.rs` (new helper + `channel_types`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces (proto):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum ChannelType { #[default] Text, Announcement, Rules }`
  - `Channel` gains `#[serde(default)] pub channel_type: ChannelType`, `#[serde(default)] pub slow_mode: u32` (seconds, 0 = off), `#[serde(default)] pub bot_trap: bool`.
  - `CreateChannel` gains `#[serde(default)] pub channel_type: ChannelType`.
  - `UpdateChannel` gains `pub channel_type: Option<ChannelType>` (Tasks 3 and 4 add `slow_mode`, `bot_trap`).
- Produces (server): `async fn apply_type(st: &St, id: Id, space: Id, from: ChannelType, to: ChannelType) -> R<()>` in `spaces.rs`.
- Produces (tests): `async fn two_members() -> Two` in `api.rs`, `struct Two { app: Router, st: laklak_server::St, data: std::path::PathBuf, owner: String, sid: Id, general: Id, voice: Id, bob: String, bob_id: Id }` — later tasks reuse it.

- [ ] **Step 0: Create the worktree**

```bash
cd W:/Projects/laklak && git checkout main && git pull && git log --oneline -1   # must be at or after "Release 0.14.0"
git worktree add ../laklak-track-b -b track-b-channels main
cd ../laklak-track-b
```

- [ ] **Step 1: Write the migration**

```sql
-- Channel types (#18), slow mode (#21), bot trap (#27); removed link previews (#23).
ALTER TABLE channels ADD COLUMN channel_type TEXT NOT NULL DEFAULT 'text';
ALTER TABLE channels ADD COLUMN slow_mode INTEGER NOT NULL DEFAULT 0;
ALTER TABLE channels ADD COLUMN bot_trap INTEGER NOT NULL DEFAULT 0;
ALTER TABLE message_embeds ADD COLUMN suppressed INTEGER NOT NULL DEFAULT 0;
-- Read-only channels were announcements; read_only stays set and keeps enforcing, so nobody's rights change.
UPDATE channels SET channel_type = 'announcement' WHERE read_only = 1 AND kind = 'text';
```

- [ ] **Step 2: Write the failing test**

Add the `two_members()` helper (copy the `Config` of `open_signup_confirms_email` with `registration: Registration::Invite`, `smtp_url: None`, `smtp_from: None`; register `alice` (owner), create space "Circuit Biscuit", find `general` (name `"general"`) and `voice` (first `kind == "voice"`), make an invite, register `bob` with it). Then:

```rust
#[tokio::test]
async fn channel_types() {
    let t = two_members().await;
    let post = async |tok: &str, ch: Id| call(&t.app, "POST", &format!("/api/channels/{ch}/messages"), Some(tok), Some(json!({"content": "hi"}))).await;
    let create = async |body: Value| call(&t.app, "POST", &format!("/api/spaces/{}/channels", t.sid), Some(&t.owner), Some(body)).await;
    // Rules: read-only.
    let (s, rules) = create(json!({"name": "rules", "kind": "text", "channel_type": "rules"})).await;
    assert_eq!(s, StatusCode::OK, "{rules}");
    assert_eq!((rules["channel_type"].as_str(), rules["read_only"].as_bool()), (Some("rules"), Some(true)));
    let rules_id = rules["id"].as_i64().unwrap();
    assert_eq!(post(&t.bob, rules_id).await.0, StatusCode::FORBIDDEN);
    // Announcement: @everyone may not send, the owner may.
    let (_, news) = create(json!({"name": "news", "kind": "text", "channel_type": "announcement"})).await;
    let news_id = news["id"].as_i64().unwrap();
    assert_eq!(news["read_only"], json!(false));
    let everyone = news["overwrites"].as_array().unwrap().iter().find(|o| o["id"].as_i64() == Some(t.sid)).expect("@everyone overwrite");
    assert_ne!(everyone["deny"].as_u64().unwrap() & perm::SEND_MESSAGES, 0);
    assert_eq!(post(&t.bob, news_id).await.0, StatusCode::FORBIDDEN);
    assert_eq!(post(&t.owner, news_id).await.0, StatusCode::OK);
    // Back to text: bob posts again.
    let (s, _) = call(&t.app, "PATCH", &format!("/api/channels/{news_id}"), Some(&t.owner), Some(json!({"channel_type": "text"}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(post(&t.bob, news_id).await.0, StatusCode::OK);
    // Rules → Announcement drops read-only (else roles allowed in Permissions still couldn't post).
    let (_, ann) = call(&t.app, "PATCH", &format!("/api/channels/{rules_id}"), Some(&t.owner), Some(json!({"channel_type": "announcement"}))).await;
    assert_eq!((ann["channel_type"].as_str(), ann["read_only"].as_bool()), (Some("announcement"), Some(false)));
    assert_eq!(post(&t.bob, rules_id).await.0, StatusCode::FORBIDDEN);
    // Only text channels have a type.
    assert_eq!(create(json!({"name": "Hall", "kind": "voice", "channel_type": "rules"})).await.0, StatusCode::BAD_REQUEST);
    let (s, _) = call(&t.app, "PATCH", &format!("/api/channels/{}", t.voice), Some(&t.owner), Some(json!({"channel_type": "rules"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Review focus 3: a migrated announcement (read_only=1, type set by 0014) saved with the same type keeps its rules.
    let (_, old) = create(json!({"name": "old-news", "kind": "text"})).await;
    let old_id = old["id"].as_i64().unwrap();
    call(&t.app, "PATCH", &format!("/api/channels/{old_id}"), Some(&t.owner), Some(json!({"read_only": true}))).await;
    sqlx::query("UPDATE channels SET channel_type = 'announcement' WHERE id = ?").bind(old_id).execute(&t.st.db).await.unwrap();
    let (_, same) = call(&t.app, "PATCH", &format!("/api/channels/{old_id}"), Some(&t.owner), Some(json!({"name": "old-news", "channel_type": "announcement"}))).await;
    assert_eq!((same["read_only"].as_bool(), same["overwrites"].as_array().map(Vec::len)), (Some(true), Some(0)));
    let _ = std::fs::remove_dir_all(&t.data);
}
```

- [ ] **Step 3: Run it to see it fail**

Run: `cargo test -p laklak-server --test api channel_types`
Expected: FAIL on the first `channel_type` assertion (the test is JSON-only, so it compiles; the server ignores the unknown field and answers `channel_type: null`).

- [ ] **Step 4: Proto fields** as in Interfaces. Fix the two `Channel { .. }` literals (proto test helper, `sidebar.rs` test `ch`) with `channel_type: ChannelType::Text, slow_mode: 0, bot_trap: false`, and the `CreateChannel { .. }` literal in `modals.rs` (`channel_type: ChannelType::Text` for now; Task 2 replaces it). `EditChannel`'s `UpdateChannel { .. }` literal lists every field: end it with `..Default::default()` instead of adding `channel_type: None`, so Tasks 3 and 4 adding `slow_mode`/`bot_trap` don't break the app build. The 0.14.0 Duplicate channel `CreateChannel` literal in `menu.rs` `channel_menu` (`CreateChannel` has no `Default`) copies the type: `channel_type: c.channel_type`. Add `ChannelType` to the `laklak_proto` imports of `sidebar.rs` (the test module sees it through `use super::*`), `modals.rs` and `menu.rs`.

- [ ] **Step 5: Server row mapping.** `channel_select!` adds `channel_type, slow_mode, bot_trap` after `read_only`; `ChannelRow` gets `channel_type: String, slow_mode: i64, bot_trap: bool`; `into_channel` maps with `from_s(&self.channel_type)` and `self.slow_mode as u32`.

- [ ] **Step 6: `apply_type` and its two callers in `spaces.rs`.**
  - `apply_type(st, id, space, from, to)`: `UPDATE channels SET channel_type = ?` (`db::to_s(to)`); Rules → also `read_only = 1`; Text and Announcement → `read_only = 0` (a migrated announcement keeps `read_only = 1` because `update_channel` never calls this for an unchanged type; see below). Announcement also upserts the @everyone overwrite (`target_id = space`, `kind = 'role'`): `INSERT … VALUES (?, ?, 'role', 0, SEND) ON CONFLICT (channel_id, target_id) DO UPDATE SET deny = deny | SEND, allow = allow & ~SEND`. Leaving Announcement (`from == Announcement`, `to != Announcement`): `UPDATE channel_overwrites SET deny = deny & ~SEND WHERE channel_id = ? AND target_id = ?`, then `DELETE FROM channel_overwrites WHERE channel_id = ? AND target_id = ? AND allow = 0 AND deny = 0` (as `set_overwrite` does for an empty overwrite). Doc comment: "Rules are read-only; announcements deny Send messages to @everyone (roles get it back in Permissions); text undoes both."
  - `create_channel`: `req.channel_type != Text && req.kind != ChannelKind::Text` → `bad("only text channels have a type")`; after the overwrites insert, `if req.channel_type != ChannelType::Text { apply_type(&st, id, space, ChannelType::Text, req.channel_type).await? }`.
  - `update_channel`: before the `match ch.kind`, reject `req.channel_type.is_some()` unless `ch.kind == Text && ch.space_id.is_some()` with `bad("only text channels in a space have a type, slow mode or bot trap")` (Tasks 3 and 4 add their fields to this same condition). After the `read_only` block: `if let Some(t) = req.channel_type.filter(|&t| t != ch.channel_type) { apply_type(&st, id, ch.space_id.unwrap_or_default(), ch.channel_type, t).await? }` (`update_channel` has no `space` variable; the check above guarantees `space_id` is set) — the same-type filter is review focus 3.

- [ ] **Step 7: Run the tests**

Run: `cargo test -p laklak-proto -p laklak-server -p laklak-app` — Expected: PASS (all, including `channel_types` and `full_flow`).

- [ ] **Step 8: CHANGELOG** (`### For people who run or build Laklak`):

```markdown
- **Database migration 0014** runs on start: channels get a type (`text`, `announcement`, `rules`), slow mode and a bot trap switch; link previews can be removed. Channels that were read-only become announcement channels and keep who can post in them. `CreateChannel` takes `channel_type`; `UpdateChannel` takes `channel_type`, `slow_mode` (0–21600 seconds) and `bot_trap`.
```

- [ ] **Step 9: Commit**

```bash
git add -A && git commit -m "Channel types: announcement and rules (server)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Channel types in the app (#18)

Board: **FixChannels** ("Icons (#18)", "In the list", "Creating one").

**Files:**
- Modify: `crates/app/src/ui/icons.rs` (megaphone path, new `book`, new `channel_icon`)
- Modify: `crates/app/src/ui/sidebar.rs:13-27,46,238,276-285` (sort key, row key, row icon)
- Modify: `crates/app/src/ui/chat.rs:148-153` (header icon), `crates/app/src/ui/embed.rs:106-111` (card label/icon)
- Modify: `crates/app/src/ui/modals.rs:346-520` (`CreateChannel`, `EditChannel`)
- Modify: `crates/app/src/store.rs:818-841` (`open_space`, `first_text_channel`)
- Modify: `crates/app/src/ui/composer.rs:583` (locked bar: "I've read it")
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `ChannelType`, `Channel.channel_type`, `CreateChannel.channel_type`, `UpdateChannel.channel_type` (Task 1).
- Produces: `pub fn channel_icon(c: &Channel) -> &'static str` (icons.rs); `pub fn first_text_channel(chans: &[Channel], ty: Option<ChannelType>) -> Option<Id>` (store.rs, signature change; `None` = any text channel, today's behaviour); `fn sort_key(c: &Channel) -> (u8, i32, Id)` (sidebar.rs).

- [ ] **Step 1: Write the failing test** in `sidebar.rs` tests (helper `ch` already sets `channel_type: Text` since Task 1):

```rust
#[test]
fn rules_and_announcements_lead_their_category() {
    use ChannelKind::*;
    let typed = |id, pos, t| Channel { channel_type: t, ..ch(id, Text, pos, Some(10)) };
    let v = [ch(10, Category, 0, None), ch(11, Text, 0, Some(10)), typed(12, 1, ChannelType::Announcement),
             ch(13, Voice, 2, Some(10)), typed(14, 3, ChannelType::Rules)];
    let ids: Vec<Id> = ordered_channels(&v).iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![10, 14, 12, 11, 13]);
}
```

- [ ] **Step 2: Run it** — `cargo test -p laklak-app rules_and_announcements` — Expected: FAIL (order `[10, 11, 12, 14, 13]`).

- [ ] **Step 3: `sort_key`** = (rank, position, id) with rank Rules 0, Announcement 1, other text 2, Voice 3. Use it in all three `sort_by_key` calls (`ordered_channels` twice, `plan_move` once) so drag and drop agrees with the list. Add `c.channel_type, c.bot_trap` to the `<For>` key at `sidebar.rs:238`.

- [ ] **Step 4: Run** — `cargo test -p laklak-app` — Expected: PASS (`drops` unchanged).

- [ ] **Step 5: Icons.** Replace `"megaphone"` with the board's paths `["m3 11 18-5v12L3 14v-3z", "M11.6 16.8a3 3 0 1 1-5.8-1.6"]`; add `"book" => ["M4 19.5A2.5 2.5 0 0 1 6.5 17H20", "M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z", "M9 7h7"]`. `channel_icon`: Voice → `"speaker"`, DM/group DM → `"at"`, Rules → `"book"`, Announcement or `read_only` → `"megaphone"`, else `"hash"`. Use it in `ChannelRow`, the chat header `icon` closure and `ChannelCard`. `ChannelCard` labels: Rules → `"Rules channel"`, Announcement/read-only → `"Announcement channel"` (unchanged).

- [ ] **Step 6: Create channel dialog** (board "Creating one"). Heading stays `"Create channel"`; above the name field a small caps label `"Channel type"` and four radio rows (existing `.kind-pick` / `.kind` markup) with these exact texts:
  - `"Text"` / `"Messages, images, GIFs, links"` (icon `hash`)
  - `"Voice"` / `"Talk, video, screen share"` (icon `speaker`)
  - `"Announcement"` / `"Only roles you pick can post. Others read and react."` (icon `megaphone`)
  - `"Rules"` / `"Read-only. New members see it first and tap “I've read it”."` (icon `book`)
  The pick is one `RwSignal<(ChannelKind, ChannelType)>`. Remove the `read_only` checkbox and its follow-up PATCH. Send `channel_type` in `CreateChannel`. After create: Announcement opens `Modal::ChannelPermissions(id)` (as Private does: that's where roles get Send messages back); text-like types `open_channel(id)`. Name field, slug hint and Private checkbox stay.

- [ ] **Step 7: Edit channel dialog.** For `c.kind == Text && c.space_id.is_some()` replace the read-only checkbox with `<label>"Channel type"<select>` options `"Text"`, `"Announcement"`, `"Rules"`, preselected from `c.channel_type`. `UpdateChannel` sends `channel_type: Some(t)` only when it differs from `c.channel_type`, and no longer sends `read_only`.

- [ ] **Step 8: New members land in Rules.** `first_text_channel(chans, ty)` keeps its ordering and also filters `ty.is_none_or(|t| c.channel_type == t)`. `open_space`: `remembered … .or_else(|| first_text_channel(&chans, Some(ChannelType::Rules))).or_else(|| first_text_channel(&chans, None))` (the fallback stays today's "first text channel of any type", so a space whose text channels are all announcements still opens one) with `// ponytail: "first visit" = nothing remembered on this device; an old member on a new device sees Rules once.` In the composer's locked bar, when the channel is Rules and `first_text_channel(&space channels, Some(ChannelType::Text))` is `Some(t)`, add `<button class="btn primary small">"I've read it"</button>` that calls `open_channel(t)` (no plain text channel: no button).

- [ ] **Step 9: Checks** — `cargo test -p laklak-app` PASS; `cargo check -p laklak-app --target wasm32-unknown-unknown` clean; web build OK. Manual (preview recipe): create one of each type and compare with FixChannels (megaphone and book icons, Rules then Announcement on top of their category, dialog copy); as bob (second browser profile or a fresh device: clear `laklak.last.*` in localStorage) open the space and land in Rules, press "I've read it" and land in the first text channel.

- [ ] **Step 10: CHANGELOG** (`### Added`):

```markdown
- **Announcement and Rules channels.** Creating a channel now offers Text, Voice, Announcement and Rules. In an announcement channel only the roles you pick can post (Permissions opens right after); everyone else reads and reacts. A rules channel is read-only, new members land there first, and "I've read it" takes them on to the chat. Both sit at the top of their category, with a real megaphone and a book for icons. Read-only channels you already have are announcement channels now and work as before.
```

- [ ] **Step 11: Commit** — `git commit -m "Channel types: dialogs, icons, Rules first (app)"` + attribution line.

---

### Task 3: Slow mode (#21)

**Files:**
- Modify: `crates/proto/src/lib.rs` (`UpdateChannel`, new fn next to `id_time` ~:21, its test)
- Modify: `crates/server/src/messages.rs:190-235` (`send`), `crates/server/src/spaces.rs` (`update_channel`)
- Modify: `crates/app/src/ui/modals.rs` (`EditChannel`), `crates/app/src/ui/composer.rs` (`Composer`)
- Test: `crates/server/tests/api.rs` (`slow_mode`), proto unit test
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `Channel.slow_mode` (Task 1), `two_members()`.
- Produces: `pub fn slow_mode_wait(slow_mode_secs: u32, last_own: Option<Id>, now: Millis) -> u64` (proto; ms left, 0 = may post); `UpdateChannel.slow_mode: Option<u32>`; `pub const SLOW_MODES: [(u32, &str); 8]` in `modals.rs`; server error code `"slow_mode"` (429 with `retry_after_ms`).

- [ ] **Step 1: Failing tests.** Proto:

```rust
#[test]
fn slow_mode_waits() {
    let last = 7_000 << 10; // posted at EPOCH_MS + 7 s
    assert_eq!(slow_mode_wait(30, Some(last), EPOCH_MS + 17_000), 20_000);
    assert_eq!(slow_mode_wait(30, Some(last), EPOCH_MS + 40_000), 0);
    assert_eq!((slow_mode_wait(0, Some(last), EPOCH_MS + 7_001), slow_mode_wait(30, None, EPOCH_MS)), (0, 0));
}
```

Server `slow_mode` (uses `two_members()`):
- bob `PATCH /api/channels/{general}` `{"slow_mode": 60}` → 403; owner → 200 and `slow_mode == 60`.
- owner `PATCH` `{"slow_mode": 21601}` → 400; `PATCH /api/channels/{voice}` `{"slow_mode": 5}` → 400.
- bob posts `{"content":"one","nonce":"s1"}` → 200 (keep `id`); bob posts `{"content":"two"}` → 429 with `code == "slow_mode"` and `0 < retry_after_ms <= 60000`.
- Review focus 1: bob posts `{"content":"one","nonce":"s1"}` again → 200 with the same `id`.
- owner posts twice → 200, 200 (Manage messages is exempt).

- [ ] **Step 2: Run** — `cargo test -p laklak-proto slow_mode_waits; cargo test -p laklak-server --test api slow_mode` — Expected: FAIL (missing fn / field).

- [ ] **Step 3: Implement.**
  - `slow_mode_wait`: `slow*1000 - (now - id_time(last))`, clamped at 0; 0 when `slow == 0` or `last` is `None`.
  - `update_channel`: add `req.slow_mode.is_some()` to Task 1's text-channel condition; `Some(n)` with `n > 21_600` → `bad("slow mode is 0 to 21600 seconds")`; else `UPDATE channels SET slow_mode = ?`.
  - `send`: after the nonce-retry block and before `take_send_budget`: when `acc.ch.slow_mode > 0 && !acc.has(perm::MANAGE_MESSAGES)`, read `SELECT MAX(id) FROM messages WHERE channel_id = ? AND author_id = ? AND kind = 'default'` (`Option<Id>`; without the `kind` filter bob's own "joined the space" note in `general`, authored by him via `post_system`, makes his first post a 429 and the test fails), and if `slow_mode_wait(…, now_ms()) > 0` return `ApiErr { status: TOO_MANY_REQUESTS, msg: format!("slow mode is on: wait {} s", wait.div_ceil(1000)), retry_after_ms: Some(wait), code: Some("slow_mode") }`. Comment: `// ponytail: two sends racing in the same instant can both pass; a per-channel lock if anyone abuses it.`

- [ ] **Step 4: Run** — same commands — Expected: PASS.

- [ ] **Step 5: App.**
  - `modals.rs`: `pub const SLOW_MODES: [(u32, &str); 8] = [(0, "Off"), (5, "5 seconds"), (10, "10 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (900, "15 minutes"), (3600, "1 hour")];` In `EditChannel` (text channels in a space) `<label>"Slow mode"<select>` from it, preselected; send `slow_mode: Some(v)` only when changed.
  - `composer.rs`: a `now` signal ticked every second by `set_interval_with_handle` (cleared `on_cleanup`, as in `call.rs:158`) only while the channel has slow mode. `wait = slow_mode_wait(c.slow_mode, newest own confirmed message id in s.logs (id < PENDING_BASE, kind == MessageKind::Default, same as the server), now)`. In the `.typing` row, right-aligned `<span class="slow-mode">`: `format!("Slow mode: {label}")` when `wait == 0` (label from `SLOW_MODES`, else `format!("{n} seconds")`), `format!("Slow mode: wait {}s", wait.div_ceil(1000))` while waiting. For people without Manage messages, `send()` with `wait > 0` keeps the text and toasts `format!("Slow mode: you can send again in {}s.", wait.div_ceil(1000))` (error = false).

- [ ] **Step 6: Checks** — tests PASS, wasm check clean, web build OK. Manual: set 30 seconds on a channel, post as admin (label shows, no countdown block for Manage messages), post as bob via curl twice (second gets 429 "slow mode is on: wait …").

- [ ] **Step 7: CHANGELOG** (`### Added`):

```markdown
- **Slow mode.** Edit channel › Slow mode makes people wait between messages, from 5 seconds to an hour; the message box shows how long is left. People with Manage messages aren't slowed down.
```

and under `### For people who run or build Laklak`:

```markdown
- **Slow mode answers 429** with `code: "slow_mode"` and `retry_after_ms` when someone posts too soon. Older apps show the message as an error.
```

- [ ] **Step 8: Commit** — `git commit -m "Slow mode"` + attribution line.

---

### Task 4: Bot trap on the server (#27)

**Files:**
- Modify: `crates/server/src/spaces.rs:678-732` (`ban` → `ban_member`), `update_channel`
- Modify: `crates/server/src/messages.rs:190-205` (`send`)
- Modify: `crates/proto/src/lib.rs` (`UpdateChannel`)
- Test: `crates/server/tests/api.rs` (`bot_trap`)

**Interfaces:**
- Consumes: `Channel.bot_trap` (Task 1), `two_members()`.
- Produces: `pub async fn ban_member(st: &St, space: Id, target: Id, reason: &str, delete_secs: u64) -> R<()>` (spaces.rs: insert/update the ban row, `remove_from_space` if a member, purge their messages in the space from the last `delete_secs`); `UpdateChannel.bot_trap: Option<bool>`.

- [ ] **Step 1: Failing test `bot_trap`** (uses `two_members()`):
  - owner creates text channel `dont-post-here`; bob `PATCH {"bot_trap": true}` → 403; owner → 200, `bot_trap == true`; `PATCH /api/channels/{voice} {"bot_trap": true}` → 400.
  - bob posts "hello" in `general` → 200 (keep `hello_id`).
  - Review focus 2: owner `PUT /api/channels/{trap}/permissions/{bob_id}` `{"kind":"member","allow":0,"deny":perm::SEND_MESSAGES}`; bob posts in trap → 403; `GET /api/spaces/{sid}/bans` → empty. Owner `DELETE` that overwrite.
  - Manage messages is safe: owner creates role `{"name":"Mods","permissions": perm::MANAGE_MESSAGES | perm::SEND_MESSAGES}`, adds it to bob; bob posts in trap → 200; bans still empty; owner removes the role.
  - Owner posts in trap → 200.
  - bob posts in trap → 403; bans list has one entry `{"user_id": bob_id, "reason": "Bot trap: posted in #dont-post-here"}`; owner `GET /api/channels/{general}/messages` has no `hello_id`; bob `GET /api/channels/{general}/messages` → 404 (not a member).

- [ ] **Step 2: Run** — `cargo test -p laklak-server --test api bot_trap` — Expected: FAIL.

- [ ] **Step 3: Implement.**
  - Move the body of `ban` after its permission/rank checks into `ban_member`; `ban` calls it with `req.reason` (trimmed, 512 chars) and `req.delete_message_secs.min(7 * 86_400)`. Behaviour of `PUT …/bans/{user}` unchanged.
  - `update_channel`: add `req.bot_trap.is_some()` to the text-channel condition; `UPDATE channels SET bot_trap = ?`.
  - `send`: right after the `can_post()` check (so people who can't post get the normal 403): `if let Some(space) = acc.ch.space_id.filter(|_| acc.ch.bot_trap && !acc.has(perm::MANAGE_MESSAGES))` (`send` has no `space` variable; only space text channels can be traps) → `ban_member(&st, space, me, &format!("Bot trap: posted in #{}", acc.ch.name), 3600).await?` then `return Err(forbidden("you were banned from this space"))`. Nothing is stored.

- [ ] **Step 4: Run** — `cargo test -p laklak-proto -p laklak-server -p laklak-app` — Expected: PASS (the old ban path in `full_flow` too; the app still builds because `EditChannel`'s `UpdateChannel` literal ends in `..Default::default()` since Task 1).

- [ ] **Step 5: Commit** — `git commit -m "Bot trap (server): ban whoever posts"` + attribution line. (CHANGELOG entry comes with the app side in Task 5, which ships in the same release.)

---

### Task 5: Bot trap in the app (#27)

Board: **FeatBotTrap** (sections 1–4).

**Files:**
- Modify: `crates/app/src/ui/modals.rs` (`EditChannel`, `Confirm`), `crates/app/src/store.rs:264-291,756-763` (`Modal::Confirm`, `confirm`)
- Modify: `crates/app/src/ui/settings.rs:582` (`switch` → `pub(super)`)
- Modify: `crates/app/src/ui/sidebar.rs` (`ChannelRow` icon), `crates/app/src/ui/chat.rs` (header icon, banner in `ChatPane`, `ChannelStart`)
- Modify: `crates/app/src/ui/composer.rs` (placeholder, confirm before sending)
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Consumes: `Channel.bot_trap`, `UpdateChannel.bot_trap` (Task 4), `channel_icon` (Task 2).
- Produces: `Modal::Confirm { title, body, ok, action, focus_cancel: bool }`; `Store::confirm_risky(&self, title: &str, body: &str, ok: &str, f: impl Fn() + Send + Sync + 'static)` (same as `confirm` with Cancel focused).

- [ ] **Step 1: Edit channel › Bot trap** (text channels in a space): `settings::switch("Bot trap", "Anyone who posts here is banned right away.", …)` bound to a local signal; while on, two fixed lines under it: muted `"What happens"` / `"Ban and delete their messages from the last hour."` and muted `"Who is safe"` / `People with the <b>"Manage messages"</b> permission are never caught.` Send `bot_trap: Some(v)` only when changed.

- [ ] **Step 2: What members see.** Everywhere `channel_icon` is shown for a channel with `bot_trap` (sidebar row, chat header), wrap it as `<span class="ch-icon">{icon}<i class="trap-mark">"!"</i></span>`. In `ChatPane`, above `.messages`, when the channel is a trap: `<div class="trap-banner"><Icon name="warn"/><span><b>"Don't post here."</b><br/>{format!("This channel catches spam bots. Posting gets you banned from {space}.")}</span></div>`. `ChannelStart` sub-line for a trap channel: `"No messages. That's how it should look."`. Composer placeholder for a trap channel: `"Posting here bans you"`. Mods with Manage messages see all of this too.

- [ ] **Step 3: Pressing Enter.** In `composer.rs`, `fn trap_guard(channel: Id, f: impl Fn() + Send + Sync + 'static)`: for a trap channel and no Manage messages, `s.confirm_risky("Post anyway? You'll be banned.", &format!("This channel catches spam bots. Posting bans you from {space} and deletes your messages from the last hour."), "Post and get banned", f)`; otherwise `f()`. Route the Enter key, the phone send button and the GIF pick through it. `Confirm` puts `autofocus` on Cancel when `focus_cancel` (the existing `confirm` passes `false`).

- [ ] **Step 4: Checks** — `cargo test -p laklak-app` PASS, wasm check clean, web build OK. Manual against FeatBotTrap: switch on in Edit channel (lines appear), list mark, banner, empty-state line, placeholder; as admin Enter posts without asking; as a member without Manage messages Enter asks with Cancel focused (a second Enter cancels); "Post and get banned" bans and the space disappears; Space settings › Bans shows "Bot trap: posted in #dont-post-here".

- [ ] **Step 5: CHANGELOG** (`### Added`, and the operator note):

```markdown
- **Bot trap.** Edit channel › Bot trap turns a channel into a trap for spam bots: whoever posts there is banned at once and their messages from the last hour are deleted. People with Manage messages are never caught. The channel gets a warning mark, a banner and a warning in the message box, and the app asks before you post. Catches show in Space settings › Bans, where Unban works as usual.
```

```markdown
- **Older apps and the bot trap:** apps from before this release (Android until its next update) show no warning in a trap channel, so their users are banned without being asked first. Name and describe trap channels so nobody posts by mistake.
```

- [ ] **Step 6: Commit** — `git commit -m "Bot trap (app): mark, banner, ask before posting"` + attribution line.

---

### Task 6: Remove link preview (#23)

**Files:**
- Modify: `crates/server/src/messages.rs` (new handler after `edit`), `crates/server/src/embeds.rs:80-103` (`refresh_inner`), `crates/server/src/lib.rs:518-525` (route)
- Modify: `crates/app/src/ui/menu.rs` (`message_menu`)
- Test: `crates/server/tests/api.rs` (`suppress_embeds`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: `message_embeds.suppressed` (Task 1 migration), `two_members()`.
- Produces: `DELETE /api/channels/{id}/messages/{mid}/embeds` → `messages::suppress_embeds(State, Auth, Path<(Id, Id)>) -> R<StatusCode>` (204).

- [ ] **Step 1: Failing test `suppress_embeds`**: bob posts `https://static.klipy.com/ii/x/cat.gif` in `general` (a KLIPY link previews without network); poll `GET …/messages` (≤ 50 × 100 ms) until that message has 1 embed. Owner `DELETE …/messages/{mid}/embeds` → 403 (author only, also for moderators); bob → 204; `GET` → `embeds == []`; `SELECT suppressed FROM message_embeds WHERE message_id = ?` → 1. Review focus 4: bob `PATCH` the message to `"https://static.klipy.com/ii/x/cat.gif again"`, sleep 500 ms, `GET` → still `[]`. `DELETE` on a message in another channel id → 404.

- [ ] **Step 2: Run** — `cargo test -p laklak-server --test api suppress_embeds` — Expected: FAIL (405 / no route).

- [ ] **Step 3: Implement.** `suppress_embeds`: `messaging_access`, `db::message(ch, mid)` (404), author check → `forbidden("only the author can remove a link preview")`; upsert `message_embeds (message_id, data, suppressed) VALUES (?, '[]', 1) ON CONFLICT (message_id) DO UPDATE SET data = '[]', suppressed = 1`; broadcast `Event::MessageUpdate` to the audience. `refresh_inner`: first thing, `SELECT suppressed FROM message_embeds WHERE message_id = ?` → if 1, `return Ok(())`; and its upsert (embeds.rs:92) gets `… DO UPDATE SET data = excluded.data WHERE message_embeds.suppressed = 0`, so a refresh already fetching when the author removes the preview can't write it back. Route in `lib.rs` next to the `{mid}` route: `.route("/api/channels/{id}/messages/{mid}/embeds", delete(messages::suppress_embeds))`.

- [ ] **Step 4: Run** — `cargo test -p laklak-server` — Expected: PASS.

- [ ] **Step 5: App.** In `message_menu`, for `mine && !m.embeds.is_empty()`, after "Copy Text": `"Remove Link Preview"` → `api::act("DELETE", &format!("/api/channels/{channel}/messages/{id}/embeds"))`, `store().error(e)` on failure (the MessageUpdate redraws it). Wasm check, web build; manual: post a YouTube link, remove the preview, edit the message, preview stays gone.

- [ ] **Step 6: CHANGELOG** (`### Added`):

```markdown
- **Remove a link preview.** Right-click your own message › Remove Link Preview hides its previews for good, also after you edit it.
```

- [ ] **Step 7: Commit** — `git commit -m "Remove link preview"` + attribution line.

---

### Task 7: Copy message link (#24)

**Files:**
- Modify: `crates/app/src/util.rs:236-283` (link parsing + tests)
- Modify: `crates/app/src/markdown.rs:463-468` (message links jump in the app), `crates/app/src/ui/chat.rs:658` (embed filter)
- Modify: `crates/app/src/store.rs:1557-1559` (opening the app from a link)
- Modify: `crates/app/src/ui/menu.rs` (`message_menu`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces: `fn split_channel_link(url: &str) -> Option<(&str, Id, Option<Id>)>` (space part is digits or `@me`); `pub fn channel_link(url: &str) -> Option<Id>` (unchanged meaning: only links **without** a message); `pub fn message_link(url: &str) -> Option<(Id, Id)>` (channel, message; same base rule as `channel_link`); `pub fn take_channel_path() -> Option<(Id, Option<Id>)>`.

- [ ] **Step 1: Failing test** — in `util::tests::emoticons_and_links` (review focus 5), replace the three existing `split_channel_link` asserts with:

```rust
assert_eq!(split_channel_link("https://a.b/laklak/channels/1/22"), Some(("https://a.b/laklak", 22, None)));
assert_eq!(split_channel_link("/channels/1/22/"), Some(("", 22, None)));
assert_eq!(split_channel_link("https://a.b/channels/1/22/333"), Some(("https://a.b", 22, Some(333))));
assert_eq!(split_channel_link("https://a.b/channels/@me/22/333"), Some(("https://a.b", 22, Some(333))));
assert_eq!(split_channel_link("https://a.b/channels/x/22"), None);
assert_eq!(split_channel_link("https://a.b/channels/1/22/x"), None);
```

- [ ] **Step 2: Run** — `cargo test -p laklak-app emoticons_and_links` — Expected: FAIL (tuple arity).

- [ ] **Step 3: Implement** as in Interfaces. `channel_link` returns `None` when a message id is present (so message links get no channel card). `channel_links` unchanged.

- [ ] **Step 4: Run** — `cargo test -p laklak-app` — Expected: PASS.

- [ ] **Step 5: Wire it up.**
  - `message_menu`: before "Copy Message ID", `"Copy Message Link"` → `util::copy_text(&format!("{}/channels/{}/{channel}/{id}", util::link_base(), space.map_or("@me".into(), |s| s.to_string())))` and `store().toast("Message link copied", false)`.
  - `markdown.rs` `Inline::Link` with no label: if `message_link(&url)` names a channel we have, render the same `<a class="link">` but `on:click` calls `crate::store::jump_to(ch, mid)` instead of `open_url`.
  - `chat.rs:658`: also drop embeds whose `message_link(&e.url)` is `Some` (our own page would preview as "Laklak").
  - `store.rs:1557`: `take_channel_path()` → `Some((ch, None))` opens the channel, `Some((ch, Some(m)))` calls `jump_to(ch, m)`.
  - Desktop deep links stay out (spec).

- [ ] **Step 6: Checks** — wasm check, web build. Manual: copy a message link, paste it in another channel (plain link, click jumps and highlights), open it in a new tab (lands on the message), copy one from a DM (`/@me/`) and open it.

- [ ] **Step 7: CHANGELOG** (`### Added`):

```markdown
- **Copy a link to a message.** Right-click a message › Copy Message Link. Clicking the link in a chat, or opening it in a browser, goes straight to the message.
```

- [ ] **Step 8: Commit** — `git commit -m "Copy message link"` + attribution line.

---

### Task 8: GIFs stay still (#25)

**Files:**
- Modify: `crates/app/Cargo.toml` (web-sys feature `CanvasRenderingContext2d`)
- Modify: `crates/app/src/ui/embed.rs` (new `is_animated`, `StillImage`; `EmbedKind::Image` arm)
- Modify: `crates/app/src/ui/chat.rs:799-808` (`AttachmentView` image)
- Modify: `crates/app/src/store.rs` (`Settings` `// channels` block + `Default`)
- Modify: `crates/app/src/ui/settings.rs:676` (Appearance › Message display)
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Produces: `Settings.gif_autoplay: bool` (default `false`); `pub fn is_animated(url: &str) -> bool` (path, query stripped, ends in `.gif` or `.webp`, case-insensitive); `#[component] pub fn StillImage(src: String, class: &'static str, #[prop(optional)] width: Option<u32>, #[prop(optional)] height: Option<u32>) -> impl IntoView` (click opens `Modal::Image(src)`).

- [ ] **Step 1: Failing test** in `embed.rs`:

```rust
#[cfg(test)]
mod tests {
    #[test]
    fn animated() {
        assert!(super::is_animated("https://static.klipy.com/ii/a/cat.webp"));
        assert!(super::is_animated("/files/tok/Party.GIF?x=1"));
        assert!(!super::is_animated("https://x.org/a.png"));
        assert!(!super::is_animated("https://x.org/gif"));
    }
}
```

- [ ] **Step 2: Run** — `cargo test -p laklak-app animated` — Expected: FAIL.

- [ ] **Step 3: Implement `is_animated`**, run again — PASS.

- [ ] **Step 4: `StillImage`.** When `gif_autoplay` is on or `!is_animated(&src)`: the plain `<img loading="lazy" referrerpolicy="no-referrer">` both callers have today. Otherwise `<span class="gif-still" on:mouseenter=play on:mouseleave=stop>`: while playing the `<img>`, else a `<canvas class=class>` (width/height styles as the img) with `<span class="gif-badge">"GIF"</span>`. The canvas gets the first frame by loading an `HtmlImageElement` (referrer policy `no-referrer`) and `draw_image_with_html_image_element` on load, sizing the canvas to the natural size (drawing a cross-origin image is fine; nothing reads pixels back). Click on either opens `Modal::Image(src)`, which plays it (the phone path). `// ponytail: stills load every GIF on the page eagerly; lazy-load them if long histories get slow.` Use it in `EmbedView` (`EmbedKind::Image`) and `AttachmentView` (image attachments).

- [ ] **Step 5: Setting.** `Settings` `// channels` block: `pub gif_autoplay: bool` (default `false`). Appearance, after "Show link previews": `switch("Play GIFs automatically", "When off, GIFs in chat stay still until you point at them or open them.", …)`.

- [ ] **Step 6: Checks** — tests PASS, wasm check, web build. Manual: send a GIF from the picker and upload a .gif: both show a still with the GIF badge, play on hover, play in the viewer on click; turn the setting on and they play right away.

- [ ] **Step 7: CHANGELOG** (`### Changed`):

```markdown
- **GIFs stay still** in chat until you point at them or open them. Settings › Appearance › Play GIFs automatically brings back the old way.
```

- [ ] **Step 8: Commit** — `git commit -m "GIFs stay still until hovered"` + attribution line.

---

### Task 9: Favorites (#20)

**Files:**
- Modify: `crates/app/src/store.rs` (`Settings` `// channels` block, `Default`, notify decision ~:1645-1653, tests)
- Modify: `crates/app/src/ui/sidebar.rs:213-266` (`SpaceChannels`)
- Modify: `crates/app/src/ui/menu.rs` (`channel_menu`)
- Modify: `crates/app/src/ui/settings.rs:728-734` (Notifications)
- Modify: `crates/app/style.css`, `CHANGELOG.md`

**Interfaces:**
- Produces: `Settings.favorites: Vec<Id>` (channel ids, newest last), `Settings.only_favorites_notify: bool` (default `false`); `pub fn rings(st: &Settings, is_dm: bool, mentioned: bool, muted: bool, favorite: bool) -> bool` in `store.rs` (sound + notification decision before "looking at it" and DND).

- [ ] **Step 1: Failing test** — new `#[cfg(test)] mod tests` in `store.rs`:

```rust
#[test]
fn favorites_decide_who_rings() {
    let mut st = Settings::default(); // notify_all = true
    assert!(rings(&st, false, false, false, false));
    st.only_favorites_notify = true;
    assert!(!rings(&st, false, false, false, false), "not a favorite: quiet");
    assert!(rings(&st, false, false, false, true));
    assert!(rings(&st, true, false, false, false), "DMs always");
    assert!(rings(&st, false, true, true, false), "mentions always, even muted");
    assert!(!rings(&st, false, false, true, true), "muted favorite: quiet");
}
```

- [ ] **Step 2: Run** — `cargo test -p laklak-app favorites_decide` — Expected: FAIL.

- [ ] **Step 3: Implement** `rings` = `(is_dm || mentioned || (st.notify_all && (!st.only_favorites_notify || favorite))) && !(muted && !mentioned)` and use it at the notify `if` (favorite = channel id or, for a thread, its `parent_id` in `st.favorites`). Run — PASS.

- [ ] **Step 4: List and menu.**
  - `SpaceChannels`: partition `rows()` into favorites (non-category, non-thread, id in `favorites`) and the rest. When there are favorites, render first a `<div class="category static favorites"><Icon name="star" size=12/><span>"FAVORITES"</span></div>` and their `ChannelRow`s (always shown, collapsed or not), then the existing list without them. Order = the space's own order. `// ponytail: no drag-to-sort for favorites; add if people ask.`
  - `channel_menu`: for space channels that aren't categories or threads, first item `"Add to Favorites"` / `"Remove from Favorites"` toggling the id via `s.update_settings`.
  - Notifications tab, under "Notify me about": `switch("Only favorites notify", "Favorite channels notify you. Others show unread counts quietly; direct messages and @mentions always get through.", …)`.

- [ ] **Step 5: Checks** — tests PASS, wasm check, web build. Manual: star two channels (gold star header on top, gone from their categories), turn on "Only favorites notify", post as bob via curl in a favorite (sound) and a non-favorite (no sound, still unread), mention yourself in the non-favorite (sound).

- [ ] **Step 6: CHANGELOG** (`### Added`):

```markdown
- **Favorites.** Right-click a channel › Add to Favorites puts it at the top of its space. Settings › Notifications › Only favorites notify keeps the other channels quiet: they still show what's unread, and direct messages and @mentions always get through. Saved to your account, so your phone and PC match.
```

- [ ] **Step 7: Commit** — `git commit -m "Favorite channels"` + attribution line.

---

### Task 10: Whole-branch check

**Files:** none new (fixes only).

- [ ] **Step 1:** `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise` — all PASS.
- [ ] **Step 2:** `cargo check -p laklak-app --target wasm32-unknown-unknown` — no errors, no new warnings.
- [ ] **Step 3:** `cd crates/app && NO_COLOR=true trunk build --release` — OK.
- [ ] **Step 4: Migration on real data:** copy `W:/Projects/laklak/laklak-data` to the scratchpad, start the preview recipe with `LAKLAK_DATA` pointing at the copy, check a former read-only channel shows the megaphone and still refuses posts from members without Manage messages.
- [ ] **Step 5:** Read `## Unreleased` in CHANGELOG.md once through: every entry has its bold lead phrase, operator lines are under `### For people who run or build Laklak`, and the What's new popup (Milestone 0) renders it in the preview.
- [ ] **Step 6:** If anything changed, commit `Track B: fixes from the branch check` + attribution line. Then superpowers:finishing-a-development-branch.
