# Tester feedback round 1: roadmap

Date: 2026-11-28. Source: tester list (33 items, testers were on 0.12), design boards on the canvas
https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr (private to the owner): FixStreams (#2 #5), FixQuick (#8 #9 #16 #3),
FixChannels (#18 #6 #22), FixSearch (#26), FixStatus (#29 #30), FeatVolume (#1), FeatQuality (#7), FeatBotTrap (#27),
FeatPrivacy (#32), FeatPopOut (#15). All approved by the user as drawn; each board names what it leaves out.
Sizes: S < half a day, M 1–2 days, L 3+ days.

## Builder calls (settled, not open)

- **Old clients keep working.** Android lags a release (APK needs Chao). Any server change that needs a new client
  message is gated on a capability the client announces; without it the server keeps today's behaviour
  (e.g. #2: screen tracks forwarded "on" to clients that never send watches). New proto fields are
  `#[serde(default)]` / `Option`.
- **#18 enforcement:** the migration only tags existing `read_only=1` channels as `announcement`; `read_only` stays set
  and keeps enforcing, so nobody's posting rights change on upgrade. New Announcement channels from the dialog use
  overwrites (deny SEND for @everyone, allow chosen roles). Rules = `read_only`.
- **#18 "new members land in Rules":** the client opens the space's first Rules channel (by position) on first visit
  after joining. The join note stays where it posts today.
- **#1 server mute** survives leave/rejoin: an in-memory set of (space, user) on the server, cleared by unmute or
  server restart. `// ponytail:` ceiling: lost on restart; persist in a table if moderators ask.
- **#27 exemption:** exactly what the board says: anyone with Manage messages (owner and admins included) is never caught.
  Nobody else is exempt.

## Intent

Fix what testers hit, make hidden features findable, and add the features they asked for most, in the
smallest form that fully answers each ask (boards list what is left out on purpose). Ship the quick fixes
first so testers see movement, then run three independent tracks in parallel.

## Already done

- #12 watch buttons, #13 exit full screen (call.rs:117), #14 fill window (call.rs:113): on main since 0.13.0.
  Ask testers to retest on 0.13.3. No work.

## Milestone 0 — Quick fixes + What's new → release 0.14.0 (one session, ~2 days)

| # | Item | Where | Size |
|---|---|---|---|
| 4 | UI sounds on the chosen output | glue.js `ensureAudioContext` + `voiceSetDevices`: `actx.setSinkId(output)` behind a feature check (WebKit lacks it: fail quietly) | S |
| 22 | Pin notes deletable; unpin removes the note | chat.rs `SystemMessage` context menu → `delete_with_confirm`; server `set_pinned` purges `kind='pin' AND reply_to=mid` | S |
| 6 | Voice members A–Z | store.rs `voice_in` sorts by `name(user, space)`; you stay first in the call grid | S |
| 29 | Status shapes readable | style.css badge 34% → 42%, re-check cut-outs; add `.invisible` ring (own avatar only) | S |
| 19 | Duplicate channel | menu.rs `channel_menu` → `CreateChannel` with copied overwrites, then PATCH `read_only` | S |
| 3 | Share sound on/off while live | glue.js toggle `screenAudio.enabled`; GoLive checkbox no longer disabled while live. Share started without audio: offer re-share | S |
| 5a | Sounds: someone starts/stops streaming | compare `.screen` in `VoiceStateUpdate` (store.rs:1473), new `Sound` variants | S |

### What's new popup + Changelog in Settings (user request 2026-11-29, part of 0.14.0, M)

So testers see what each update brought. Board: WhatsNew on the canvas (draw before building).

- **One source: `CHANGELOG.md`**, bundled into the app at build time (`include_str!`), parsed at runtime into
  versions → sections (Added / Changed / Fixed / Security / New…) → entries. No second file to keep in sync.
- **Popup** after an update: on start, if `CARGO_PKG_VERSION` is newer than the device's last seen version
  (localStorage) and the synced setting `whats_new` is on, a modal shows every version since the last seen one
  (newest open, older collapsed), entries rendered with the existing markdown renderer. Footer: a
  **"Don't show this after updates"** checkbox (turns `whats_new` off) and **Got it**. Closing in any way stores the
  current version as seen. First run on a device (nothing seen yet) stores the version silently, no popup.
- **Settings › What's new** (new tab, last in the list, above the version line): the toggle
  **"Show what's new after an update"**, then the **classic changelog**: every version with its date, and per entry only
  its bold lead phrase (e.g. "Device presets", "Switch from the voice card"); click an entry to expand its full text.
  The version line at the bottom of the settings nav (settings.rs:57) opens this tab.
- **Writing rule for CHANGELOG.md from now on:** every entry starts with a bold lead phrase that reads on its own;
  text for server operators goes under `### For people who run or build Laklak` (the heading older
  versions already use; the app hides every section whose heading starts with "For people who").
- Desktop, web and Android all use the same code (the web app updates with the server).

## Then three tracks in parallel (each in its own worktree and session)

Tracks own separate files. Shared files and how to share them:
- `store.rs` `Settings` struct: each track adds its fields in its own commented block at the end of the struct
  (`// voice`, `// channels`, `// people`). Merge conflicts there are expected to be trivial.
- `menu.rs`: track B owns `message_menu` and `channel_menu`; track C owns `space_menu` and `user_menu`
  — except the volume sliders in #1, which live in a popover component in track A, opened from `user_menu`
  by one line.
- Migrations: track B owns `0014_*.sql`, track C owns `0015_*.sql`. Track A needs none.
- `crates/proto/src/lib.rs`: all tracks add to it; keep additions to their own structs.
- Each track merges to main when green and ships its own release (0.15 / 0.16 / 0.17 in finishing order).

### Track A — Voice and streams (~2 weeks, longest; glue.js/sfu.rs are its own)

Order matters: #2 and #1 both rewrite `onRemoteTrack`.

1. **#2 Watch on demand** (L). Server sfu.rs: new Screen/ScreenAudio tracks start "off" per receiver;
   `handle_media_data_out` drops paused frames before the rid check and resets `out.rid` so resume asks a keyframe;
   `allocate` skips paused tracks. Client: watched set in `Call`, `voiceWatch(user,on)`, card in `TileView`,
   re-send watches on reconnect (`dc.onopen`). Synced setting "Open screen shares automatically" (default off)
   and "Tell me when someone starts streaming" (default on) + toast.
2. **#5b** "someone is watching you" sound: `watching` field on `VoiceState` via PATCH /api/voice (S).
3. **#16 Share presets + quick popover** (M). Built-ins become 1080p15 / 720p60 / 720p30 (call.rs:241);
   custom presets as `Vec<StreamPrefs>` in synced `Settings`; lit screen button opens a `PresetMenu`-style popover
   (callers call.rs:107, sidebar.rs:529) holding presets, Share sound (#3) and full settings.
4. **#1 Per-person volume** (L). Remote audio through a `GainNode` per user on `actx` (keep a muted `<audio>` so
   Chromium keeps the stream); deafen sets gains to 0; `user_volumes`, `stream_volumes`, `local_mutes` in synced
   `Settings`. Slider popover from `user_menu`, voice member row and call tiles. Server: new permissions
   MUTE_MEMBERS (1<<17) and MOVE_MEMBERS (1<<18) (bump `ALL`, `LIST`, `CHANNEL`); endpoints for server mute and
   disconnect with the rank check; `server_muted` on `VoiceState`; new `SfuCmd` drops that user's mic frames.
5. **#8 #9 Device menus on mic/headset/camera** (M, needs #4 and #1). Right-click + new long-press helper on MeCard
   buttons; devices from `presets::devices()`; new glue export for mic level (rms from `startMeters`).
6. **#7 Connection quality** (M). New glue export over `pc.getStats()` (RTT, loss, jitter, bitrates);
   coloured signal icon + popover in MeCard; badge on others' tiles from their inbound mic stats.
   Thresholds: Good < 100 ms and < 1 % loss, Fair < 250 ms and < 5 %, Poor otherwise.
7. **#15 Pop out** (web S, desktop M, Android M). Web: `requestPictureInPicture()` on the tile video.
   Desktop: **spike first** whether WebView2 allows the same PiP call (likely: it's Chromium); if yes, desktop
   = PiP too (user OK'd system controls). If not: "mini mode" on the main window (`set_always_on_top` + `set_size`). A second Tauri window
   is ruled out: a MediaStream can't cross webviews. Android: `supportsPictureInPicture` + `enterPictureInPictureMode`
   on leave while watching.

### Track B — Channels and messages (~1.5 weeks; owns messages.rs send path, modals.rs channel dialogs, composer.rs)

Migration `0014_channel_options.sql`: `channels.slow_mode`, `channels.bot_trap`, `message_embeds.suppressed`,
plus the channel-type column below.

1. **#18 Announcement and Rules types** (M after the cheaper path). Keep `kind = Text` and add a `channel_type`
   field (`text` | `announcement` | `rules`) instead of new `ChannelKind` variants, which would break ~10
   `kind == Text` checks. Announcement = existing overwrites (deny SEND for @everyone, allow chosen roles) set by the
   dialog; Rules = read-only and new members land there (spaces.rs:542). Data migration: `read_only=1` channels
   become `announcement`. New icons (megaphone, book).
2. **#21 Slow mode** (M). Server check in `messages::send` against the author's newest message id (ids encode time);
   exempt MANAGE_MESSAGES; return the wait so the composer shows a countdown.
3. **#27 Bot trap** (M). In `messages::send`: trap channel + no MANAGE_MESSAGES →
   shared ban helper (moved out of `spaces::ban`) with 3600 s purge and reason "Bot trap: posted in #x".
   Composer confirm dialog; banner; list icon mark.
4. **#23 Remove link preview** (S–M). Author-only DELETE embeds route + `suppressed` flag checked in `refresh_inner`.
5. **#24 Copy message link** (S web). `{base}/channels/{space|@me}/{channel}/{message}`; extend `split_channel_link`
   / `take_channel_path` to `jump_to`. Desktop deep links (needs `tauri-plugin-deep-link`): left out for now.
6. **#25 GIFs paused** (M). Still frame (canvas or Klipy still format), swap to animated on hover/click; setting.
7. **#20 Favourites** (S–M). `favorites` in synced `Settings`; on top in `SpaceChannels`; star in `channel_menu`;
   "Only favourites notify" as its own setting.

### Track C — People, search, app shell (~1.5 weeks; owns search, members, settings tabs, store nav)

Migration `0015_member_profile.sql`: `members.avatar_id`, `members.about`.

1. **#26 Search filters** (M). Client tokenizer → chips in `.search-box`; server `search_where!` gains in:, has:image
   / link / file, mentions: (pings), pinned:, date bounds (new params, `before` stays the paging cursor);
   `fts_query` keeps FTS5 phrases and NOT. Each new filter is bound twice (COUNT query).
2. **#30 Space profile** (M). Columns above; `update_member` reuses `own_image_upload` + GC; `Member` and
   `UpdateMember` gain avatar/about; `Avatar` falls back to the space avatar; editor in `SpaceProfile` (modals.rs:61).
3. **#32 Privacy** (M). New "Privacy & safety" tab after Profile; Blocked list moves there. Settings in the synced
   JSON (`dm_from`, `calls_from`, `typing`, `dm_blocked_spaces`); server enforces in `moderation::check_dm`,
   `create_dm` and `voice::ring`; typing simply not sent. Per-space switch in the space menu.
4. **#33 Mouse back/forward** (M). In-memory back/forward stack of `Nav` fed by `open_space` / `open_channel`;
   mouse buttons 3/4 move through it. Leaves browser history (and Android back) alone.

## Parked (later, not on this roadmap)

#10 soundboard, #11 activities, #17 in-game overlay, #31 photo profile, #28 → word-list filter per space,
the Laklak website.

## Constraints

- Every track keeps `cargo test` (proto, server, app, denoise) and `trunk build --release` green; server changes get a
  test in crates/server/tests/api.rs where the existing tests cover the area.
- Concept-phase rule: what's built follows the approved boards; new UI ideas go to the canvas first.
- Releases: bump + CHANGELOG + push main; Android APK needs Chao.

## Decided by the user (2026-11-28)

1. **#32:** no "Anyone" choice. "Who can message you" = People in your spaces (default) · Nobody. The server's
   existing shared-space rule stays.
2. **#15 desktop:** the system picture-in-picture window is fine (its own controls, not the board's). Spike WebView2
   PiP first; if it doesn't work, fall back to mini mode on the main window.
3. **Releases:** 0.14.0 with Milestone 0, then one release per track as each merges (0.15 / 0.16 / 0.17).
4. **What's new board** (FeatWhatsNew, canvas v159): build as drawn (2026-11-29).
5. **#26:** no sort control; results newest first only (2026-11-29).
6. **Execution:** Milestone 0 in the main session (fresh agent + reviewer per task); then tracks A, B, C as three
   parallel side sessions, each in its own worktree (2026-11-29).

## Main-session calls on the plans (2026-11-29)

- #16 popover gets a "Stop sharing" row, since the lit screen button no longer stops the share.
- #8 #9 menus open on `contextmenu` (Android fires it on long-press); iPhone Safari gets none. No iOS app exists.
- #18 switching Rules → Announcement clears read-only.
- Plans name every file they touch that another track owns; that's accepted.
- #27 risk: apps older than track B's release show no bot-trap warning. Old Android users could be banned without the
  confirm; moderators can unban from the Bans list.
