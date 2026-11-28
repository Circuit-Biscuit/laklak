# Track A — Voice and streams Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship tester items #2 (watch on demand), #5b (someone is watching you), #16 (share presets popover), #1 (per-person volume, server mute, disconnect), #8 #9 (device menus), #7 (connection quality) and #15 (pop out) as release 0.15/0.16/0.17 (whichever track finishes first takes 0.15).

**Architecture:** The SFU (crates/server/src/sfu.rs) learns two per-client switches: which users' screens a viewer watches (`Option<HashSet<Id>>`, `None` = an app that never sends watches, so it gets every screen as today) and whether a publisher is server-muted. Both arrive as `SfuCmd`s from voice.rs, which gets them from `VoiceJoin`/`PATCH /api/voice` (the watched set travels with the voice state, which #5b needs anyway, so there is no data-channel watch message and nothing to re-send on `dc.onopen`; a rejoin carries the set in its `VoiceJoin`). Client-side, remote audio moves onto `actx` through one `GainNode` per stream, driven by one Rust function `voice::gains()`; new UI is small popovers reusing the PresetMenu look.

**Tech Stack:** Rust 2024 workspace; Leptos (WASM) app + glue.js (WebRTC, WebAudio); axum + sqlx + str0m server; Tauri 2 desktop/Android; laklak-proto shared types.

