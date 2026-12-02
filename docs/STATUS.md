# Where things stand

A short handover for whoever picks the work up next, person or agent. Update it when you stop.

## Last updated: 2026-12-02

* **Latest release: 0.16.1** (profiles unified: one editor, cards show the profile look, nicknames first). Desktop
  installers, server bundle and the Android APK are on the GitHub release; nothing was uploaded to Google Play for
  0.16.x. The server needs no update for 0.16.1 (app-only changes).
* **On main, not released yet:** streams you watch play 150 ms behind (`onRemoteTrack` in `crates/app/glue.js` sets
  `jitterBufferTarget` on the screen-share and share-sound receivers). Not yet tried in a real call. To check: share
  a game at 60 fps and see whether the short drops to 8–15 fps on the viewer's side are smoothed out.

## Open work

* **Native screen capture** (several days): the desktop app captures with Windows' own capture API, encodes on the
  graphics card and sends to the server itself, bypassing the browser, as Discord does. The real fix for capture
  drops while gaming; share sound would move into the same path. Viewers and the server stay as they are.
* **Share sound follows a source switch** in the middle of a share.
* **"captured N fps"** next to the sending line in Stream settings, to tell capture drops from network ones.
* **Steam's terms for game covers** shown on profiles: not checked yet.
* **`full_flow` test** in `crates/server/tests/api.rs` fails now and then; not looked into.
* **Turkish Daily Word hints**: need a read-through by a native speaker.

## Working on the repo

* Release steps and their pitfalls: [DEPLOY.md › Releasing](DEPLOY.md#releasing).
* Every new UI string goes into `locales/en.json`, `tr.json` and `de.json`.
* Changelog entries go into all three `CHANGELOG*.md` files with the same shape, under `## Unreleased` until the
  release renames it.
* No `cargo fmt`; keep lines at 120 characters or less.
* The repo is public: no secrets, server names or addresses, or people's names in it.
