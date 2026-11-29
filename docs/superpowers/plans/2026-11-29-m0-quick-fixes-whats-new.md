# Milestone 0: Quick fixes + What's new Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship testers' quick fixes (#4, #22, #6, #29, #19, #3, #5a) plus a What's new popup and a classic changelog in Settings, released as 0.14.0.

**Architecture:** `CHANGELOG.md` is compiled into the app (`include_str!`) and parsed at runtime by a pure Rust module (`crates/app/src/changelog.rs`, unit-tested natively, also against the real file). The popup is a new `Modal::WhatsNew`, the changelog is a new Settings tab; the device's last seen version lives in localStorage, the on/off switch in the synced `Settings`. The fixes are small edits in the files the spec names; one server change (unpin purges its note) with an e2e assertion.

**Tech Stack:** Rust, Leptos 0.8 (CSR/WASM), glue.js (WebAudio/WebRTC), axum + sqlx (SQLite), Trunk.

**Spec:** `docs/superpowers/specs/2026-11-28-tester-feedback-roadmap.md` (Milestone 0 and "What's new popup + Changelog in Settings"). Boards: FixChannels (#6 #22), FixStatus (#29), FixQuick (#3), WhatsNew (popup + tab) on https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr.

## Global Constraints

- Work in worktree `W:/Projects/laklak-m0` on branch `m0-quick-fixes` (Task 1 creates it). This plan file is untracked in the main checkout; read it from there.
- Green before every commit: `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`; touching app code also `cargo check -p laklak-app --target wasm32-unknown-unknown`; touching UI also `cd crates/app && NO_COLOR=true trunk build --release`.
- Old clients keep working: no new proto fields in this milestone; the server change (#22) only deletes more rows.
- No migrations in M0 (0014 belongs to track B, 0015 to track C).
- Approved boards are the UI source of truth; new UI ideas go to the canvas first. Copy UI text the spec quotes exactly: **"Don't show this after updates"**, **"Got it"**, **"Show what's new after an update"**, tab **"What's new"**.
- CHANGELOG rule: every entry starts with a bold lead phrase that reads on its own; operator text goes under `### For people who run or build Laklak`; the app hides every section whose heading starts with "For people who". Each task that changes user-visible behaviour adds its entry (text given in the task) under `## Unreleased`, creating the `###` heading it names if it isn't there yet (order: New, Changed, Fixed).
- Files the spec later gives to tracks (glue.js → A; `channel_menu` in menu.rs and modals.rs → B; settings tabs → C) are touched here because the spec's M0 table puts these items there; M0 merges to main before any track branches, so there is no overlap.
- One commit per task; every message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ponytail: shortest working diff, reuse what exists, no speculative abstractions; mark deliberate ceilings with a `ponytail:` comment.
- Desktop, web and Android share this code; nothing platform-specific except where a task says so.

## Review Focus

1. A device already running 0.13.x has no "last seen" key, so the first-run rule would hide 0.14.0's notes from every existing tester. Expected: they see 0.14.0. The fallback keys on `laklak.token` read at start-up, not on `laklak.settings` (that key is only written after a settings change or a synced update, so a tester who never touched Settings lacks it). (Task 2 fallback; Task 1 `should_show` test with `Some("0.13.3")`; Task 2 manual check.)
2. Old changelog versions (0.1.0–0.8.0) have no `###` sections and some entries have no bold lead. Expected: still listed, lead = first sentence. (Task 1 tests on sample and on the real file.)
3. Re-sharing to add sound and then cancelling the window picker. Expected: the current share keeps going. (Task 8 glue reorder + manual check.)
4. Unpinning a message whose pin note was already deleted by hand. Expected: 204, nothing else removed. (Task 4 e2e assertion.)
5. A browser without `AudioContext.setSinkId` (WebKit) or a saved output that is unplugged. Expected: UI sounds still play on the default output, no error. (Task 3 manual check.)

---

### Task 1: Worktree, `## Unreleased`, changelog parser

**Files:**
- Create: `crates/app/src/changelog.rs`
- Modify: `crates/app/src/main.rs` (add `mod changelog;`)
- Modify: `CHANGELOG.md` (top)

**Interfaces:**
- Produces (all in `crate::changelog`):
  - `pub const TEXT: &str = include_str!("../../../CHANGELOG.md");`
  - `pub const SEEN_KEY: &str = "laklak.whats_new_seen";`
  - `pub const BEFORE_WHATS_NEW: &str = "0.13.3";` (last version without this feature)
  - `#[derive(Debug, Clone, PartialEq)] pub struct Release { pub version: String, pub date: String, pub sections: Vec<Section> }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct Section { pub heading: String, pub entries: Vec<String> }`
  - `pub fn parse(md: &str) -> Vec<Release>`
  - `pub fn lead(entry: &str) -> &str`
  - `pub fn newer(a: &str, b: &str) -> bool` (a > b; false if either isn't `x.y.z`)
  - `pub fn since(releases: Vec<Release>, seen: &str, current: &str) -> Vec<Release>` (seen < version <= current, newest first)
  - `pub fn should_show(seen: Option<&str>, current: &str, enabled: bool) -> bool`

Parsing rules (decided here, the tests pin them): `## [x.y.z] — date` starts a release (version between the brackets, date = rest after `]` trimmed of spaces and `—`); a `##` heading without `[` (e.g. `## Unreleased`) is skipped with everything under it; `### Heading` starts a section; `- ` starts an entry and following indented lines continue it (trimmed, joined with one space; a continuation line that starts with `- ` is a nested bullet, as in 0.10.0, and is joined with `\n` instead so `markdown::render` shows it as a list); a blank line does not end an entry: the next indented line after it starts a new paragraph of the same entry, joined with `\n\n` (0.10.0's "While you're live…" and "Discord picks for you…" paragraphs), while the next `- `, `##` or `###` line ends it; entries before any `###` go into a section with heading `""`; other lines (`# Changelog`, "First version.", HTML comments) are ignored; sections whose heading starts with `For people who` are dropped. `lead`: text between a leading `**` and the next `**`, with a trailing `:` or `.` removed; otherwise the text up to the first `". "`, with a trailing `.` removed. `should_show`: `None` (first run) → false; otherwise `enabled && newer(current, seen)`.

- [ ] **Step 1: Create the worktree**

```bash
cd W:/Projects/laklak && git worktree add W:/Projects/laklak-m0 -b m0-quick-fixes main
```
Expected: `Preparing worktree (new branch 'm0-quick-fixes')`. All later paths are relative to `W:/Projects/laklak-m0`.

- [ ] **Step 2: Add the Unreleased heading and the writing rule to `CHANGELOG.md`**

Directly under `# Changelog`, insert:

```markdown
<!-- Every entry starts with a bold lead phrase that reads on its own (the app's Settings › What's new lists only
     that phrase). Text for server operators goes under "### For people who run or build Laklak"; the app hides
     sections whose heading starts with "For people who". -->

## Unreleased
```

- [ ] **Step 3: Write the failing tests** (`#[cfg(test)] mod tests` at the bottom of `changelog.rs`; create the file with the types and `todo!()` bodies so it compiles)

```rust
const SAMPLE: &str = "# Changelog\n\n## Unreleased\n\n### New\n\n- **Skip me** not released.\n\n\
## [0.2.0] — 2026-11-20\n\n### New\n\n- **Pin notes:** deletable,\n  and gone on unpin.\n- Plain entry. More text.\n- **Presets:**\n  - one,\n    still one.\n  - two\n\n  Later para.\n\n\
### For people who run or build Laklak\n\n- **Hidden** operator note.\n\n\
## [0.1.0] — 2026-11-19\n\nFirst version.\n\n- **Chat:** spaces.\n";

#[test]
fn versions_sections_entries() {
    let r = parse(SAMPLE);
    assert_eq!(r.iter().map(|x| (x.version.as_str(), x.date.as_str())).collect::<Vec<_>>(),
        [("0.2.0", "2026-11-20"), ("0.1.0", "2026-11-19")]);
    assert_eq!(r[0].sections, [Section { heading: "New".into(),
        entries: vec!["**Pin notes:** deletable, and gone on unpin.".into(), "Plain entry. More text.".into(),
            "**Presets:**\n- one, still one.\n- two\n\nLater para.".into()] }]);
    assert_eq!(r[1].sections, [Section { heading: "".into(), entries: vec!["**Chat:** spaces.".into()] }]);
}

#[test]
fn lead_phrases() {
    assert_eq!(lead("**Pin notes:** deletable"), "Pin notes");
    assert_eq!(lead("**Device presets** for people"), "Device presets");
    assert_eq!(lead("**Sign-in tokens stay out of URLs.** The app"), "Sign-in tokens stay out of URLs");
    assert_eq!(lead("Plain entry. More text."), "Plain entry");
    assert_eq!(lead("No full stop"), "No full stop");
}

#[test]
fn version_order_and_since() {
    assert!(newer("0.14.0", "0.13.3"));
    assert!(newer("0.13.10", "0.13.9"));
    assert!(!newer("0.13.3", "0.13.3"));
    assert!(!newer("Unreleased", "0.1.0"));
    let v = |r: Vec<Release>| r.into_iter().map(|x| x.version).collect::<Vec<_>>();
    assert_eq!(v(since(parse(SAMPLE), "0.0.9", "0.2.0")), ["0.2.0", "0.1.0"]);
    assert_eq!(v(since(parse(SAMPLE), "0.1.0", "0.2.0")), ["0.2.0"]);
    assert_eq!(v(since(parse(SAMPLE), "0.0.9", "0.1.0")), ["0.1.0"]);
}

#[test]
fn when_to_show() {
    assert!(!should_show(None, "0.14.0", true), "first run on a device: silent");
    assert!(should_show(Some("0.13.3"), "0.14.0", true));
    assert!(!should_show(Some("0.13.3"), "0.14.0", false), "switched off");
    assert!(!should_show(Some("0.14.0"), "0.14.0", true));
    assert!(!should_show(Some("0.15.0"), "0.14.0", true), "downgrade");
}

#[test]
fn real_changelog() {
    let r = parse(TEXT);
    assert_eq!(r[0].version, env!("CARGO_PKG_VERSION"), "the top released section is this version");
    assert!(r.iter().all(|x| !x.sections.is_empty() && x.sections.iter().all(|s| !s.entries.is_empty())));
    assert!(r.iter().flat_map(|x| &x.sections).all(|s| !s.heading.starts_with("For people who")));
    assert!(r.iter().flat_map(|x| &x.sections).flat_map(|s| &s.entries).all(|e| !lead(e).is_empty()));
    let v0133 = r.iter().find(|x| x.version == "0.13.3").unwrap();
    assert_eq!(v0133.sections.iter().map(|s| (s.heading.as_str(), s.entries.iter().map(|e| lead(e)).collect::<Vec<_>>())).collect::<Vec<_>>(),
        [("Added", vec!["Device presets", "Switch from the voice card", "Switch without looking"]), ("Changed", vec!["Jost for all text"])]);
    assert_eq!(r.iter().find(|x| x.version == "0.1.0").unwrap().sections[0].entries.len(), 8);
    let v0100 = &r.iter().find(|x| x.version == "0.10.0").unwrap().sections[0];
    assert_eq!(v0100.entries.len(), 3, "blank lines inside an entry don't split it");
    assert!(v0100.entries[0].contains("\n- Whether to share the sound.\n\nWhile you're live"));
}
```

- [ ] **Step 4: Run, expect failure**

Run: `cargo test -p laklak-app changelog`
Expected: FAIL (panics at `todo!()`).

- [ ] **Step 5: Implement the six functions** per the rules above. Plain `str` methods (`lines`, `strip_prefix`, `split_once`, `find`); version tuple via `split('.')` into three `u32`s.

- [ ] **Step 6: Run, expect pass**

Run: `cargo test -p laklak-app changelog` → 5 passed. Then the full test command and the wasm check from Global Constraints (an unused-code warning is fine until Task 2).

- [ ] **Step 7: Commit**

```bash
git add CHANGELOG.md crates/app/src/changelog.rs crates/app/src/main.rs
git commit -m "Changelog parser for What's new" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: What's new popup + Settings › What's new

**Files:**
- Modify: `crates/app/src/store.rs:25-67` (`Settings` field), `:97-127` (`Default`), `:264-291` (`Modal::WhatsNew`)
- Modify: `crates/app/src/ui/modals.rs:13-50` (host arm), new `WhatsNew` component + `pub fn whats_new_on_start()`
- Modify: `crates/app/src/ui/mod.rs:28-75` (one `Effect` in `App`)
- Modify: `crates/app/src/ui/settings.rs:26-77` (nav item, version line, tab arm), new `WhatsNewTab`
- Modify: `crates/app/style.css:810` and a few rules for the lists
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: Task 1's `changelog::{TEXT, SEEN_KEY, BEFORE_WHATS_NEW, parse, lead, since, should_show}`; `markdown::render(text, None)`; `settings::switch`; `util::storage_get/storage_set`.
- Produces: `Settings.whats_new: bool` (default `true`); `Modal::WhatsNew(String)` (the version seen before this start); settings tab id `"whats_new"` (usable with `settings::open_at("whats_new")`).

- [ ] **Step 0: Board.** The board is on the canvas as `FeatWhatsNew` (v159, https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr), approved by the user 2026-11-29 "build as drawn". Its layout wins over the layout notes below; the quoted copy stays.

- [ ] **Step 1: Failing test for the setting default** (store.rs has no tests yet: add `#[cfg(test)] mod tests { use super::*; … }` at its bottom; Task 9 adds to it)

```rust
#[test]
fn whats_new_on_by_default_for_old_settings() {
    let old: Settings = serde_json::from_str(r#"{"theme":"dark","sounds":false}"#).unwrap();
    assert!(old.whats_new);
    assert!(Settings::default().whats_new);
}
```
Run: `cargo test -p laklak-app whats_new_on_by_default` → FAIL (no field).

- [ ] **Step 2: Add `pub whats_new: bool` at the end of `Settings`** (doc: "Show what's new after an update."), `whats_new: true` in `Default`. Re-run → PASS.

- [ ] **Step 3: Popup.** In `store.rs` add `Modal::WhatsNew(String)`. In `modals.rs`:
  - `pub fn whats_new_on_start()`: `seen = storage_get(SEEN_KEY)` (the pre-0.14 fallback is set in `App`, Step 4). If `should_show(seen, VERSION, settings.whats_new)` and no modal is open → `modal.set(Some(Modal::WhatsNew(seen)))`; otherwise `storage_set(SEEN_KEY, VERSION)` (so first run and "off" stay silent). `VERSION = env!("CARGO_PKG_VERSION")`.
  - `#[component] fn WhatsNew(seen: String)`: `on_cleanup(|| util::storage_set(changelog::SEEN_KEY, VERSION))` (covers Got it, Esc, backdrop). Title `<h2>"What's new"</h2>`; for each release in `since(parse(TEXT), &seen, VERSION)`: native `<details>` (first one `open`), summary = version and date; each section's heading (skip when `""`), entries as a list, each rendered with `crate::markdown::render(entry, None)`. Footer (`modal-foot`): `<label class="check">` checkbox **"Don't show this after updates"** (`prop:checked` = `!whats_new`, on change `update_settings(|x| x.whats_new = !checked)`), then `<button class="btn primary" autofocus=true>` **"Got it"** → close.
  - Host arm: `Modal::WhatsNew(seen) => view! { <WhatsNew seen=seen/> }.into_any()`.

- [ ] **Step 4: Trigger.** In `App` (`ui/mod.rs`):
  - Pre-0.14 fallback, right after `let token = util::storage_get("laklak.token");` (ui/mod.rs:37): if `token.is_some()` and `storage_get(SEEN_KEY)` is `None`, `storage_set(SEEN_KEY, BEFORE_WHATS_NEW)` (`// ponytail: devices from before 0.14 have no seen key; drop once nobody runs 0.13`). Read here, before any sign-in, the token means "this device was used before"; a fresh sign-in writes it later (login.rs:35), so new devices stay silent.
  - Next to the other effects: an `Effect` that runs `modals::whats_new_on_start()` once, the first time `s.ready.get()` is true (synced settings are applied in `apply_ready` before `ready` flips, store.rs:1539-1553).

- [ ] **Step 5: Settings tab.** In `UserSettings`:
  - `{item("whats_new", "What's new")}` after the "Keyboard shortcuts" button (last in the list).
  - The version line becomes `<button class="settings-version" on:click=move |_| tab.set("whats_new")>`; CSS line 810 selector becomes `.settings-nav .settings-version` (so the nav button rule at :804 doesn't win) plus a hover colour.
  - Arm `"whats_new" => view! { <WhatsNewTab/> }.into_any()`.
  - `WhatsNewTab`: `<h2>"What's new"</h2>`, `switch("Show what's new after an update", "", get whats_new, set whats_new)`, then every release from `parse(TEXT)`: `<h3>` version + muted date, section headings (skip `""`), and per entry `<details><summary>{lead(entry)}</summary>{markdown::render(entry, None)}</details>`.

- [ ] **Step 6: CHANGELOG entry** under `## Unreleased` › `### New`:

```markdown
- **What's new after an update.** When Laklak updates, a window shows what changed since the version you used
  last. Tick "Don't show this after updates" to stop it. Settings › What's new turns it back on and lists every
  version, one line per change: click a line for the details, or the version number at the bottom of the settings
  to get there.
```

- [ ] **Step 7: Build and check**

Run the full tests, the wasm check and the trunk build. Then in the worktree: `$env:LAKLAK_BIND="127.0.0.1:8091"; powershell -File scripts/dev.ps1` and open http://127.0.0.1:8091:
  - New browser profile, sign up: no popup; `localStorage["laklak.whats_new_seen"]` = current version.
  - Set it to `0.13.1`, reload: popup lists 0.13.3 (open) and 0.13.2 (collapsed), no "For people who…" section. Esc closes; reload: no popup.
  - Remove the key (stay signed in, so `laklak.token` is there), reload: no popup yet, because the build is still 0.13.3 = the fallback; the key is set again. (Review Focus 1 is re-checked after the bump in Task 10.)
  - Tick "Don't show this after updates", Got it; Settings › What's new shows the switch off; set seen to `0.13.1` again, reload: no popup. Switch on again.
  - Settings tab: every version with date; 0.13.3 shows "Device presets", "Switch from the voice card"; clicking one expands its text; the version line at the bottom of the nav opens the tab.

- [ ] **Step 8: Commit** (`git add` the files above; message "What's new popup and changelog in Settings" + Co-Authored-By line).

---

### Task 3: #4 UI sounds on the chosen output

**Files:**
- Modify: `crates/app/glue.js:103-107` (`ensureAudioContext`), `:513-518` (`voiceSetDevices`)
- Modify: `crates/app/src/voice.rs:126` (`init`: call `apply_devices()` at its end)
- Modify: `CHANGELOG.md`

**Interfaces:** none new. Today `opts.output` is only set when joining a call or changing devices, so UI sounds outside a call never knew the output.

- [ ] **Step 1: glue.js.** In `ensureAudioContext`, right after `new AudioContext()`: `if (opts.output && actx.setSinkId) actx.setSinkId(opts.output).catch(() => {});`. In `voiceSetDevices`, next to the `<audio>` loop: `if (actx && actx.setSinkId) actx.setSinkId(output).catch(() => {});` (empty string = system default). WebKit has no `setSinkId`: the feature check keeps it quiet.

- [ ] **Step 2: voice.rs.** End of `init()`: `apply_devices();` so `opts.output` is known from start-up (outside a call it only stores the ids; `voiceSetCameraDevice` returns early without a call).

- [ ] **Step 3: CHANGELOG** under `### Fixed`:

```markdown
- **App sounds play on your chosen speakers.** Message, join, mute and other Laklak sounds used the system's default
  output even when Settings › Voice & video picked another; now they follow it (except in Safari, which can't).
```

- [ ] **Step 4: Check.** Wasm check, trunk build, preview: pick a non-default output in Settings › Voice & video, reload, send yourself a DM from a second account: the message sound plays on that output. Pick "Default": back on the default. Unplug the chosen output: sounds still play (Review Focus 5).

- [ ] **Step 5: Commit** ("UI sounds follow the chosen output (#4)" + Co-Authored-By line).

---

### Task 4: #22 Pin notes deletable; unpin removes the note

**Files:**
- Modify: `crates/server/src/messages.rs:515-552` (`set_pinned`)
- Test: `crates/server/tests/api.rs` (in `full_flow`, just before `// Delete.` at :534, while `mid` still exists; `t1` is the admin, `t2` a plain member)
- Modify: `crates/app/src/ui/chat.rs:684-722` (`SystemMessage`)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Consumes: `messages::purge(st, &acc.ch, &ids)`, `crate::store::delete_with_confirm(channel, id)`, `s.can_in(channel, perm::MANAGE_MESSAGES)`.
- The existing DELETE message route already allows the author (the pinner) or Manage messages, exactly the board's rule; no server change for deleting.

- [ ] **Step 1: Failing e2e assertions** (t1 is the admin who can pin)

```rust
// Pin notes: unpinning removes the note; deleting the note by hand first doesn't break unpinning.
let pins = format!("/api/channels/{general}/pins/{mid}");
let list = format!("/api/channels/{general}/messages?limit=50");
let notes = async || {
    let (_, log) = call(&app, "GET", &list, Some(&t1), None).await;
    log.as_array().unwrap().iter().filter(|m| m["kind"] == "pin" && m["reply"]["id"] == mid).map(|m| m["id"].clone()).collect::<Vec<_>>()
};
assert_eq!(call(&app, "PUT", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
assert_eq!(notes().await.len(), 1);
assert_eq!(call(&app, "DELETE", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
assert!(notes().await.is_empty(), "unpin purges its note");
// The pinner (or Manage messages) may delete the note; then unpinning still works.
assert_eq!(call(&app, "PUT", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
let note = notes().await[0].clone();
let note_path = format!("/api/channels/{general}/messages/{note}");
assert_eq!(call(&app, "DELETE", &note_path, Some(&t2), None).await.0, StatusCode::FORBIDDEN);
assert_eq!(call(&app, "DELETE", &note_path, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
assert_eq!(call(&app, "DELETE", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
let (_, log) = call(&app, "GET", &list, Some(&t1), None).await;
assert!(log.as_array().unwrap().iter().any(|m| m["id"] == mid), "the pinned message itself stays");
```
The later `next_event` waits filter by event and id (e.g. :546), so the extra events these calls send don't need draining.

Run: `cargo test -p laklak-server --test api full_flow` → FAIL at "unpin purges its note".

- [ ] **Step 2: Server.** In `set_pinned`, after the `UPDATE` and broadcast, when `!pin`: select `id FROM messages WHERE channel_id = ? AND kind = 'pin' AND reply_to = ?` and `purge(st, &acc.ch, &ids).await?` (skip when empty). Re-run → PASS.

- [ ] **Step 3: Client.** In `SystemMessage`, for `MessageKind::Pin` only and when `author == s.me_id() || (space.is_some() && s.can_in(channel, perm::MANAGE_MESSAGES))`:
  - inside the `.message.system` div add `<div class="toolbar" on:click=|e| e.stop_propagation()><button title="Delete note" aria-label="Delete note" on:click=…><Icon name="trash" size=18/></button></div>` (the existing `.message:hover .toolbar` rule shows it on hover);
  - `on:contextmenu` on that div opens `s.open_menu(&e, vec![Some(MenuItem::new("Delete Note", …).danger())])`;
  - both call `crate::store::delete_with_confirm(channel, m.id)`.

- [ ] **Step 4: CHANGELOG** under `### Changed`:

```markdown
- **Pin notes can go.** Hover "… pinned a message" and click the bin, or right-click it › Delete Note; whoever
  pinned it and anyone with Manage messages can. Unpinning a message now removes its note too.
```

- [ ] **Step 5: Check.** Full tests, wasm check, trunk build; preview: pin, hover the note (bin shows), right-click › Delete Note asks first, Shift skips; pin again, unpin from the message menu: the note disappears live in a second browser.

- [ ] **Step 6: Commit** ("Pin notes deletable; unpin removes the note (#22)" + Co-Authored-By line).

---

### Task 5: #6 Voice members A–Z

**Files:**
- Modify: `crates/app/src/store.rs:719-723` (`voice_in`)
- Modify: `CHANGELOG.md`

**Interfaces:** `Store::voice_in(&self, channel: Id) -> Vec<VoiceState>` keeps its signature; now sorted by `self.name(user, space).to_lowercase()` (`space` = `self.channel(channel).and_then(|c| c.space_id)`), via `sort_by_cached_key`. Your own tile already comes first in the call grid (`tiles`, call.rs:34); leave call.rs alone.

- [ ] **Step 1: Replace `sort_by_key(|s| s.joined_at)`** with the name sort.
- [ ] **Step 2: CHANGELOG** under `### Changed`:

```markdown
- **People in voice channels are listed A–Z**, so nobody jumps around when they join, talk or go live. In a call
  your own tile stays first.
```

- [ ] **Step 3: Check.** Wasm check, trunk build; preview with three accounts (names "Zed", "alan", "Mira") joining in that order: the sidebar lists alan, Mira, Zed; in the call grid your tile is first.
- [ ] **Step 4: Commit** ("Voice members A–Z (#6)" + Co-Authored-By line).

---

### Task 6: #29 Readable status shapes

**Files:**
- Modify: `crates/app/style.css:317`
- Modify: `CHANGELOG.md`

**Interfaces:** none. The shapes and the hollow ring already exist (style.css:326-335); your own Invisible already maps to the ring (`Store::status`, store.rs:616-618 → `status_class` "offline", ui/mod.rs:385), so no `.invisible` class is needed.

- [ ] **Step 1:** `.status-dot` `width: 34%; height: 34%` → `42%`. Keep `min-width/min-height: 10px` and the 3px ring.
- [ ] **Step 2: CHANGELOG** under `### Changed`:

```markdown
- **Bigger status badges.** The dot on avatars is larger, so its shape (dot, moon, bar, ring) reads at a glance,
  not only its colour.
```

- [ ] **Step 3: Check** against board FixStatus in the preview at 24/32/40/80 px avatars (member list, messages, profile popout, voice card): the moon, bar and ring cut-outs stay centred and visible; set yourself Invisible: your avatar shows the ring. If the cut-outs look off at 42%, adjust only the `::after` percentages at :333-335.
- [ ] **Step 4: Commit** ("Bigger status badges (#29)" + Co-Authored-By line).

---

### Task 7: #19 Duplicate channel

**Files:**
- Modify: `crates/app/src/ui/menu.rs:96-160` (`channel_menu`)
- Modify: `CHANGELOG.md`

**Interfaces:** Consumes `POST /api/spaces/{sp}/channels` with `laklak_proto::CreateChannel { name, kind, parent_id, topic, overwrites }` → `Channel`, and `PATCH /api/channels/{id}` with `UpdateChannel { read_only: Some(true), ..Default::default() }`. The server checks overwrites against your own permissions before inserting, so a refused copy leaves nothing behind.

- [ ] **Step 1:** Inside `if can_mod`, for `c.kind` not Category/Thread, after "Edit Channel": `MenuItem::new("Duplicate Channel", …)` that posts the copy (same name, kind, parent, topic, `c.overwrites`), then PATCHes `read_only` when `c.read_only` — the same two `api::call::<_, Channel>` calls `CreateChannel` already makes (modals.rs:370-376), inside `spawn_local`; on success `store().toast(format!("Duplicated #{name}"), false)`, on error `store().error(e)`. No messages are copied.
- [ ] **Step 2: CHANGELOG** under `### New`:

```markdown
- **Duplicate a channel.** Right-click a channel › Duplicate Channel makes an empty copy with the same name, topic,
  category and permissions (read-only too, if the original is).
```

- [ ] **Step 3: Check.** Wasm check, trunk build; preview: duplicate a private read-only text channel and a voice channel: copies appear at the end of the same category with the same permissions (channel › Permissions) and read-only state; as a member with Manage channels but without Manage roles, duplicating a channel whose overwrites grant more than you have shows the server's error and creates nothing.
- [ ] **Step 4: Commit** ("Duplicate channel (#19)" + Co-Authored-By line).

---

### Task 8: #3 Share sound on/off while live

**Files:**
- Modify: `crates/app/glue.js:359-362` (`voiceSetStream`), `:460-487` (`voiceSetScreen`), `:497-502` (`voiceHas`)
- Modify: `crates/app/src/voice.rs:344-361` (`toggle_screen`)
- Modify: `crates/app/src/ui/call.rs:332-334` (GoLive checkbox)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces: `pub fn share_screen(on: bool)` in `voice.rs` (today's `toggle_screen` body with `on` passed in); `toggle_screen()` becomes `share_screen(!screen)`. `voice::has("local:screen_audio")` is true while the share carries a sound track.

- [ ] **Step 1: glue.js.** `voiceSetStream`: after merging, `if (local.screenAudio) local.screenAudio.enabled = stream.audio;` (`voice::apply_stream` already calls it on every change). `voiceHas`: `if (key === "local:screen_audio") return !!local.screenAudio;`. `voiceSetScreen`: call `getDisplayMedia` **before** stopping the old tracks, so a cancelled picker leaves the current share running (today it stops first, glue.js:462-468, and a cancel ends the share with no state update).
- [ ] **Step 2: voice.rs.** Extract `share_screen(on)` as above.
- [ ] **Step 3: call.rs GoLive.** Drop `prop:disabled=live`. Live label: "Share audio (turns on and off right away)"; not-live label unchanged. Under it, when `live() && p().audio && !voice::has("local:screen_audio")` (read `voice::tracks_version().get()` first so it re-renders): `<p class="muted small">"This share started without sound. "<button class="btn link" on:click=|_| voice::share_screen(true)>"Share again with sound"</button></p>`.
- [ ] **Step 4: CHANGELOG** under `### Changed`:

```markdown
- **Share sound on and off while live.** In Stream settings, Share audio now mutes or unmutes the screen's sound at
  once, without picking the window again. If the share started without sound, "Share again with sound" asks for the
  window once more.
```

- [ ] **Step 5: Check.** Wasm check, trunk build; preview with two browsers, share a tab playing audio: unticking Share audio silences it for the viewer within a second, ticking brings it back. Start a share with audio off, open Stream settings, tick it: the re-share line shows; click it and cancel the picker: still live with the old picture (Review Focus 3); click again and pick: sound arrives.
- [ ] **Step 6: Commit** ("Share sound on/off while live (#3)" + Co-Authored-By line).

---

### Task 9: #5a Sounds when someone starts/stops streaming

**Files:**
- Modify: `crates/app/src/sound.rs` (variants, names, derives)
- Modify: `crates/app/glue.js:578-589` (`SOUNDS`)
- Modify: `crates/app/src/store.rs:1473-1481` (`VoiceStateUpdate`) + new pure fn + test
- Modify: `crates/app/src/ui/settings.rs:741` (Sounds hint)
- Modify: `CHANGELOG.md`

**Interfaces:**
- Produces: `Sound::StreamStart`, `Sound::StreamStop` (names `"stream-start"`, `"stream-stop"`); `Sound` gains `Debug, PartialEq`.
- Produces: `pub fn call_sound(prev: Option<&VoiceState>, v: &VoiceState) -> Option<Sound>` in `store.rs`: prev in another channel counts as absent; absent → `Join`; screen false→true → `StreamStart`; true→false → `StreamStop`; else `None`.

- [ ] **Step 1: Failing test** (store.rs tests module)

```rust
#[test]
fn call_sounds() {
    use crate::sound::Sound;
    let st = |ch: Id, screen: bool| VoiceState { user_id: 2, channel_id: ch, muted: false, deafened: false, video: false, screen, joined_at: 0 };
    assert_eq!(call_sound(None, &st(1, true)), Some(Sound::Join));
    assert_eq!(call_sound(Some(&st(9, false)), &st(1, false)), Some(Sound::Join), "moved in from another channel");
    assert_eq!(call_sound(Some(&st(1, false)), &st(1, true)), Some(Sound::StreamStart));
    assert_eq!(call_sound(Some(&st(1, true)), &st(1, false)), Some(Sound::StreamStop));
    assert_eq!(call_sound(Some(&st(1, true)), &st(1, true)), None);
}
```
Run: `cargo test -p laklak-app call_sounds` → FAIL (no fn).

- [ ] **Step 2: Implement** `call_sound`; in `VoiceStateUpdate` replace the `joined` logic with: if `v.user_id != me` and `s.call` is in `v.channel_id`, play `call_sound(prev, &v)` with `settings.sounds`. Add the variants; in `SOUNDS`: `"stream-start": () => tone([587, 880, 1175], 0.1, 0.06, 0.07)`, `"stream-stop": () => tone([1175, 880, 587], 0.1, 0.06, 0.07)`. Re-run → PASS.
- [ ] **Step 3:** Sounds switch hint → "New messages, people joining and leaving calls, screen shares starting and stopping, mute and unmute."
- [ ] **Step 4: CHANGELOG** under `### New`:

```markdown
- **Hear when someone goes live.** In your call, a short rising sound plays when someone starts sharing their screen
  and a falling one when they stop. Settings › Notifications › Sounds turns them off with the others.
```

- [ ] **Step 5: Check.** Full tests, wasm check, trunk build; preview with two accounts in a call: the other starts and stops sharing → rising, then falling sound; your own share plays none; joining with a share already running plays only the join sound.
- [ ] **Step 6: Commit** ("Sounds when someone starts or stops streaming (#5a)" + Co-Authored-By line).

---

### Task 10: Verify and release 0.14.0

**Files:** `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, `crates/desktop/tauri.conf.json` (via `scripts/bump.ps1`)

- [ ] **Step 1: Whole-branch check** in the worktree: full tests, wasm check, trunk build; one preview pass over Tasks 2–9's checks. `CHANGELOG.md` `## Unreleased` holds one entry per task 2–9 (8 entries), each with a bold lead, grouped `### New`, `### Changed`, `### Fixed`.
- [ ] **Step 2: Merge** in the main checkout: `cd W:/Projects/laklak && git merge --ff-only m0-quick-fixes`. Steps 3–7 run in the main checkout.
- [ ] **Step 3:** In `CHANGELOG.md` rename `## Unreleased` to `## [0.14.0] — <today, YYYY-MM-DD>`.
- [ ] **Step 4:** `powershell -ExecutionPolicy Bypass -File scripts/bump.ps1 0.14.0` → commits "Release 0.14.0".
- [ ] **Step 5:** `cargo test -p laklak-app changelog` → `real_changelog` passes with 0.14.0 on top. Then `trunk build --release` and the preview: in a browser signed in to this server with `laklak.whats_new_seen` removed (as a 0.13.3 device has it), reload → the popup shows 0.14.0 (Review Focus 1).
- [ ] **Step 6:** `git commit --amend -m "Release 0.14.0" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`.
- [ ] **Step 7:** Ask the user before pushing. Only after a yes: `git push origin main` (the Release workflow publishes v0.14.0 with this section as notes). Remind them: the Android APK needs Chao; ask testers to retest #12 #13 #14 on 0.14.0.