**Spec:** `docs/superpowers/specs/2026-11-28-tester-feedback-roadmap.md` (Track A section, Builder calls). UI source of truth: canvas boards FixStreams (#2 #5b), FixQuick (#8 #9 #16), FeatVolume (#1), FeatQuality (#7), FeatPopOut (#15).

## Global Constraints

- Starts after Milestone 0 (0.14.0) is merged. Line numbers below are from commit a8d3ac7; M0 moves them, so find code by the names given.
- Worktree `W:/Projects/laklak-track-a` on branch `track-a-voice` from the updated `main`.
- Old clients keep working: every server change that needs a new client message is gated on something only new apps send; without it the server keeps today's behaviour. New proto fields are `#[serde(default)]` / `Option`.
- Server mute survives leave/rejoin: an in-memory set of (space, user), cleared by unmute or server restart, marked `// ponytail: lost on restart; persist in a table if moderators ask.`
- Track A needs no migration (B owns 0014, C owns 0015).
- `store.rs` `Settings`: Track A adds its fields only in a `// voice` block at the end of the struct (and of `Default`).
- `menu.rs`: Track A does not edit `message_menu`, `channel_menu`, `space_menu` or `user_menu`; the volume rows render in `MenuHost` from a component in `ui/volume.rs`.
- Files another track owns that Track A touches (say so in the PR so Track C rebases knowingly): `ui/members.rs:79` (Track C: one-line caller swap to `volume::open_user_menu`, Task 8) and `ui/settings.rs` (Track C owns the tabs; Track A edits only inside `VoiceTab`, Tasks 3 and 9).
- CHANGELOG headings follow M0 and most of the file: `### New`, `### Changed`, `### Fixed` (not `### Added`).
- `crates/proto/src/lib.rs`: only touch `perm`, `VoiceState`, `VoiceJoin`, `VoiceUpdate`.
- Copy UI text from the boards exactly (quoted in each task). Board example data ("Valorant", "Frankfurt", ".exe" names) is not copy: we have no source for it, so it is left out.
- Connection thresholds: Good < 100 ms and < 1 % loss, Fair < 250 ms and < 5 %, Poor otherwise.
- Every task that changes user-visible behaviour adds a CHANGELOG.md entry under `## Unreleased`: a bold lead phrase that reads on its own, then plain sentences; operator text under `### For people who run or build Laklak`.
- Ponytail: shortest working diff, reuse what exists, no speculative abstractions; deliberate ceilings get a `ponytail:` comment.
- One commit per task; message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Green after every task: `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`, `cargo check -p laklak-app --target wasm32-unknown-unknown`; UI tasks also `cd crates/app && NO_COLOR=true trunk build --release`.
- Manual checks run against the release server: `LAKLAK_WEB_DIR=crates/app/dist LAKLAK_BIND=127.0.0.1:8091 LAKLAK_PUBLIC_IP=127.0.0.1 LAKLAK_REGISTRATION=open LAKLAK_DATA=<tmp dir> cargo run --release -p laklak-server`, two accounts in two browser windows (normal + private) on http://127.0.0.1:8091, both in one voice channel.

## Review Focus

1. **Speakers instead of a headset** after remote audio moves to WebAudio (Task 7): Chromium's echo canceller may not see audio played through `AudioContext`, so the other side could hear themselves. Expected: no echo, as before. Pinned by Task 7 Step 7 (manual, with a fallback).
2. **Reconnect while watching** (network blip, server restart): the stream comes back without clicking Watch again. Pinned by the api test in Task 2 (`PATCH` with `watching` → state carries it; the join path, which uses the same field, is checked only by hand) and Task 3 Step 8.
3. **An old app (Android 0.14) in the same call**: still gets every screen and its own sound; a server mute still silences it. Pinned by `screens_wait_for_a_watch` (`None` forwards all) and the api test joining without `watching`, Task 2; `commands_reach_clients`, Task 6.
4. **Streamer stops and starts again**: the new share starts as a card again; nothing downloads until Watch. Pinned by `screen_changes` (Task 3) clearing the watch on stop.
5. **Moderation edges**: a member without Mute members, or a moderator acting on someone of equal or higher rank, is refused; a muted person who leaves and rejoins is still muted; unmute lifts it. Pinned by the api test in Task 6.

---

### Task 1: Worktree and WebView2 picture-in-picture spike (time-box: 2 hours)

**Files:**
- Modify: `docs/superpowers/plans/2026-11-29-track-a-voice-streams.md` (record the result in Task 11)

**Interfaces:**
- Produces: the decision "desktop = PiP" or "desktop = mini mode", written into Task 11 Step 4.

- [ ] **Step 1: Create the worktree**

```bash
git -C W:/Projects/laklak fetch && git -C W:/Projects/laklak worktree add ../laklak-track-a -b track-a-voice origin/main
```
Expected: `W:/Projects/laklak-track-a` is on `track-a-voice` and contains M0 (CHANGELOG has `## [0.14.0]`). (A sibling folder: `.worktrees/` isn't in .gitignore.) If `docs/superpowers/` isn't on main yet, copy the spec and this plan into the worktree; all later paths are relative to it.

- [ ] **Step 2: Run the desktop app in debug** (devtools are on in debug builds): `cd crates/desktop && cargo tauri dev` (or `trunk serve` in crates/app plus `cargo run -p laklak-desktop`). Open Settings › Voice & video › Test camera.

- [ ] **Step 3: Try PiP from the devtools console (right-click › Inspect)**

```js
document.pictureInPictureEnabled
await document.querySelector("video.camera-preview").requestPictureInPicture()
```
Expected for "PiP works": `true`, a floating window opens, stays on top of a full-screen game (or any full-screen app), and closing it fires `leavepictureinpicture` on the `<video>`.

- [ ] **Step 4: Decide and record.** PiP works → write "Decision: desktop = PiP (no desktop code)" into Task 11 Step 4. Anything else, or the time-box runs out → "Decision: desktop = mini mode". Either way the Pop out button shows only where `document.pictureInPictureEnabled` is true or mini mode is built (macOS/Linux webviews: whatever the feature check says).

- [ ] **Step 5: Commit**

```bash
git add docs/superpowers/plans/2026-11-29-track-a-voice-streams.md
git commit -m "Track A: WebView2 picture-in-picture spike result" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Server — screens only for viewers who watch (#2, #5b server side)

**Files:**
- Modify: `crates/proto/src/lib.rs:560-569` (`VoiceState`), `:1122-1128` (`VoiceJoin`), `:1149-1155` (`VoiceUpdate`)
- Modify: `crates/server/src/sfu.rs:34-47` (`SfuCmd`), `:64-83` (command loop → `Sfu::command`), `:319-342` (`Client`), `:478-497` (`Client::new`), `:631-656` (`allocate`), `:818-851` (`handle_media_data_out`), tests at the end
- Modify: `crates/server/src/voice.rs:28-33` (`Entry`), `:155-244` (`join`), `:267-286` (`update`)
- Modify: `crates/app/src/ui/call.rs:48` (`VoiceState` literal), `crates/app/src/voice.rs:287` (`VoiceUpdate` literal in `push_state`), `crates/app/src/store.rs` tests (M0's `call_sounds` builds a full `VoiceState` literal)
- Test: `crates/server/src/sfu.rs` tests, `crates/server/tests/api.rs` (voice block, ~line 764-819)

**Interfaces:**
- Produces (proto): `VoiceState` derives `Default` and gains `#[serde(default)] pub watching: Vec<Id>` (users whose screen share this person watches). `VoiceJoin` gains `#[serde(default)] pub watching: Option<Vec<Id>>` (`Some` = this app watches on demand). `VoiceUpdate` gains `pub watching: Option<Vec<Id>>`.
- Produces (sfu): `SfuCmd::Join { .., watching: Option<HashSet<Id>> }`, `SfuCmd::Watch { client: u64, users: HashSet<Id> }`, `fn Sfu::command(&mut self, cmd: SfuCmd)`, `fn forwarded(watching: Option<&HashSet<Id>>, user: Id, tag: TrackKind) -> bool`.
- Produces (voice.rs): `const MAX_WATCHING: usize = 64;` `Entry.space: Option<Id>` (used by Task 6).

- [ ] **Step 1: Write the failing sfu tests** (in `sfu.rs` `mod tests`)

```rust
#[test]
fn screens_wait_for_a_watch() {
    assert!(forwarded(None, 8, TrackKind::Screen), "apps that never watch get every screen, as before");
    let w: HashSet<Id> = [7].into();
    assert!(forwarded(Some(&w), 7, TrackKind::Screen) && forwarded(Some(&w), 7, TrackKind::ScreenAudio));
    assert!(!forwarded(Some(&w), 8, TrackKind::Screen) && !forwarded(Some(&w), 8, TrackKind::ScreenAudio));
    assert!(forwarded(Some(&w), 8, TrackKind::Mic) && forwarded(Some(&w), 8, TrackKind::Cam));
}

#[test]
fn watch_replaces_the_set_of_watching_apps_only() {
    let mut sfu = Sfu::default();
    sfu.command(join(1, 10, Some(HashSet::new())));
    sfu.command(join(2, 11, None));
    sfu.command(SfuCmd::Watch { client: 1, users: [11].into() });
    sfu.command(SfuCmd::Watch { client: 2, users: [10].into() });
    assert_eq!(sfu.clients[&1].watching, Some([11].into()));
    assert_eq!(sfu.clients[&2].watching, None, "an app that joined without watches keeps getting everything");
}
```
Test helpers in the same module: `fn rtc() -> Box<Rtc>` installs `str0m::crypto::from_feature_flags().install_process_default()` once (`std::sync::Once`) and builds `Rtc::builder().build(Instant::now())`; `fn join(client: u64, user: Id, watching: Option<HashSet<Id>>) -> SfuCmd` (room 5, empty kinds, camera_kbps 0).

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p laklak-server --lib sfu::tests`
Expected: FAIL to compile (`forwarded`, `Sfu::command`, `SfuCmd::Watch` not found).

- [ ] **Step 3: Proto fields.** Add the three fields above; `VoiceState` gets `Default` in its derive. Fix the struct literals, or the app stops compiling: server `voice.rs:183` sets `watching` from the join; app `call.rs:48` and M0's `call_sounds` test closure in store.rs end with `..Default::default()` (Task 6's `server_muted` then needs no literal edits); app `voice.rs:287` `push_state` adds `watching: None` (Task 3 fills it). Check with `cargo check -p laklak-app --tests`.

- [ ] **Step 4: SFU.** Move the `match rx.try_recv()` arms of `run` into `Sfu::command` (`Leave` keeps disconnect + wake). `Client` gets `watching: Option<HashSet<Id>>` from `Join`. `Watch` sets `watching = Some(users)` only when it is already `Some`, then `allocate()` and `wake`. `forwarded` = `!matches!(tag, Screen | ScreenAudio) || watching.is_none_or(|w| w.contains(&user))`. In `handle_media_data_out`, right after the track lookup and before the layer `note`/rid logic: when not forwarded, set `tracks_out[i].rid = None` (so a resume waits for, and asks, a keyframe) and return. In `allocate`, skip tracks that are not forwarded.

- [ ] **Step 5: voice.rs.** `join`: reject `watching` longer than `MAX_WATCHING` with `bad("bad watch list")`; `VoiceState.watching` = the list (or empty); `SfuCmd::Join.watching` = it as a set; `Entry.space = acc.ch.space_id`. `update`: same cap; when `req.watching` is `Some`, store it in the state and send `SfuCmd::Watch { client: e.client, users }` to `e.worker` (inside the existing lock).

- [ ] **Step 6: api test.** In `full_flow`, after the existing `PATCH /api/voice {"muted": true}` check (the join there sends no `watching`, which covers old apps):

```rust
let (s, _) = call(&app, "PATCH", "/api/voice", Some(&t1), Some(json!({"watching": [u2]}))).await;
assert_eq!(s, StatusCode::NO_CONTENT);
next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u1 && v.watching == vec![u2])).await;
let many: Vec<Id> = (1..=65).collect();
let (s, _) = call(&app, "PATCH", "/api/voice", Some(&t1), Some(json!({"watching": many}))).await;
assert_eq!(s, StatusCode::BAD_REQUEST, "watch lists are capped");
```

- [ ] **Step 7: Run everything**

Run: `cargo test -p laklak-proto -p laklak-server -p laklak-app` and `cargo check -p laklak-app --target wasm32-unknown-unknown`
Expected: PASS, including `screens_wait_for_a_watch`, `watch_replaces_the_set_of_watching_apps_only`, `full_flow`; the app builds unchanged in behaviour.

- [ ] **Step 8: CHANGELOG** (`## Unreleased` › `### For people who run or build Laklak`): **Screen shares only go to people who watch them.** The call server forwards a screen share and its sound only to apps that asked to watch it; apps before 0.15 still get every share, so mixed versions keep working.

- [ ] **Step 9: Commit** (`git add` the files above + CHANGELOG.md; message "Server: forward screen shares only to viewers who watch").

---

### Task 3: App — watch on demand (#2)

Board FixStreams. Copy: card "Watch stream", "{n} watching" (only when n > 0), focused stream button "Stop watching" (top right), toast "{name} started streaming · in {channel}" with button "Watch", settings "Open screen shares automatically" / "Off: a screen share shows as a card until you click Watch, and nothing downloads until then. On: every share opens by itself, with its sound." and "Tell me when someone starts streaming" / "In the call you're in: a short sound and a card with Watch."

**Files:**
- Modify: `crates/app/src/store.rs` (`Call` :342-357, `Settings` `// voice` block + `Default`, `push_toast` :744-751, `VoiceStateUpdate`/`VoiceLeave` arms :1473-1500)
- Modify: `crates/app/src/voice.rs` (`watch` :181-187, `join` :189-200, `opts_json` :170-179, `push_state` :282-291, tests)
- Modify: `crates/app/glue.js:186-246` (`voiceJoin`)
- Modify: `crates/app/src/ui/call.rs` (`TileView` :133-206)
- Modify: `crates/app/src/ui/settings.rs` (`VoiceTab`, after "Camera quality")
- Modify: `crates/app/style.css`

**Interfaces:**
- Consumes: Task 2 `VoiceState.watching`, `VoiceJoin.watching`, `VoiceUpdate.watching`.
- Produces: `Call.watched: HashSet<Id>`; `Settings.auto_watch: bool` (default false), `Settings.stream_alerts: bool` (default true); `pub fn voice::set_watch(user: Id, on: bool)`; `pub fn voice::watchers(channel: Id, user: Id) -> usize`; `pub fn voice::screen_change(old: Option<&VoiceState>, new: &VoiceState) -> Option<bool>` (Some(true) started, Some(false) stopped); `pub fn voice::state_changed(old: Option<VoiceState>, new: &VoiceState)` called from the `VoiceStateUpdate` arm.

- [ ] **Step 1: Write the failing test** (`voice.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use laklak_proto::VoiceState;

    fn vs(screen: bool) -> VoiceState { VoiceState { user_id: 2, channel_id: 1, screen, ..Default::default() } }

    #[test]
    fn screen_changes() {
        assert_eq!(screen_change(Some(&vs(false)), &vs(true)), Some(true));
        assert_eq!(screen_change(Some(&vs(true)), &vs(false)), Some(false));
        assert_eq!(screen_change(Some(&vs(true)), &vs(true)), None);
        assert_eq!(screen_change(None, &vs(false)), None, "joining isn't sharing");
    }
}
```

- [ ] **Step 2: Run it**: `cargo test -p laklak-app screen_changes` → FAIL (`screen_change` not found).

- [ ] **Step 3: Implement `screen_change`** (old `None` counts as not sharing). M0 #5a's `store::call_sound(prev, v)` already compares `.screen` to pick `Sound::StreamStart` / `Sound::StreamStop`: make it call `screen_change`, so there is one comparison (M0's `call_sounds` test must stay green).

- [ ] **Step 4: Run it**: `cargo test -p laklak-app screen_changes` → PASS.

- [ ] **Step 5: Watching plumbing.**
  - `set_watch`: update `Call.watched`, then `push_state()`; `push_state` sends `watching: Some(watched as Vec)`.
  - `opts_json` adds `"watching": c.watched`; glue `voiceJoin` takes `o.watching` out of `o` (like `layers`) and adds `watching` to the POST body at glue.js:234, so a rejoin carries the set.
  - `join(channel)`: with `auto_watch` on, seed `watched` with everyone in `voice_in(channel)` who is sharing.
  - `watch(channel, user, kind)`: also `set_watch(user, true)` when `kind == "screen"` (the sidebar WATCH badge keeps working).
  - `watchers(channel, user)` = count of `voice_in(channel)` whose `watching` contains `user`.
  - `state_changed(old, new)` for someone else in your call: started → if `auto_watch`, `set_watch(user, true)`; if `stream_alerts`: `toast_with` the copy above with "Watch" → `watch(channel, user, "screen")`, and `desktop::notify` with the same text when `!s.focused`; with `stream_alerts` off, the `VoiceStateUpdate` arm also skips M0's `Sound::StreamStart` (from `call_sound`; `StreamStop` and `Join` stay). Stopped → `set_watch(user, false)`. The `VoiceLeave` arm also calls `set_watch(user, false)` when that user was watched.
  - `push_toast`: toasts with a button stay 6 s (board), others 4.5 s.

- [ ] **Step 6: The card.** In `TileView`, a remote `screen` tile that isn't in `Call.watched` shows, instead of the `<video>`: the user's avatar large and blurred as backdrop (no frames exist before Watch), name + "LIVE", a primary "Watch stream" button (`set_watch(user, true)` and focus the tile), and "{n} watching" under it when `watchers(..) > 0`. A watched, focused remote screen gets a "Stop watching" button top right (`set_watch(user, false)`, focus `None`). Keep the `<video>` element mounted while watched (Task 11 needs it).

- [ ] **Step 7: Settings.** Two `switch(..)` rows in `VoiceTab` under a new `<h3>"Screen shares"</h3>`, bound to `s.update_settings`.

- [ ] **Step 8: Verify.** `cargo test -p laklak-app && cargo check -p laklak-app --target wasm32-unknown-unknown && cd crates/app && NO_COLOR=true trunk build --release`. Manual (two accounts): B shares → A sees the card, hears nothing, gets the toast; Watch → picture and sound within ~1 s; Stop watching → card again; B stops and restarts → card again; with A watching, restart the server binary → A's call reconnects and the stream returns without clicking Watch; Settings "Open screen shares automatically" on → B's next share opens by itself.

- [ ] **Step 9: CHANGELOG** (`### New`): **Watch screen shares when you want to.** A share in your call shows as a card until you click Watch stream, and nothing downloads until then; Stop watching sits top right. When someone starts streaming you hear a short sound and get a card with Watch. Both are switches in Settings › Voice & video ("Open screen shares automatically", off by default).

- [ ] **Step 10: Commit** ("Watch screen shares on demand").

---

### Task 4: "Someone is watching you" sound (#5b)

**Files:**
- Modify: `crates/app/src/voice.rs` (`state_changed`, tests), `crates/app/src/sound.rs`, `crates/app/glue.js:577-589` (`SOUNDS`)

**Interfaces:**
- Consumes: Task 3 `state_changed`, `VoiceState.watching`.
- Produces: `Sound::Watching` → glue `"watching"`; `pub fn voice::began_watching(old: Option<&VoiceState>, new: &VoiceState, me: Id) -> bool`.

- [ ] **Step 1: Failing test** (`voice.rs` tests)

```rust
#[test]
fn began_watching_me() {
    let w = |watching: Vec<Id>| VoiceState { user_id: 2, channel_id: 1, watching, ..Default::default() };
    assert!(began_watching(Some(&w(vec![])), &w(vec![1]), 1));
    assert!(!began_watching(Some(&w(vec![1])), &w(vec![1]), 1), "only when it starts");
    assert!(!began_watching(Some(&w(vec![])), &w(vec![3]), 1));
    assert!(began_watching(None, &w(vec![1]), 1), "rejoined while watching");
}
```

- [ ] **Step 2: Run**: `cargo test -p laklak-app began_watching_me` → FAIL.
- [ ] **Step 3: Implement** `began_watching`; in `state_changed`, while `Call.screen` is on, `sound::play(Sound::Watching, sounds)` when it returns true. `SOUNDS.watching = () => tone([988, 1319], 0.1, 0.06, 0.06)`.
- [ ] **Step 4: Run**: `cargo test -p laklak-app` → PASS; wasm check passes.
- [ ] **Step 5: CHANGELOG** (`### New`): **Hear when someone starts watching your stream:** a short two-note sound while you share.
- [ ] **Step 6: Commit** ("Sound when someone starts watching your stream").

---

### Task 5: Share presets and the share popover (#16)

Board FixQuick, "Sharing: click the lit screen button". Copy: header "Your stream" + "LIVE" + "{n} watching"; presets "Text & detail" / "Smooth gaming" / "Low bandwidth" with sub-lines "1080p · 15 fps", "720p · 60 fps", "720p · 30 fps"; custom presets named "My {resolution}" (e.g. "My 1440p"); "Save current as preset"; "Share sound"; "Resolution, frame rate, bitrate…". The board has no Stop sharing row, but the lit button no longer stops the share, so add one last row "Stop sharing" (danger colour, below "Resolution, frame rate, bitrate…") that calls the existing stop path; GoLive "Stop sharing" stays too (decided by the main session 2026-11-29).

**Files:**
- Create: `crates/app/src/ui/share.rs`
- Modify: `crates/app/src/ui/mod.rs` (`mod share;`), `crates/app/src/ui/call.rs:107-111` (screen button; remove the gear) and `:241-246` (`PRESETS`), `crates/app/src/ui/sidebar.rs:527-531` (screen button), `crates/app/src/store.rs` (`Settings` `// voice`), `crates/app/style.css`

**Interfaces:**
- Consumes: Task 3 `voice::watchers`; M0 #3 (M0 Task 8): share sound = `prefs.stream.audio` + `save_prefs()` + `apply_stream()` (glue toggles the live track), `voice::has("local:screen_audio")`, `voice::share_screen(true)` for "Share again with sound"; `voice::screen_button()`.
- Produces: `Settings.share_presets: Vec<StreamPrefs>` (spec: names aren't stored, they come from `custom_name`); `#[component] pub fn ShareButton(class: &'static str, size: u32) -> impl IntoView`; `pub fn preset_line(height: u32, fps: u32) -> String`; `fn custom_name(p: &StreamPrefs) -> String`.

- [ ] **Step 1: Failing test** (`share.rs`)

```rust
#[test]
fn preset_labels() {
    assert_eq!(preset_line(1080, 15), "1080p · 15 fps");
    assert_eq!(preset_line(0, 60), "Source · 60 fps");
    let p = StreamPrefs { height: 1440, fps: 60, ..Default::default() };
    assert_eq!(custom_name(&p), "My 1440p");
}
```
- [ ] **Step 2: Run**: `cargo test -p laklak-app preset_labels` → FAIL.
- [ ] **Step 3: Implement.**
  - `call.rs` `PRESETS` (make it `pub(super)`): `("Text & detail", "1080p at 15 fps. Code, documents and slides stay crisp.", 1080, 15, false)`, `("Smooth gaming", "720p at 60 fps. Games and videos.", 720, 60, true)`, `("Low bandwidth", "720p at 30 fps. When your upload is slow.", 720, 30, false)`.
  - `ShareButton`: not sharing → `voice::screen_button()` (GoLive as now); sharing → toggles the popover anchored under/over the button, built like `PresetMenu` (ui/presets.rs:159, same `pm-backdrop`/`preset-menu`/`pm-item`/`pm-link` classes, Esc closes). Rows: built-ins, then `share_presets`; the one equal to the current `prefs.stream` (height, fps, motion, kbps 0) gets the check; picking sets `prefs.stream` (keeping `audio`), `save_prefs()`, `apply_stream()`. Right-click a custom preset → `s.open_menu` with one danger item "Delete preset". Custom rows show `custom_name(p)` over `preset_line(p.height, p.fps)`. "Save current as preset" pushes the current `stream` unless an equal one exists (compare all fields but `audio`), then `save_settings()`. "Share sound" = a switch on `prefs.stream.audio` as in M0's GoLive checkbox (`save_prefs()`, `apply_stream()`); when it's on but `!voice::has("local:screen_audio")`, the row offers M0's "Share again with sound" (`voice::share_screen(true)`). Last row opens `Modal::GoLive`.
  - Replace the screen buttons at call.rs:107-108 (`class="round"`, size 20) and sidebar.rs:529-530 (`class="mc-btn soft"`, size 18) with `ShareButton`; delete the gear `Show` at call.rs:109-111.
- [ ] **Step 4: Run**: `cargo test -p laklak-app`, wasm check, trunk build → PASS. Manual: share, click the lit button in the call bar and in the voice card; switch presets live (GoLive "Live now" line follows), save one, delete it, Share sound on/off.
- [ ] **Step 5: CHANGELOG** (`### New`): **Screen share presets:** click the lit screen button while you share for Text & detail, Smooth gaming, Low bandwidth and your own saved presets, the Share sound switch and the full settings. Presets you save follow you to your other devices.
- [ ] **Step 6: Commit** ("Share presets in a popover on the lit screen button").

---

### Task 6: Server — Mute members, Move members, server mute (#1 server side)

**Files:**
- Modify: `crates/proto/src/lib.rs:80-149` (`perm`), `VoiceState`, tests
- Modify: `crates/server/src/sfu.rs` (`SfuCmd`, `Sfu::command`, `Client`, `handle_media_data_in` :587-592, tests)
- Modify: `crates/server/src/voice.rs` (`Voice`, `join`, new handlers), `crates/server/src/lib.rs:538-541` (routes)
- Test: `crates/proto/src/lib.rs` tests, `sfu.rs` tests, `crates/server/tests/api.rs`

**Interfaces:**
- Produces (proto): `perm::MUTE_MEMBERS = 1 << 17`, `perm::MOVE_MEMBERS = 1 << 18`, `ALL = (1 << 19) - 1`, both added to `CHANNEL`, `LIST: [_; 19]` with `(MUTE_MEMBERS, "Mute members", "Mute someone's microphone in calls for everyone, until a moderator unmutes them.", "Voice")` and `(MOVE_MEMBERS, "Move members", "Disconnect people from calls.", "Voice")`; `VoiceState.server_muted: bool` (`#[serde(default)]`).
- Produces (sfu): `SfuCmd::Join { .., server_muted: bool }`, `SfuCmd::ServerMute { client: u64, on: bool }`, `Client.server_muted`.
- Produces (routes): `PUT|DELETE /api/spaces/{id}/voice/{user_id}/mute` → `voice::mute_member` / `voice::unmute_member`; `DELETE /api/spaces/{id}/voice/{user_id}` → `voice::disconnect_member`. All 204; 403 without the permission or rank; 404 when the target isn't a member (or, for disconnect, not in a call in that space).

- [ ] **Step 1: Failing tests.** proto:

```rust
#[test]
fn every_permission_is_listed() {
    assert_eq!(perm::LIST.iter().fold(0, |a, (f, ..)| a | f), perm::ALL);
    assert_eq!(perm::CHANNEL & (perm::MUTE_MEMBERS | perm::MOVE_MEMBERS), perm::MUTE_MEMBERS | perm::MOVE_MEMBERS);
}
```
sfu (reusing Task 2's helpers; `join` gains `server_muted: false`):
```rust
#[test]
fn commands_reach_clients() {
    let mut sfu = Sfu::default();
    sfu.command(join(1, 10, None));
    sfu.command(SfuCmd::ServerMute { client: 1, on: true });
    assert!(sfu.clients[&1].server_muted);
    sfu.command(SfuCmd::ServerMute { client: 1, on: false });
    assert!(!sfu.clients[&1].server_muted);
}
```
- [ ] **Step 2: Run**: `cargo test -p laklak-proto -p laklak-server --lib` → FAIL.
- [ ] **Step 3: Implement proto + SFU.** In `handle_media_data_in`, a server-muted client's frames on a `Mic` track (look the tag up in `tracks_in` by `data.mid`) return `Propagated::Noop`.
- [ ] **Step 4: Implement voice.rs.** `Voice.server_muted: Mutex<HashSet<(Id, Id)>>` with the ponytail comment from Global Constraints. `join`: `server_muted` = the set holds `(space, me)` (DM calls: never); put it on the state and `SfuCmd::Join`. A shared check `async fn moderate(st: &St, space: Id, me: Id, target: Id, need: u64) -> R<()>`: the permission comes from the target's call channel when they're in a call in that space (`db::access(&st.db, me, channel).await?.has(need)`, so the channel overrides that `CHANNEL` now offers for these two take effect), else from `db::my_perms` (else `forbidden("you can't do that to them")`); my rank from `db::my_perms` must be above `db::perms(.., target)`'s (`None` → `not_found("member")`). Rank works as in spaces.rs:690. `mute_member`/`unmute_member` (need `MUTE_MEMBERS`) update the set; when the target's `Entry.space == Some(space)`, set `state.server_muted`, send `SfuCmd::ServerMute`, broadcast `VoiceStateUpdate`. `disconnect_member` (need `MOVE_MEMBERS`) requires `Entry.space == Some(space)` (else `not_found("call")`), then `disconnect(&st, target)` (the target's app hangs up on its own `VoiceLeave`, old apps too).
- [ ] **Step 5: api test** in `full_flow`'s voice block, before u1's `DELETE /api/voice`. u2 joins the voice channel with a second str0m peer (same offer code as u1's, factor it into a local `async fn join_call(app, token, channel) -> StatusCode`):

```rust
let mute = |who: Id| format!("/api/spaces/{sid}/voice/{who}/mute");
assert_eq!(call(&app, "PUT", &mute(u1), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "no Mute members");
assert_eq!(call(&app, "PUT", &mute(u2), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && v.server_muted)).await;
assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u2}"), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
next_event(&mut ws, |e| matches!(e, Event::VoiceLeave { user_id, .. } if *user_id == u2)).await;
assert_eq!(join_call(&app, &t2, voice).await, StatusCode::OK);
next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && v.server_muted)).await; // survives rejoin
assert_eq!(call(&app, "DELETE", &mute(u2), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && !v.server_muted)).await;
assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u1}"), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "no Move members");
// With Administrator (every permission) u2 still ranks below the owner: refused on rank, not permission.
assert_eq!(call(&app, "PUT", &role_path(u2, admin_role), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u1}"), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "can't disconnect the owner");
assert_eq!(call(&app, "DELETE", &role_path(u2, admin_role), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
```
(`sid`, `role_path` and `admin_role` are already in scope in `full_flow` (api.rs:213, :551, :574); u2 is a plain member there; u2 leaves with `DELETE /api/voice` at the end.)
- [ ] **Step 6: Run**: `cargo test -p laklak-proto -p laklak-server` → PASS.
- [ ] **Step 7: CHANGELOG** (`### For people who run or build Laklak`): **Two new role permissions, Mute members and Move members** (Voice group). Owners and administrators have them; give them to moderator roles in Space settings › Roles. Server mutes live in the server's memory: a restart lifts them.
- [ ] **Step 8: Commit** ("Server: Mute members and Move members, server mute and disconnect").

---

### Task 7: Per-person volume in the audio path (#1 audio)

**Files:**
- Modify: `crates/app/glue.js` (`onRemoteTrack` :141-171, `voiceLeave` :248-263, `voiceSetDeafened` :270-274, `voiceSetDevices` :513-530, new export)
- Modify: `crates/app/src/voice.rs` (extern, `gains`, `apply_volumes`, `init`, `opts_json`, tests), `crates/app/src/store.rs` (`Settings` `// voice`, `VoicePrefs`)

**Interfaces:**
- Consumes: Task 3 `Call.watched`; M0 #4's `actx.setSinkId(output)` (remote audio now follows the output through `actx`).
- Produces: `Settings.user_volumes: HashMap<Id, u16>`, `Settings.stream_volumes: HashMap<Id, u16>` (percent, 0–200, missing = 100), `Settings.local_mutes: Vec<Id>`; `VoicePrefs.output_volume: u16` (default 100, 0–100); `pub fn voice::gains(st: &Settings, watched: &HashSet<Id>, people: &[Id]) -> HashMap<String, f64>`; `pub fn voice::apply_volumes()`; glue `voiceSetVolumes(json)` taking `{"master": f64, "gains": {"<user>:mic"|"<user>:screen_audio": f64}}`.

- [ ] **Step 1: Failing test** (`voice.rs`)

```rust
#[test]
fn gains_per_person() {
    let mut st = crate::store::Settings::default();
    st.user_volumes.insert(7, 140);
    st.stream_volumes.insert(7, 80);
    st.user_volumes.insert(9, 250);
    st.local_mutes.push(8);
    let g = gains(&st, &[7, 8].into(), &[7, 8, 9]);
    assert_eq!((g["7:mic"], g["7:screen_audio"]), (1.4, 0.8));
    assert_eq!((g["8:mic"], g["8:screen_audio"]), (0.0, 0.0), "muted for you: voice and stream");
    assert_eq!(g["9:mic"], 2.0, "capped at 200%");
    assert_eq!(g["9:screen_audio"], 0.0, "a stream you don't watch stays silent (old servers forward it anyway)");
}
```
- [ ] **Step 2: Run**: `cargo test -p laklak-app gains_per_person` → FAIL.
- [ ] **Step 3: Implement `gains` and `apply_volumes`** (gain = `f64::from(pct.min(200)) / 100.0`, a division so the test's exact `1.4`/`0.8` hold; `master = output_volume / 100`, people = `voice_in(call channel)` user ids). `init` adds an `Effect` that re-applies when `settings` volume fields, `prefs.output_volume` or `Call.watched` change (also covers a `SettingsUpdate` from another device); `opts_json` passes `"volumes"` so a join starts with them.
- [ ] **Step 4: glue.** Remote audio: the `<audio>` element stays but is always `muted` (Chromium only feeds a remote stream to WebAudio while an element plays it); `actx.createMediaStreamSource → GainNode → actx.destination`, kept in a `gainNodes` map by key; value = `opts.deafened ? 0 : master * (volumes.gains[key] ?? 1)`. `voiceSetDeafened` and `voiceSetVolumes` re-apply to every node; `onended`/`voiceLeave` disconnect them. Drop the `el.setSinkId` calls (glue.js:153, :518): output goes through `actx` now.
- [ ] **Step 5: Run**: `cargo test -p laklak-app`, wasm check, trunk build → PASS.
- [ ] **Step 6: Manual:** two accounts; set B's volume via the browser console (`voiceSetVolumes` is exported) to 0, 1, 2: A hears off / normal / louder; deafen silences everything and undeafen brings back the same levels; an unwatched share stays silent.
- [ ] **Step 7: Manual echo check (Review Focus 1):** A on laptop speakers (no headset), both talking for 30 s: B must not hear themselves. If B hears echo: route each `GainNode` into one `actx.createMediaStreamDestination()` and play that stream through a single unmuted `<audio>` element (with `setSinkId(output)`) instead of `actx.destination`, then re-check.
- [ ] **Step 8: Commit** ("Remote audio through a gain per person") — no CHANGELOG entry yet; Task 8 makes it visible.

---

### Task 8: Volume and moderator rows in the person menu (#1 UI)

Board FeatVolume. Copy: section "In your call"; "User volume" with "{n}%" and scale "0", "100%", "200%" (tick at 100%); "Stream volume" (only while they share); "Mute" (for you; checked state = muted); section "Moderator": "Mute for everyone" (or "Unmute for everyone" when server-muted), "Disconnect". List icons: title "Muted for you" (new `speaker-off` icon, SVG copied from the board) and "Muted for everyone" (`mic-off`). A volume other than 100% shows no mark.

**Files:**
- Create: `crates/app/src/ui/volume.rs`
- Modify: `crates/app/src/store.rs:316-321` (`Menu`), `:765-770` (`open_menu`), `crates/app/src/ui/sidebar.rs:228` (literal) and `VoiceMembers` :343-375, `crates/app/src/ui/menu.rs:10-44` (`MenuHost` only), `crates/app/src/ui/call.rs` (`TileView`), `crates/app/src/ui/members.rs:79`, `crates/app/src/ui/icons.rs`, `crates/app/src/ui/mod.rs`, `crates/app/src/voice.rs`, `crates/app/style.css`

**Interfaces:**
- Consumes: Task 6 routes and `VoiceState.server_muted`, `perm::MUTE_MEMBERS`/`MOVE_MEMBERS`; Task 7 settings fields (the `Effect` applies them live).
- Produces: `Menu.head: Option<Id>`; `pub fn volume::open_user_menu(ev: &web_sys::MouseEvent, user: Id, space: Option<Id>)` (= `open_menu(ev, menu::user_menu(user, space))`, then sets `head = Some(user)`); `#[component] pub fn volume::CallControls(user: Id) -> impl IntoView`; `pub fn voice::server_mute(space: Id, user: Id, on: bool)`, `pub fn voice::disconnect_user(space: Id, user: Id)`.

- [ ] **Step 1: Implement.** `MenuHost` renders `<CallControls user/>` above the items when `head` is set and that user is in your call (and isn't you), and adds its height to the off-screen check. Sliders: `on:input` updates `settings` (live through Task 7's effect), `on:change` calls `save_settings()`. Moderator rows show only in a space call when `s.can_in(call_channel, perm::MUTE_MEMBERS)` / `MOVE_MEMBERS` (channel overrides count, as on the server) and `s.outranks(space, user)`; errors go to `s.error`. Callers switched to `open_user_menu`: sidebar voice member row (sidebar.rs:352), members list (members.rs:79), and a new `on:contextmenu` on remote call tiles (camera, avatar and screen tiles). `VoiceMembers` adds the two icons after the name and keys its `For` on `server_muted` and the local mute too.
- [ ] **Step 2: Verify.** `cargo test -p laklak-app`, wasm check, trunk build. Manual: A (owner) right-clicks B in the channel list: sliders change B's level live and survive a reload (synced); Mute shows "Muted for you" only to A; Mute for everyone silences B for everyone, shows the mic icon to all, survives B leaving and rejoining; Disconnect drops B; as B (plain member) right-click A: no Moderator section.
- [ ] **Step 3: CHANGELOG** (`### New`): **Volume per person:** right-click someone in your call (in the channel list or on their tile) for their volume, 0–200%, a separate volume for their stream, and Mute just for you. It's saved to your account and follows you to every device. **Moderators can mute someone for everyone or disconnect them** from a call (new Mute members and Move members permissions); the mute stays until a moderator lifts it.
- [ ] **Step 4: Commit** ("Volume per person and moderator rows in the person menu").

---

### Task 9: Device menus on mic, headset and camera (#8 #9)

Board FixQuick. Copy: mic menu "Microphone", devices ("Default" first) with a live level on the one in use, "Noise suppression" with "Off" / "Standard" / "Strong", link "Voice settings"; headset menu "Output", devices, "Volume" with "{n}%"; camera menu "Camera", devices, "Quality" with "480p" / "720p" / "1080p", link "Camera settings". A small arrow in the button corner on hover. A plain click still mutes / deafens / toggles the camera.

**Files:**
- Create: `crates/app/src/ui/devices.rs`
- Modify: `crates/app/src/ui/sidebar.rs` (`MeCard` :441-537), `crates/app/src/ui/settings.rs` (`VoiceTab` `set` closure :877-884), `crates/app/src/voice.rs`, `crates/app/glue.js` (`startMeters` :120-139, new export), `crates/app/src/ui/mod.rs`, `crates/app/style.css`

**Interfaces:**
- Consumes: `presets::devices()`/`refresh_devices()`; Task 7 `VoicePrefs.output_volume` + `apply_volumes()`.
- Produces: `pub fn voice::update_prefs(f: impl FnOnce(&mut VoicePrefs))` (the body of VoiceTab's `set`: update, `save_prefs`, `apply_devices`, `set_ptt_mode`, `desktop::sync_keybinds`; VoiceTab now calls it); glue `voiceMicLevel() -> number` (latest rms of the `"local"` meter, 0 without one); `#[component] pub fn devices::DeviceMenu(kind: &'static str, x: f64, y: f64, open: RwSignal<Option<(&'static str, f64, f64)>>) -> impl IntoView` with `kind` `"mic"`, `"head"` or `"cam"`.

- [ ] **Step 1: Implement.** `startMeters` stores `m.rms`. `MeCard` keeps one `RwSignal<Option<(&'static str, f64, f64)>>`; mic/headset (both rows) and camera buttons get `class:has-menu` and `on:contextmenu` (prevent default, open at the button's rect). Phones: Android's WebView fires `contextmenu` on long-press (the message menus already rely on it, chat.rs:624), so no long-press helper; `.mc-btn` gets `-webkit-touch-callout: none; user-select: none`. `DeviceMenu` reuses the PresetMenu classes; the level bar polls `voiceMicLevel()` every 80 ms while open (width = `min(1, rms / 0.1)`); device picks and noise mode go through `update_prefs`; camera quality through the same path as VoiceTab's `set_cam` (`apply_camera_quality`); Volume (0–100) sets `output_volume` then `apply_volumes()`; links call `settings::open_at("voice")`.
- [ ] **Step 2: Verify.** Tests, wasm check, trunk build. Manual: right-click each button in and out of a call; switching mic mid-call keeps the call (meter keeps moving), picking a device marks an active preset "edited", Volume changes everyone's level, plain clicks unchanged; Chrome devtools device mode: long-press opens the menu.
- [ ] **Step 3: CHANGELOG** (`### New`): **Change devices where you are:** right-click (or long-press on a phone) the mic, headset or camera button in the voice card for its devices, with a live mic level, noise suppression, your overall volume and camera quality. A plain click still mutes, deafens or turns the camera on.
- [ ] **Step 4: Commit** ("Device menus on the voice card buttons").

---

### Task 10: Connection quality (#7)

Board FeatQuality. Copy: popover title "Connection", state "Good" / "Fair" / "Poor", rows "Ping {n} ms", "Packet loss {n}%" (one decimal), "Jitter {n} ms", "Server" ({host}), "You send" ("voice {n} kbps · camera {h}p {fps} fps · {total}" — `screen` instead of `camera` while sharing, parts only when on), "You receive" ("{n} streams · {total}"), limit lines "Your screen share is limited by your upload" + "Try closing other downloads." (`bandwidth`) or "Your computer is busy" (`cpu`, same yellow line), button "Copy details for bug reports"; others' tile badge tooltip "{name}'s connection is unstable". Bad numbers turn yellow (Fair band) or red (Poor band); jitter is never coloured.

**Files:**
- Create: `crates/app/src/ui/quality.rs`
- Modify: `crates/app/glue.js` (new export), `crates/app/src/voice.rs`, `crates/app/src/ui/sidebar.rs` (`status_line` :483-488), `crates/app/src/ui/call.rs` (`TileView`), `crates/app/src/ui/mod.rs`, `crates/app/style.css`

**Interfaces:**
- Consumes: existing `voice::stats("local:cam" | "local:screen")` for the send line and `limit`.
- Produces: glue `voiceConn() -> JSON string | "null"`; `#[derive(Deserialize, Clone, PartialEq, Default)] pub struct voice::Conn { pub rtt_ms: f64, pub loss_pct: f64, pub jitter_ms: f64, pub voice_kbps: u32, pub send_kbps: u32, pub recv_kbps: u32, pub recv_streams: u32, pub mic_loss: HashMap<Id, f64> }`; `#[derive(Clone, Copy, PartialEq, Debug)] pub enum Quality { Good, Fair, Poor }`; `pub fn voice::quality(rtt_ms: f64, loss_pct: f64) -> Quality`; `pub fn voice::conn() -> RwSignal<Option<Conn>>` (polled every 2 s while connected, `None` outside a call).

- [ ] **Step 1: Failing test** (`voice.rs`)

```rust
#[test]
fn quality_bands() {
    assert_eq!(quality(99.0, 0.9), Quality::Good);
    assert_eq!(quality(100.0, 0.0), Quality::Fair);
    assert_eq!(quality(50.0, 1.0), Quality::Fair);
    assert_eq!(quality(249.0, 4.9), Quality::Fair);
    assert_eq!(quality(250.0, 0.0), Quality::Poor);
    assert_eq!(quality(20.0, 5.0), Quality::Poor);
}
```
- [ ] **Step 2: Run**: `cargo test -p laklak-app quality_bands` → FAIL.
- [ ] **Step 3: Implement.** glue `voiceConn` over `pc.getStats()`: RTT = the selected/nominated succeeded `candidate-pair`'s `currentRoundTripTime`; loss = the larger of uplink (`remote-inbound-rtp` `fractionLost` of the mic) and downlink (`inbound-rtp` audio `packetsLost` delta over lost+received delta since the last call); jitter = largest inbound audio `jitter`; kbps from byte deltas (voice = mic outbound, send = all outbound, recv = all inbound; `recv_streams` = inbound video with bytes moving); `mic_loss` per remote user from their `"<user>:mic"` inbound deltas. Rust: `quality`, the polled `conn()` signal (started in `connect`, cleared in `hang_up_local`), `QualityPopover` opened by clicking the signal icon in the voice card (`mc-call` keeps its link to the call; the icon becomes its own button). The signal icon and channel name take `q-good` / `q-fair` / `q-poor`; CSS also fades the icon's bars (Fair: top bar, Poor: top two) so it reads without colour. Others' tiles: badge when `quality(0.0, mic_loss[user])` isn't Good and your own quality is Good (otherwise it's your line, not theirs). Copy details = all rows as text plus app version and `navigator.userAgent`, via `util::copy_text` and a toast "Copied".
- [ ] **Step 4: Verify.** Tests, wasm check, trunk build. Manual: popover numbers move; Chrome devtools network throttling (or `clumsy` on Windows) turns it Fair/Poor and the other side's tile shows the badge; Copy details pastes the text.
- [ ] **Step 5: CHANGELOG** (`### New`): **See when it's the connection:** the signal icon in your voice card shows your connection in green, yellow or red; click it for ping, packet loss, jitter, what you send and receive, and a button that copies the details for bug reports. Others see a badge on your tile only when your line is bad.
- [ ] **Step 6: Commit** ("Connection quality in the voice card").

---

### Task 11: Pop out a stream — web and desktop (#15)

Board FeatPopOut. Copy: "Pop out" (next to "Stop watching", tooltip "Keep watching in a small window"); card where the stream was: "Watching in a floating window", "Bring back", "Stop watching". The system PiP window brings its own controls (user OK'd).

**Files:**
- Modify: `crates/app/glue.js` (new exports), `crates/app/src/voice.rs` (externs, `JsEvent`), `crates/app/src/store.rs` (`Call`), `crates/app/src/ui/call.rs` (`TileView`), `crates/app/style.css`, `crates/app/src/ui/icons.rs` (`pop-out` icon from the board)
- Mini mode only: `crates/desktop/capabilities/default.json`, `crates/app/glue.js` (window calls)

**Interfaces:**
- Consumes: Task 1 decision; Task 3 watched/focused stream tile with its mounted `<video>`.
- Produces: `Call.popped: Option<String>` (tile key); glue `voicePopOut(el: HTMLVideoElement) -> Promise<bool>`, `voicePopIn()`, `voiceCanPopOut() -> bool`; glue emits `{type: "pip", on: false}` on `leavepictureinpicture` → `JsEvent::Pip { on: bool }` clears `Call.popped`.

- [ ] **Step 1: Web.** "Pop out" shows on a watched remote stream when `voiceCanPopOut()` (`document.pictureInPictureEnabled`, or mini mode built). It calls `voicePopOut` on that tile's `<video>` (`requestPictureInPicture()`), sets `Call.popped`. While popped the tile keeps its `<video>` mounted (PiP closes if it unmounts) and overlays the card; "Bring back" → `voicePopIn()` (`document.exitPictureInPicture()`); "Stop watching" → pop in, then `set_watch(user, false)`. Stop watching, leaving the call or the streamer stopping also pop in.
- [ ] **Step 2: Verify web** (wasm check, trunk build). Manual in Chrome: Pop out → floating window plays without restarting; card shows; Bring back and closing the floating window both restore the tile; switching channel while popped leaves no stale card.
- [ ] **Step 3: CHANGELOG** (`### New`): **Pop out a stream:** while you watch someone's screen, Pop out moves it into a small window that stays on top of your game, and a card in Laklak brings it back.
- [ ] **Step 4: Desktop.** Decision from Task 1: Decision: desktop = PiP (no desktop code) (WebView2 Chrome/Edge 158: pictureInPictureEnabled true, requestPictureInPicture() resolved a PictureInPictureWindow, enter/leave events fired; stays-on-top over full-screen game unverified).
  - PiP: nothing to build; check the desktop app once (Pop out, Bring back, close).
  - Mini mode: `voicePopOut` in Tauri (when PiP is unavailable) stores the window's outer size and position, then `setMinSize(null)`, `setAlwaysOnTop(true)`, `setSize(new window.__TAURI__.dpi.LogicalSize(480, 270))` (globals: `withGlobalTauri` is on; `windowAction` at glue.js:627 shows the pattern), and adds `html.mini` (CSS shows only `.call-focus` with a "Back to Laklak" button); `voicePopIn` restores min size (940×560, tauri.conf.json), size, position and always-on-top false. Capabilities gain `core:window:allow-set-always-on-top`, `allow-set-size`, `allow-set-min-size`, `allow-set-position`. Without lifting the min size the window can't shrink below 940×560.
- [ ] **Step 5: Verify desktop** manually in the desktop app (debug build), then commit ("Pop out a stream into a floating window").

---

### Task 12: Pop out on Android (#15)

Board FeatPopOut: "Android: leave the app while watching and the system's small window takes over. Tap it to come back."

**Files:**
- Modify: `crates/desktop/gen/android/app/src/main/AndroidManifest.xml:21-27` (activity), `crates/desktop/gen/android/app/src/main/java/com/circuitbiscuit/laklak/MainActivity.kt` (proguard-rules.pro already keeps every `@JavascriptInterface` method of `AppInfo`), `crates/app/glue.js`, `crates/app/src/voice.rs`, `crates/app/style.css`

**Interfaces:**
- Consumes: Task 3 `Call.watched` + focus.
- Produces: `AppInfo.setWatching(on: Boolean)` (`@JavascriptInterface`); glue `androidSetWatching(on)` (no-op outside Android); `html.pip` class set by the activity.

- [ ] **Step 1: Implement.** Manifest: `android:supportsPictureInPicture="true"` on the activity (its `configChanges` already cover the PiP resize). `MainActivity`: a `@Volatile var watching` set through `AppInfo.setWatching`; `onUserLeaveHint()` enters `PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9))` when watching (API 26+); `onPictureInPictureModeChanged` runs `document.documentElement.classList.toggle('pip', on)` in the WebView. Rust calls `androidSetWatching` whenever a watched stream is focused or not. CSS `html.pip` shows only `.call-focus` video, full window.
- [ ] **Step 2: Verify.** `cargo check -p laklak-app --target wasm32-unknown-unknown`, trunk build; Android build/APK needs Chao: leave a note in the PR that the manual check (watch → Home → small window → tap back) is pending on a device.
- [ ] **Step 3: CHANGELOG** (`### New`, extend Task 11's entry): On Android, leave the app while watching and the system's small window takes over.
- [ ] **Step 4: Commit** ("Android: picture-in-picture while watching a stream").

---

### Task 13: Track check before merge

- [ ] **Step 1:** `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise` → all pass.
- [ ] **Step 2:** `cargo check -p laklak-app --target wasm32-unknown-unknown` and `cd crates/app && NO_COLOR=true trunk build --release` → clean.
- [ ] **Step 3:** One combined manual pass with two accounts (Review Focus 1–5), plus an old-app check: join the call from the 0.14 desktop or APK against this server: it sees and hears shares as before, a server mute silences it.
- [ ] **Step 4:** CHANGELOG `## Unreleased` reads as one release: every entry starts with a bold lead phrase, operator notes sit under `### For people who run or build Laklak`. No commit unless this step changed something.
