# 0.15 Profile photos Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship tester item #31: up to five photos on your account profile, shown as a row in the profile card, opened in a viewer, edited in Settings › Profile, reportable to the server's admins.

**Architecture:** Photos are ordinary image uploads marked `used = 1` and listed in a new `profile_photos` table (migration 0018). They are not part of `User`/`Ready`: the profile card fetches `GET /api/users/{id}/photos` when it opens, so the "people you blocked see none" rule is per viewer and costs nothing elsewhere. The list is saved through `PATCH /api/me` (`UpdateMe.photos`), released photos go to the existing uploads GC like replaced avatars. Photo reports reuse the `reports` table (`photo = 1`, the photo's upload id in `message_id`), and `delete` on such a report removes just that photo. The UI lives in one new file, `crates/app/src/ui/photos.rs`.

**Tech Stack:** Rust 1.94, Leptos 0.8 (CSR/WASM), leptos_i18n 0.6.3, glue.js, axum + sqlx (SQLite), Trunk. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-29-0.15-soundboard-photos-overlay-design.md` (section "2. Profile photos", "Constraints"). Board **FeatPhotos** on https://claude.ai/artifact/EWUa6ybvHLHHVtsYjbPoGr (v163); local copy `C:\Users\hakan\AppData\Local\Temp\claude\34cc2e7d65ebb810\717883e7-f35c-4e8a-baae-6fa433d99df1\scratchpad\artifact-files\6d645cec-78e9-41f6-ab86-f3bb55a0319f\project\FeatPhotos.dc.html`.

## Global Constraints

- Work in worktree `W:/Projects/laklak-photos` on branch `015-profile-photos` (Task 1 creates it from `main`). This plan file is untracked in the main checkout; read it from there.
- Green before every commit: `cargo test -p laklak-proto -p laklak-server -p laklak-app -p laklak-denoise`; touching app code also `cargo check -p laklak-app --target wasm32-unknown-unknown`; touching UI also `cd crates/app && NO_COLOR=true trunk build --release`.
- Manual checks: `LAKLAK_BIND=127.0.0.1:8091 LAKLAK_DATA=./laklak-data-photos powershell -NoProfile -File scripts/dev.ps1`, then http://127.0.0.1:8091 with two browser profiles (first account = server admin).
- Migration number is **0018** (`0018_profile_photos.sql`); soundboard owns 0017. If 0017 isn't on main yet, sqlx still runs 0018 (it orders by version), so don't wait for it.
- Old clients keep working: every new proto field is `#[serde(default)]` / `Option`. An app that never sends `photos` never changes them; an app on a server without photos (`ServerInfo.photos == false`) shows no photo UI and makes no photo requests.
- Limits, from the spec: at most **5** photos; **JPG, PNG, WebP or GIF**; **≤ 8 MB each** (`8 * 1024 * 1024`), or the server's upload limit if smaller.
- Every new string has en, tr and de text (given in each task; copy it exactly). Glossary from `docs/superpowers/plans/2026-11-29-languages.md`: report = bildir (verb) / şikayet (a report, as in Settings › Şikayetler) / melden, Meldung; space = alan / Space; casual sen / du. New locale keys go in the nested objects of `locales/{en,tr,de}.json` at the dotted path given. Every server error code needs `error.<code>` in all three (`crates/server/tests/error_codes.rs` checks it).
- No synced `Settings` fields: this feature has no per-person setting, so there is no `// photos` block in `store.rs`.
- Shared files touched (expect small merge conflicts with the soundboard and overlay tracks; name them in the commit body): `crates/proto/src/lib.rs` (`ServerInfo`, `UpdateMe`, `Report`), `crates/server/src/lib.rs` (routes, `mod`), `crates/app/src/store.rs` (`Modal`), `crates/app/glue.js` (one appended export), `locales/*.json`, the three CHANGELOGs, `crates/app/style.css` (appended rules).
- CHANGELOG: entries go under `## Unreleased` (add it above `## [0.14.0]` in all three files if missing) in `### New` / `### Yeni` / `### Neu` and `### For people who run or build Laklak` / `### Laklak'ı kuranlar ve geliştirenler için` / `### Für alle, die Laklak betreiben oder bauen`, in the same order in all three (`translated_unreleased_matches_english`). Each entry is one `- **…` line plus indented continuation lines.
- One commit per task; every message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ponytail: shortest working diff, reuse what exists, mark deliberate ceilings with a `ponytail:` comment.
- Line refs are against `main` at `0082cc2`; find places by the named function if they moved.

## Rulings

Decisions the spec and board left open, made here (the user said "dive in"):

1. **Photos are fetched on demand**, `GET /api/users/{id}/photos`, not added to `User`. `User` goes to everyone in one broadcast, so it can't hide photos from just the people someone blocked. No live update event: the card reloads the list each time it opens (`ponytail:` note in the card).
2. **Who may fetch them:** the person themself, or anyone who shares a space or a DM with them (the `db::user_audience` rule, i.e. exactly whose profile you can open today). Anyone else gets 404 `user_not_found`. If the owner blocked the viewer: 200 with `[]`.
3. **Saving:** the photo list is part of the Settings › Profile form and goes with Save (display name, status, about, photos in one `PATCH /api/me`). The avatar keeps saving immediately, as today. A new **Reset** button puts the form back to what's saved. Save keeps its current label "Save" (the board's "Save changes" is that button).
4. **New photos must be unused uploads** (`used = 0`, no message, yours). So your avatar, a space avatar or a space icon can't be listed as a photo, and removing a photo can never delete one of those files. Duplicate ids are dropped silently.
5. **Photo reports reuse `reports`:** new column `photo INTEGER NOT NULL DEFAULT 0`; a photo report has `photo = 1`, `channel_id = 0`, `message_id =` the photo's upload id (ids are unique across tables, so `reports_once` still means one report per person per photo), `content = ''`. Resolving with `delete` removes that photo (resolution `photo_removed`). Admin apps before 0.15 show it as an empty message report whose "Delete message" removes the photo. No new `ReportAction`.
6. **A report keeps no copy of the photo.** The spec says removing a photo deletes the file; if the owner removes it before an admin looks, the report says the photo is no longer on their profile (as a deleted message shows no Delete button today).
7. **Viewer:** arrows and ← → wrap around at the ends; with one photo the arrows and the thumbnail strip are hidden. Clicking a card thumbnail closes the card and opens the viewer (the card sits above modals). "Save photo" downloads in the browser and opens the file in the system browser in the desktop/Android apps (as attachments do). "Copy photo" copies a PNG (a GIF's first frame) through a new `copyImage` in glue.js.
8. **GIF rule = chat's:** thumbnails (card, viewer strip, settings slots) use `StillImage`, which is still until pointed at unless "Play GIFs right away" is on; detection is chat's URL rule (`.gif`). The big viewer image plays, as chat's viewer does.
9. **Card thumbnails are 52 px** (board: 56) so five fit in the 320 px card without scrolling on desktop; on phones the row scrolls sideways.
10. **Reorder is native HTML5 drag and drop** on the settings slots. It works with a mouse; on touch screens it may not (see "For the user" at the end).
11. **Board annotations not built:** the teal "new" badges, the line "Dragging photo 2. Drop it between others to move it.", and the subtitle's "The preview on the right updates as you go" (the board draws no preview, and Settings › Profile has none).
12. **`ServerInfo.photos: bool`** (serde default) tells apps the server has photos, like `moderation` and `totp` do.
13. **The admin toast** "Someone reported a message: Settings › Reports" becomes "New report: Settings › Reports", since a report can now be a photo. The Reports tab hint mentions photos.
14. **Report photo…** shows only for someone else's photo and only when the server has moderation (`ServerInfo.moderation`), like Report Message.

## Review Focus

1. **Listing your avatar (or a space picture) as a photo**, then removing the photo. Expected: refused with `upload_unknown` when saving, so the avatar file is never handed to the GC. (Task 1: avatar id in `photos` → 400.)
2. **Deleting your account with photos.** Expected: the rows and files go with your other uploads (FK cascade from `uploads`), nothing dangles in `profile_photos`. (Task 1: count after `DELETE /api/me`.)
3. **An older app saving the profile** (no `photos` key) or a newer app on an older server. Expected: photos untouched; no Photos section or fetch where `ServerInfo.photos` is false. (Task 1: PATCH with only `about` keeps them; Task 3/4: `photos_on()` gate.)
4. **A reported photo the owner removed before an admin looks.** Expected: report shows "The photo is no longer on their profile.", no Remove button, and `delete` still answers 204 and settles it, never a 500. (Task 2: remove, then resolve.)
5. **A server whose upload limit is below 8 MB** (e.g. `LAKLAK_MAX_UPLOAD_MB=5`). Expected: the hint says 5 MB and the app refuses a 6 MB photo before uploading, with the same text the server would give. (Task 3: `check_file` with a 5 MB limit.)

---

### Task 1: Photos on the server

**Files:**
- Create: `crates/server/migrations/0018_profile_photos.sql`
- Create: `crates/server/src/photos.rs` (+ `mod photos;` in `crates/server/src/lib.rs:4-17`)
- Modify: `crates/proto/src/lib.rs` (consts next to `MAX_ABOUT_LEN` :74; `Photo` after `Presence` :113; `ServerInfo` :849; `UpdateMe` :1046)
- Modify: `crates/server/src/auth.rs` (`info` :159, `update_me` :877)
- Modify: `crates/server/src/gateway.rs:206` (`ServerInfo` in `Ready`)
- Modify: `crates/server/src/lib.rs` (route next to `/api/users/{id}/suspended`)
- Modify: `crates/server/tests/api.rs` (helper `upload_raw`, test `profile_photos`)
- Modify: `locales/{en,tr,de}.json` (`error.*`), `CHANGELOG.md`, `CHANGELOG.tr.md`, `CHANGELOG.de.md`

**Interfaces:**
- Produces (proto):
  - `pub const MAX_PHOTOS: usize = 5;` `pub const MAX_PHOTO_BYTES: u64 = 8 * 1024 * 1024;`
  - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct Photo { pub id: Id, pub url: String }` — doc: "A profile photo (`GET /api/users/{id}/photos`), in the owner's order. `id` is its upload id; `url` as `User.avatar`."
  - `UpdateMe.photos: Option<Vec<Id>>` with `#[serde(default)]` — doc: "Your profile photos, in order (upload ids, at most `MAX_PHOTOS`); `Some([])` removes them all."
  - `ServerInfo.photos: bool` with `#[serde(default)]` — doc: "Profile photos (`GET /api/users/{id}/photos`, `UpdateMe::photos`)." Both server constructors set `photos: true`.
- Produces (server, `crate::photos`):
  - `pub async fn can_see(st: &St, viewer: Id, user: Id) -> R<bool>` — `viewer == user`, or a shared space, or a shared DM (one `SELECT EXISTS … OR EXISTS …` on `members` / `dm_members`, same joins as `db::user_audience`).
  - `pub async fn list(State(st): State<St>, auth: Auth, Path(user): Path<Id>) -> R<Json<Vec<Photo>>>` — 404 `not_found("user_not_found", "user")` unless `can_see`; `[]` when `user` blocked `auth.user` (`blocks.user_id = user AND blocked_id = auth.user`); else `SELECT u.id, u.token, u.filename, u.url FROM profile_photos p JOIN uploads u ON u.id = p.upload_id WHERE p.user_id = ? ORDER BY p.position`, url = `url.unwrap_or_else(|| db::file_url(&token, &filename))`.
  - `pub async fn set(st: &St, me: Id, ids: &[Id]) -> R<()>` — rules below.
  - `pub async fn remove(st: &St, user: Id, photo: Id) -> R<()>` — `DELETE FROM profile_photos WHERE user_id = ? AND upload_id = ?`; if a row went, `auth::release_upload(st, Some(photo))`.
- Route: `.route("/api/users/{id}/photos", get(photos::list))`.

Migration:
```sql
-- Profile photos (#31): up to five images on your account profile, in your order. The files are uploads with
-- used = 1; removing a photo releases its upload to the GC, deleting the upload drops the row.
CREATE TABLE profile_photos (
    upload_id INTEGER PRIMARY KEY REFERENCES uploads(id) ON DELETE CASCADE,
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL
);
CREATE INDEX profile_photos_user ON profile_photos(user_id, position);
-- A report of a profile photo: photo = 1, message_id holds the photo's upload id, channel_id is 0.
ALTER TABLE reports ADD COLUMN photo INTEGER NOT NULL DEFAULT 0;
```

`set` rules, in order:
1. Drop duplicates, keeping the first. More than `MAX_PHOTOS` → `bad("photos_too_many", "at most 5 photos").arg("max", MAX_PHOTOS)`.
2. Each id: `SELECT content_type, size, width FROM uploads WHERE id = ?1 AND owner_id = ?2 AND message_id IS NULL AND (used = 0 OR id IN (SELECT upload_id FROM profile_photos WHERE user_id = ?2))`. No row → `bad("upload_unknown", "unknown upload")` (existing code); `width` NULL → `bad("upload_not_image", …)` (existing); type not one of `image/jpeg`, `image/png`, `image/webp`, `image/gif` → `bad("photo_type", "photos are JPG, PNG, WebP or GIF")`; `size > MAX_PHOTO_BYTES` → `bad("photo_too_large", "a photo is at most 8 MB").arg("max", MAX_PHOTO_BYTES / (1024 * 1024))`. All checks run before anything is written.
3. In one transaction: read the old ids; `DELETE FROM profile_photos WHERE user_id = ?`; insert each new id with `position` = its index; `UPDATE uploads SET used = 1 WHERE id = ?` for each; `UPDATE uploads SET used = 0, created_at = 0 WHERE id = ?` for each old id not in the new list (what `release_upload` does, inside the tx).

`update_me`: after the avatar block, `if let Some(ids) = &req.photos { photos::set(&st, me, ids).await?; }`.

- [ ] **Step 1: Create the worktree**

```bash
cd W:/Projects/laklak && git worktree add W:/Projects/laklak-photos -b 015-profile-photos main
```
All later paths are in `W:/Projects/laklak-photos`.

- [ ] **Step 2: Write the failing API test `profile_photos`** (append to `crates/server/tests/api.rs`, next to `upload_png`)

Add a helper beside `upload_png`: `async fn upload_raw(app: &Router, token: &str, content_type: &str, body: &'static [u8]) -> Id` (same request as `upload_png` with the given content type, `x-filename: f.bin`); make `upload_png` call it with `"image/png"` and the PNG bytes. Add `MAX_PHOTO_BYTES` to the file's `laklak_proto` import.

```rust
#[tokio::test]
async fn profile_photos() {
    let (app, st, data) = open_server().await;
    let (ta, alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    assert_eq!(call(&app, "GET", "/api/info", None, None).await.1["photos"], true);
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;
    let mut p = vec![];
    for _ in 0..6 { p.push(upload_png(&app, &tb).await); }
    let set = |ids: Value| { let (app, tb) = (app.clone(), tb.clone()); async move { call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": ids}))).await } };
    let photos = |t: String| { let app = app.clone(); async move { call(&app, "GET", &format!("/api/users/{bob}/photos"), Some(&t), None).await } };
    let ids = |v: &Value| v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect::<Vec<Id>>();
    let used = |id: Id| { let db = st.db.clone(); async move { sqlx::query_as::<_, (i64, i64)>("SELECT used, created_at FROM uploads WHERE id = ?").bind(id).fetch_one(&db).await.unwrap() } };
    let code = |r: (StatusCode, Value)| (r.0, r.1["code"].as_str().map(String::from));
    let bad = |c: &str| (StatusCode::BAD_REQUEST, Some(c.to_string()));

    assert_eq!(code(set(json!(p)).await), bad("photos_too_many"));
    assert_eq!(set(json!([p[0], p[1], p[2]])).await.0, StatusCode::OK);
    let (s, v) = photos(ta.clone()).await;
    assert_eq!((s, ids(&v)), (StatusCode::OK, vec![p[0], p[1], p[2]]));
    assert!(v[0]["url"].as_str().unwrap().starts_with("/files/"));
    assert_eq!(photos(tb.clone()).await.0, StatusCode::OK, "your own");
    assert_eq!(photos(tc.clone()).await.0, StatusCode::NOT_FOUND, "carol shares nothing with bob");
    assert_eq!(used(p[1]).await.0, 1);
    // Reorder and remove one: it goes to the uploads GC.
    assert_eq!(set(json!([p[2], p[0], p[2]])).await.0, StatusCode::OK);
    assert_eq!(ids(&photos(ta.clone()).await.1), [p[2], p[0]], "duplicates dropped");
    assert_eq!(used(p[1]).await, (0, 0));
    // What can't be a photo; a refused save changes nothing.
    let txt = upload_raw(&app, &tb, "text/plain", b"hello").await;
    assert_eq!(code(set(json!([txt])).await), bad("upload_not_image"));
    let bmp = upload_raw(&app, &tb, "image/bmp", PNG_2X3).await;
    assert_eq!(code(set(json!([bmp])).await), bad("photo_type"));
    sqlx::query("UPDATE uploads SET size = ? WHERE id = ?").bind(MAX_PHOTO_BYTES as i64 + 1).bind(p[3]).execute(&st.db).await.unwrap();
    let (s, e) = set(json!([p[3]])).await;
    assert_eq!((s, e["code"].as_str(), e["args"]["max"].as_str()), (StatusCode::BAD_REQUEST, Some("photo_too_large"), Some("8")));
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"avatar": p[4]}))).await.0, StatusCode::OK);
    assert_eq!(code(set(json!([p[4]])).await), bad("upload_unknown"), "the avatar can't double as a photo");
    let a1 = upload_png(&app, &ta).await;
    assert_eq!(code(set(json!([a1])).await), bad("upload_unknown"), "someone else's upload");
    assert_eq!(ids(&photos(ta.clone()).await.1), [p[2], p[0]]);
    // People bob blocked see none; unblocking brings them back.
    assert_eq!(call(&app, "PUT", &format!("/api/me/blocks/{alice}"), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(photos(ta.clone()).await, (StatusCode::OK, json!([])));
    assert_eq!(call(&app, "DELETE", &format!("/api/me/blocks/{alice}"), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(ids(&photos(ta.clone()).await.1).len(), 2);
    // An app that doesn't know photos leaves them alone.
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"about": "hi"}))).await.0, StatusCode::OK);
    assert_eq!(ids(&photos(ta.clone()).await.1).len(), 2);
    // Deleting the account takes them along.
    assert_eq!(call(&app, "DELETE", "/api/me", Some(&tb), Some(json!({"password": "hunter2hunter2"}))).await.0, StatusCode::NO_CONTENT);
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profile_photos WHERE user_id = ?").bind(bob).fetch_one(&st.db).await.unwrap();
    assert_eq!(left, 0);
    std::fs::remove_dir_all(data).ok();
}
```
(`PNG_2X3`: lift the PNG literal out of `upload_png` into a `const PNG_2X3: &[u8]`.)

- [ ] **Step 3: Run it to see it fail**

Run: `cargo test -p laklak-server --test api profile_photos` → FAIL (`info["photos"]` is null; route missing).

- [ ] **Step 4: Implement** the migration, proto items, `photos.rs`, the `update_me` hook, the route and `photos: true` in both `ServerInfo` constructors. Add locale keys (`error.*`):

| key | en | tr | de |
|---|---|---|---|
| `error.photo_type` | Photos can be JPG, PNG, WebP or GIF. | Fotoğraflar JPG, PNG, WebP veya GIF olabilir. | Fotos können JPG, PNG, WebP oder GIF sein. |
| `error.photo_too_large` | A photo can be at most {{ max }} MB. | Bir fotoğraf en fazla {{ max }} MB olabilir. | Ein Foto darf höchstens {{ max }} MB groß sein. |
| `error.photos_too_many` | At most {{ max }} photos. | En fazla {{ max }} fotoğraf. | Höchstens {{ max }} Fotos. |

- [ ] **Step 5: Run the tests**

Run: `cargo test -p laklak-server --test api profile_photos` → PASS; `cargo test -p laklak-server --test error_codes` → PASS; then the full green command.

- [ ] **Step 6: CHANGELOG** (add `## Unreleased` + the operator heading where missing), under the operator heading:

en:
```
- **Database migration 0018** adds `profile_photos` and `reports.photo`. `GET /api/users/{id}/photos` lists someone's
  profile photos (for people who share a space or a DM with them; an empty list for people they blocked), `PATCH /api/me`
  takes `photos` (upload ids in order, at most 5, JPG/PNG/WebP/GIF up to 8 MB) and `ServerInfo.photos` tells apps the
  server has them. Removed photos go to the uploads clean-up like replaced avatars.
```
tr:
```
- **0018 numaralı veritabanı geçişi** `profile_photos` tablosunu ve `reports.photo` sütununu ekler.
  `GET /api/users/{id}/photos` birinin profil fotoğraflarını listeler (onunla bir alanı ya da DM'i paylaşanlara;
  engellediği kişilere boş liste), `PATCH /api/me` `photos` alır (sıralı yükleme kimlikleri, en fazla 5, 8 MB'a kadar
  JPG/PNG/WebP/GIF) ve `ServerInfo.photos` uygulamalara sunucuda fotoğraf olduğunu söyler. Kaldırılan fotoğraflar,
  değiştirilen avatarlar gibi yükleme temizliğine gider.
```
de:
```
- **Datenbankmigration 0018** fügt `profile_photos` und `reports.photo` hinzu. `GET /api/users/{id}/photos` listet die
  Profilfotos einer Person (für alle, die mit ihr einen Space oder eine DM teilen; leer für Leute, die sie blockiert
  hat), `PATCH /api/me` nimmt `photos` (Upload-IDs in Reihenfolge, höchstens 5, JPG/PNG/WebP/GIF bis 8 MB), und
  `ServerInfo.photos` sagt den Apps, dass der Server Fotos kann. Entfernte Fotos gehen wie ersetzte Avatare an die
  Upload-Bereinigung.
```

- [ ] **Step 7: Commit**

```bash
git add crates/server/migrations/0018_profile_photos.sql crates/server/src/photos.rs crates/server/src/lib.rs crates/server/src/auth.rs crates/server/src/gateway.rs crates/proto/src/lib.rs crates/server/tests/api.rs locales CHANGELOG.md CHANGELOG.tr.md CHANGELOG.de.md
git commit -m "Profile photos on the server: list, save, GC

Shared files: proto ServerInfo/UpdateMe, server lib.rs routes, locales, changelogs.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Photo reports on the server

**Files:**
- Modify: `crates/proto/src/lib.rs:975-990` (`Report`)
- Modify: `crates/server/src/moderation.rs` (`report` :43, `list` :96, `resolve` :144)
- Modify: `crates/server/src/lib.rs` (route next to the Task 1 one)
- Modify: `crates/server/tests/api.rs` (test `photo_reports`)
- Modify: `locales/{en,tr,de}.json` (`error.*`), the three CHANGELOGs

**Interfaces:**
- Consumes: Task 1's `photos::can_see`, `photos::remove`, `profile_photos`, `reports.photo`.
- Produces (proto `Report`, both `#[serde(default)]`): `pub photo: bool` — "a profile photo: `message_id` is the photo's upload id, `channel_id` is 0"; `pub photo_url: Option<String>` — "the photo, while it is still on the profile". For a photo report `message_exists` means "still on the profile".
- Produces (server): `pub async fn report_photo(State(st): State<St>, auth: Auth, Path((user, photo)): Path<(Id, Id)>, Json(req): Json<ReportReq>) -> R<StatusCode>`; route `.route("/api/users/{id}/photos/{photo}/report", post(moderation::report_photo))`.
- Refactor in `moderation.rs`: everything in `report` from the reason check to `notify_admins` moves into `async fn file_report(st: &St, reporter: Id, author: Id, channel: Id, item: Id, content: &str, reason: &str, photo: bool) -> R<()>` (the INSERT gains the `photo` column). `report` keeps its access and own-message checks and calls it.

`report_photo`: `can_see(auth.user, user)` else `not_found("user_not_found", "user")`; `user == auth.user` → `bad("report_own_photo", "that's your own photo")`; no `profile_photos` row `(user, photo)` → `not_found("photo_not_found", "photo")`; then `file_report(&st, auth.user, user, 0, photo, "", &req.reason, true)`.

`list`: select `r.photo` and, via `LEFT JOIN profile_photos p ON r.photo = 1 AND p.upload_id = r.message_id LEFT JOIN uploads u ON u.id = p.upload_id`, `u.token`, `u.filename`, `u.url`; `message_exists` = `CASE WHEN r.photo = 1 THEN p.upload_id IS NOT NULL ELSE EXISTS(SELECT 1 FROM messages m WHERE m.id = r.message_id) END`; `photo_url` built as in `photos::list`. (The row tuple outgrows sqlx's tuple limit of 16 if you add 4 columns to the 12; use a `#[derive(sqlx::FromRow)] struct ReportRow` if it does.)

`resolve`: also read `photo`; for `Delete` on a photo report: `if let Some(a) = author { photos::remove(&st, a, mid).await?; }` and resolution `"photo_removed"` (the purge branch stays for messages).

- [ ] **Step 1: Write the failing API test `photo_reports`**

```rust
#[tokio::test]
async fn photo_reports() {
    let (app, st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await; // first account: server admin
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    let (td, _) = signup(&app, "dave", "Dave").await;
    // alice's space; bob and carol join (as in profile_photos); dave shares nothing
    let (p0, p1) = (upload_png(&app, &tb).await, upload_png(&app, &tb).await);
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": [p0, p1]}))).await.0, StatusCode::OK);
    let report = |t: String, photo: Id| { let app = app.clone(); async move {
        call(&app, "POST", &format!("/api/users/{bob}/photos/{photo}/report"), Some(&t), Some(json!({"reason": "spam"}))).await } };
    assert_eq!(report(tc.clone(), p0).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report(tc.clone(), p0).await.0, StatusCode::NO_CONTENT, "again: still one report");
    assert_eq!(report(tb.clone(), p0).await.1["code"], "report_own_photo");
    let a1 = upload_png(&app, &ta).await;
    assert_eq!(report(tc.clone(), a1).await.1["code"], "photo_not_found");
    assert_eq!(report(td.clone(), p0).await.1["code"], "user_not_found");
    let open = |list: &Value| list["reports"].as_array().unwrap().iter().filter(|r| r["resolved_at"].is_null()).cloned().collect::<Vec<Value>>();
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    let r = &open(&list)[0];
    assert_eq!((r["photo"].clone(), r["message_id"].clone(), r["message_exists"].clone(), r["author_id"].clone()), (json!(true), json!(p0), json!(true), json!(bob)));
    assert!(r["photo_url"].as_str().unwrap().starts_with("/files/"));
    let rid = r["id"].as_i64().unwrap();
    assert_eq!(call(&app, "POST", &format!("/api/reports/{rid}/resolve"), Some(&ta), Some(json!({"action": "delete"}))).await.0, StatusCode::NO_CONTENT);
    let (_, v) = call(&app, "GET", &format!("/api/users/{bob}/photos"), Some(&tc), None).await;
    assert_eq!(v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect::<Vec<_>>(), [p1], "only that photo goes");
    let used: i64 = sqlx::query_scalar("SELECT used FROM uploads WHERE id = ?").bind(p0).fetch_one(&st.db).await.unwrap();
    assert_eq!(used, 0);
    // The owner removed it before an admin looked.
    assert_eq!(report(tc.clone(), p1).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": []}))).await.0, StatusCode::OK);
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    let r = &open(&list)[0];
    assert_eq!((r["message_exists"].clone(), r["photo_url"].clone()), (json!(false), Value::Null));
    let rid = r["id"].as_i64().unwrap();
    assert_eq!(call(&app, "POST", &format!("/api/reports/{rid}/resolve"), Some(&ta), Some(json!({"action": "delete"}))).await.0, StatusCode::NO_CONTENT);
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    assert!(list["reports"].as_array().unwrap().iter().all(|r| r["resolution"] == "photo_removed"));
    std::fs::remove_dir_all(data).ok();
}
```

- [ ] **Step 2: Run** `cargo test -p laklak-server --test api photo_reports` → FAIL (route missing).

- [ ] **Step 3: Implement** as described. Locale keys:

| key | en | tr | de |
|---|---|---|---|
| `error.report_own_photo` | That's your own photo. | Bu senin kendi fotoğrafın. | Das ist dein eigenes Foto. |
| `error.photo_not_found` | Photo not found. | Fotoğraf bulunamadı. | Foto nicht gefunden. |

- [ ] **Step 4: Run** `cargo test -p laklak-server --test api photo_reports` and `full_flow` (message reports unchanged) → PASS; then the full green command.

- [ ] **Step 5: CHANGELOG**, operator heading, after Task 1's entry:

en:
```
- **Photo reports:** `POST /api/users/{id}/photos/{photo}/report` (same body as a message report) files a report with
  `photo: true` and the photo's upload id as `message_id`; `Report.photo_url` is set while the photo is still on the
  profile. Resolving it with `delete` removes just that photo (resolution `photo_removed`). Admin apps before 0.15 show
  it as an empty message report whose Delete removes the photo.
```
tr:
```
- **Fotoğraf şikayetleri:** `POST /api/users/{id}/photos/{photo}/report` (gövdesi mesaj şikayetindekiyle aynı),
  `photo: true` olan ve fotoğrafın yükleme kimliğini `message_id` olarak taşıyan bir şikayet açar; fotoğraf profilde
  durdukça `Report.photo_url` dolu gelir. `delete` ile çözmek yalnızca o fotoğrafı kaldırır (çözüm `photo_removed`).
  0.15 öncesi yönetici uygulamaları onu boş bir mesaj şikayeti olarak gösterir; oradaki Sil fotoğrafı kaldırır.
```
de:
```
- **Fotomeldungen:** `POST /api/users/{id}/photos/{photo}/report` (Body wie bei einer Nachrichtenmeldung) legt eine
  Meldung mit `photo: true` und der Upload-ID des Fotos als `message_id` an; `Report.photo_url` ist gesetzt, solange das
  Foto noch im Profil ist. Mit `delete` erledigt, wird genau dieses Foto entfernt (Erledigung `photo_removed`).
  Admin-Apps vor 0.15 zeigen sie als leere Nachrichtenmeldung, deren Löschen das Foto entfernt.
```

- [ ] **Step 6: Commit** (proto, moderation.rs, lib.rs, api.rs, locales, CHANGELOGs), message `Photo reports: report a profile photo, admins remove just that one` + a body line naming the shared files + the Co-Authored-By line.

---

### Task 3: Photos in Settings › Profile (board FeatPhotos 3)

**Files:**
- Create: `crates/app/src/ui/photos.rs` (+ `mod photos;` in `crates/app/src/ui/mod.rs:3-22`)
- Modify: `crates/app/src/ui/settings.rs:610-672` (`ProfileTab`)
- Modify: `crates/app/src/ui/embed.rs:29-90` (`StillImage`)
- Modify: `crates/app/src/ui/icons.rs` (new `"image"`)
- Modify: `crates/app/style.css` (append), `locales/{en,tr,de}.json`

**Interfaces:**
- Consumes: Task 1's `Photo`, `MAX_PHOTOS`, `MAX_PHOTO_BYTES`, `UpdateMe.photos`, `ServerInfo.photos`, `GET /api/users/{id}/photos`.
- Produces (`crate::ui::photos`, plain Rust, unit-tested):
  - `pub fn photos_on() -> bool` — `store().info.with(|i| i.as_ref().is_some_and(|i| i.photos))` (reactive).
  - `pub fn photo_limit(max_upload: u64) -> u64` — `MAX_PHOTO_BYTES.min(max_upload)`.
  - `pub fn check_file(content_type: &str, size: u64, max_upload: u64) -> Result<(), (&'static str, u64)>` — `Err(("error.photo_type", mb))` for a type outside jpeg/png/webp/gif, `Err(("error.photo_too_large", mb))` when `size > photo_limit(max_upload)`; `mb = photo_limit(max_upload) / (1024 * 1024)`. The keys are the server's, so the text matches.
  - `pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize)` — remove at `from`, insert at `to.min(v.len())` (after the removal); out-of-range `from` = no-op.
  - `pub fn step(i: usize, len: usize, forward: bool) -> usize` — wraps around; `len == 0` → 0. (Task 4 uses it.)
  - `pub async fn load(user: Id) -> Vec<Photo>` — `api::get(&format!("/api/users/{user}/photos"))`, any error → empty (`photos_on()` is checked by callers).
  - `#[component] pub fn PhotoSlots(photos: RwSignal<Vec<Photo>>, uploading: RwSignal<u32>) -> impl IntoView` — the settings editor.
- Produces (`embed.rs`): `StillImage` gains `#[prop(optional)] on_open: Option<Callback<()>>`; when set, a click runs it instead of opening `Modal::Image`. Existing call sites unchanged.

- [ ] **Step 1: Write the failing test** (`photos.rs` `#[cfg(test)]`)

```rust
#[test]
fn photo_helpers() {
    let mut v = vec![1, 2, 3, 4];
    move_item(&mut v, 1, 3);
    assert_eq!(v, [1, 3, 4, 2]);
    move_item(&mut v, 3, 0);
    assert_eq!(v, [2, 1, 3, 4]);
    move_item(&mut v, 2, 9);
    assert_eq!(v, [2, 1, 4, 3], "past the end = last");
    assert_eq!((step(0, 4, false), step(3, 4, true), step(0, 1, true), step(0, 0, true)), (3, 0, 0, 0));
    const MB: u64 = 1024 * 1024;
    assert_eq!(check_file("image/png", 3 * MB, 100 * MB), Ok(()));
    assert_eq!(check_file("image/bmp", MB, 100 * MB), Err(("error.photo_type", 8)));
    assert_eq!(check_file("image/jpeg", 8 * MB + 1, 100 * MB), Err(("error.photo_too_large", 8)));
    assert_eq!(check_file("image/gif", 6 * MB, 5 * MB), Err(("error.photo_too_large", 5)), "the server's smaller limit wins");
}
```

- [ ] **Step 2: Run** `cargo test -p laklak-app photo_helpers` → FAIL (module missing).

- [ ] **Step 3: Implement the helpers.** Run the test → PASS.

- [ ] **Step 4: `StillImage` `on_open`, the `image` icon, and `PhotoSlots`**

Icon `"image" => &["M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z", "M11 9a2 2 0 1 1-4 0 2 2 0 0 1 4 0z", "m21 15-5-5L5 21"]` (the board's add-photo glyph).

`PhotoSlots` (board 3), under About me:
- Header row (`.profile-label` style, flex): **Photos** left, muted `{n} of {max}` right.
- A wrapping row of 96×120 slots (`.photo-slot`), one per photo: `StillImage` (`class="photo-slot-img"`, `on_open` = a no-op, so a click never closes Settings), an `×` button top right (`aria-label` = `settings.profile.remove_photo` with `n`) that removes it from `photos`, and its 1-based number bottom left (`.photo-n`). Each slot is `draggable="true"`: `dragstart` stores its index in a local `RwSignal<Option<usize>>` and calls `data_transfer().set_data("text/plain", "")` (Firefox needs data); `dragover` → `prevent_default()`; `drop` on slot `j` → `photos.update(|v| move_item(v, from, j))`; `dragend` clears. The dragged slot gets `.dragging` (board: `rotate(-3deg) translateY(-6px)`, accent ring, shadow).
- While `photos.len() + uploading < MAX_PHOTOS`: an "Add photo" slot (`<label class="photo-slot photo-add">`, dashed border, `image` icon, **Add photo**) holding a hidden `<input type="file" accept="image/jpeg,image/png,image/webp,image/gif" multiple>`. On change, for each file up to the free slots: `check_file(&f.type_(), f.size() as u64, max_upload)` → on `Err((key, mb))` `store().toast(i18n::text(key, &[("max", &mb.to_string())]), true)`; else `uploading += 1`, `api::upload(&f, &f.name(), None)`, push `Photo { id: a.id, url: a.url }`, `uploading -= 1` (errors → `store().error(e)`). Clear the input's value afterwards so the same file can be picked again.
- Hint under the row (muted small): `settings.profile.photos_hint` with `size` = `util::file_size(photo_limit(max_upload))`.
- `max_upload` = `store().info.with_untracked(|i| i.as_ref().map_or(MAX_PHOTO_BYTES, |i| i.max_upload_bytes))`.

- [ ] **Step 5: Wire it into `ProfileTab`**
- `photos` / `saved_photos: RwSignal<Vec<Photo>>`, `uploading: RwSignal<u32>`; when `photos_on()`, `spawn_local` `load(me.id)` into both.
- In the form, right after the About me `<label>`: `<Show when=photos_on><PhotoSlots photos uploading/></Show>`.
- Submit adds `photos: photos_on().then(|| photos.get_untracked().iter().map(|p| p.id).collect())`; on `Ok`, `saved_photos.set(photos.get_untracked())` (next to the existing `me`/`users` updates).
- The buttons row becomes **Reset** (`btn`, type `button`: `display`, `custom`, `about` from `s.me.get_untracked()`, `photos` from `saved_photos`) then **Save** (unchanged label, `disabled` while `uploading > 0`), then the "Saved" flash.

- [ ] **Step 6: CSS** (append to `style.css`):
```css
.photos-head { display: flex; align-items: center; gap: 6px; }
.photos-head .muted { margin-left: auto; font-weight: 500; text-transform: none; }
.photo-slots { display: flex; flex-wrap: wrap; gap: 10px; }
.photo-slot { position: relative; width: 96px; height: 120px; border-radius: 10px; overflow: hidden; flex: none; cursor: grab; }
.photo-slot :is(img, canvas), .photo-slot .gif-still { width: 100%; height: 100%; object-fit: cover; display: block; }
.photo-slot.dragging { transform: rotate(-3deg) translateY(-6px); box-shadow: 0 10px 24px rgba(0,0,0,.5), 0 0 0 2px var(--accent); }
.photo-slot .photo-x { position: absolute; right: 6px; top: 6px; width: 24px; height: 24px; border-radius: 50%; background: rgba(12,12,34,.8); color: #fff; display: grid; place-items: center; border: 0; padding: 0; }
.photo-n { position: absolute; left: 6px; bottom: 6px; font-size: 11px; font-weight: 700; background: rgba(12,12,34,.75); color: #fff; border-radius: 4px; padding: 0 6px; }
.photo-add { border: 2px dashed var(--border-soft); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; color: var(--muted); font-size: 13px; cursor: pointer; }
```
(`.gif-still canvas { height: auto }` from chat must lose to `.photo-slot` here: check in the browser and raise specificity if it doesn't.)

- [ ] **Step 7: Locale keys**

| key | en | tr | de |
|---|---|---|---|
| `settings.profile.photos` | Photos | Fotoğraflar | Fotos |
| `settings.profile.photos_count` | {{ n }} of {{ max }} | {{ n }}/{{ max }} | {{ n }} von {{ max }} |
| `settings.profile.add_photo` | Add photo | Fotoğraf ekle | Foto hinzufügen |
| `settings.profile.remove_photo` | Remove photo {{ n }} | {{ n }}. fotoğrafı kaldır | Foto {{ n }} entfernen |
| `settings.profile.photos_hint` | JPG, PNG, WebP or GIF, up to {{ size }} each. The small squares are cut from the middle; the big view shows the whole photo. | JPG, PNG, WebP veya GIF, her biri en fazla {{ size }}. Küçük kareler ortadan kırpılır; büyük görünüm fotoğrafın tamamını gösterir. | JPG, PNG, WebP oder GIF, je bis zu {{ size }}. Die kleinen Quadrate sind aus der Mitte geschnitten; die große Ansicht zeigt das ganze Foto. |
| `settings.profile.reset` | Reset | Sıfırla | Zurücksetzen |

- [ ] **Step 8: Build checks** — `cargo test -p laklak-app` (key parity + `locale_keys`), wasm check, trunk build.

- [ ] **Step 9: Manual check** — Settings › Profile: "0 of 5", Add photo takes several files at once, a BMP or a 9 MB JPG toasts the error and uploads nothing; slots show numbers, × removes, dragging a slot moves it (mouse); Reset brings back the saved set; Save then reopen Settings: same order. In Türkçe and Deutsch nothing overflows a slot. A GIF slot is still until hovered (with "Play GIFs right away" off). With `LAKLAK_MAX_UPLOAD_MB=5` the hint says 5 MB.

- [ ] **Step 10: Commit** (photos.rs, ui/mod.rs, settings.rs, embed.rs, icons.rs, style.css, locales), message `Settings › Profile: up to five photos, drag to reorder, Reset` + Co-Authored-By line.

---

### Task 4: Photos row in the profile card and the viewer (board FeatPhotos 1–2)

**Files:**
- Modify: `crates/app/src/ui/photos.rs` (`PhotoRow`, `PhotoViewer`)
- Modify: `crates/app/src/ui/members.rs:108-196` (`Profile`)
- Modify: `crates/app/src/store.rs:318-350` (`Modal`)
- Modify: `crates/app/src/ui/modals.rs:14-55` (`ModalHost`)
- Modify: `crates/app/src/util.rs` (`is_swipe`, `save_url`, test), `crates/app/src/ui/mod.rs:243-251` (use `is_swipe`)
- Modify: `crates/app/glue.js` (append `copyImage`), `crates/app/src/ui/icons.rs`, `crates/app/style.css`, `locales/*.json`, the three CHANGELOGs

**Interfaces:**
- Consumes: Task 3's `photos_on`, `load`, `step`, `StillImage` `on_open`.
- Produces:
  - `Modal::Photos { user: Id, photos: Vec<Photo>, index: usize }` (doc: "Someone's profile photos, big, from photo `index`").
  - `#[component] pub fn PhotoRow(user: Id) -> impl IntoView` and `#[component] pub fn PhotoViewer(user: Id, photos: Vec<Photo>, index: usize) -> impl IntoView` in `photos.rs`.
  - `util::is_swipe(dx: i32, dy: i32, ms: i64) -> bool` — `dx.abs() >= 60 && dy.abs() * 2 < dx.abs() && ms < 800` (the condition now inline in `Shell`, which calls it instead).
  - `util::save_url(url: &str)` — desktop/Android app (`desktop::is_tauri()`): `desktop::open_url(url)`; browser: create an `<a>` with `href` and an empty `download` attribute, `click()` it.
  - glue.js `export async function copyImage(url)` → `true`/`false`: `navigator.clipboard.write([new ClipboardItem({'image/png': png})])` where `png` is a *promise* (keeps the click's user activation) that fetches the URL and, unless the blob is already `image/png`, draws `createImageBitmap(blob)` on a canvas and resolves `canvas.toBlob(…, 'image/png')`; any throw → `false`. Bound in `photos.rs` as `#[wasm_bindgen(module = "/glue.js")] extern "C" { #[wasm_bindgen(js_name = copyImage)] async fn copy_image(url: &str) -> JsValue; }` (as `desktop.rs` does).
  - Icons `"chevron-left" => &["m15 18-6-6 6-6"]`, `"chevron-right" => &["m9 18 6-6-6-6"]`.

- [ ] **Step 1: Write the failing test** (`util.rs` tests module)

```rust
#[test]
fn swipes() {
    assert!(is_swipe(-80, 10, 300));
    assert!(!is_swipe(40, 0, 100), "too short");
    assert!(!is_swipe(80, 50, 300), "too steep");
    assert!(!is_swipe(80, 0, 900), "too slow");
}
```
Run `cargo test -p laklak-app swipes` → FAIL; add `is_swipe`, use it in `Shell`'s `touchend` → PASS.

- [ ] **Step 2: `PhotoRow` in the card** (board 1). In `Profile`, between the About me section and "Member since": `<Show when=photos_on><photos::PhotoRow user=user/></Show>`. `PhotoRow` loads `load(user)` once on mount (`// ponytail: fetched per open, no live updates`) and renders nothing while empty; otherwise a `.profile-section` with a `.photos-head` (**Photos** label from `members.photos`, the count muted on the right) and a `.photo-row` of 52 px square thumbs: `StillImage` (`class="photo-thumb"`, `alt` = `photos.of` with `n`/`count`, `on_open` = `s.popout.set(None); s.modal.set(Some(Modal::Photos { user, photos, index: i }))`). Raise `Profile`'s assumed height `h` from 420 to 500 so a card with photos stays on screen.

- [ ] **Step 3: `PhotoViewer`** (board 2). `ModalHost`: dispatch `Modal::Photos { user, photos, index }` and treat it as `image` (`matches!(m, Modal::Image(_) | Modal::Photos { .. })`). `at = RwSignal::new(index)`. Markup inside `.photo-viewer` (fixed, inset 0, so the whole screen is the viewer):
  - Top left `.pv-who`: `<Avatar user size=32/>`, bold display name, muted tiny `photos.of` (`n` = at+1, `count`).
  - Top right `.pv-tools`: `more` button (`aria-label` `photos.more`) opening `s.menu` at the button's bottom-left with items **Save photo** (`util::save_url(&api::url(&p.url))`), **Copy photo** (`spawn_local`: `copy_image` → toast `photos.copied`, or `photos.copy_failed` as an error), and — Task 5 — the Report item; then `x` button (`aria-label` `photos.close`) → `s.modal.set(None)`.
  - The photo: `<img class="pv-photo" src=… alt=photos.of>` (`object-fit: contain`, whole, never cropped).
  - When `len > 1`: `.pv-prev` / `.pv-next` round buttons (`chevron-left` / `chevron-right`, `aria-label` `photos.prev` / `photos.next`) → `at.update(|i| *i = step(*i, len, fwd))`; and a bottom `.pv-strip` of 40 px `StillImage` thumbs, `.sel` on the current one (accent ring), others at opacity .6, `on_open` = jump there.
  - Keys: `window_event_listener(ev::keydown, …)` for `ArrowLeft` / `ArrowRight` (no modifiers) → step; removed in `on_cleanup`. Esc already closes the menu first, then the modal (`App`'s handler).
  - Phones: `on:touchstart` keeps the start point and time, `on:touchend` steps when `util::is_swipe(dx, dy, ms)` (finger moving left = next).

- [ ] **Step 4: CSS** (append):
```css
.photo-row { display: flex; gap: 7px; overflow-x: auto; }
.photo-thumb, .photo-row .gif-still { width: 52px; height: 52px; border-radius: 8px; object-fit: cover; flex: none; cursor: zoom-in; }
.photo-viewer { position: fixed; inset: 0; background: rgba(6,6,18,.96); color: #f0f1fa; display: grid; place-items: center; padding: 72px 72px 84px; }
.pv-who { position: absolute; left: 16px; top: 14px; display: flex; align-items: center; gap: 10px; text-align: left; line-height: 1.2; }
.pv-tools { position: absolute; right: 14px; top: 12px; display: flex; gap: 8px; }
.pv-tools button, .pv-prev, .pv-next { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; border: 0; padding: 0; color: #f0f1fa; background: rgba(12,12,34,.7); }
.pv-prev, .pv-next { position: absolute; top: 50%; transform: translateY(-50%); }
.pv-prev { left: 24px; } .pv-next { right: 24px; }
.pv-photo { max-width: 100%; max-height: 100%; object-fit: contain; border-radius: 6px; }
.pv-strip { position: absolute; left: 0; right: 0; bottom: 22px; display: flex; justify-content: center; gap: 8px; }
.pv-strip :is(img, canvas, .gif-still) { width: 40px; height: 40px; border-radius: 8px; object-fit: cover; opacity: .6; }
.pv-strip .sel :is(img, canvas) { opacity: 1; box-shadow: 0 0 0 2px #1f2040, 0 0 0 4px var(--accent); }
@media (max-width: 560px) { .photo-viewer { padding: 64px 8px 76px; } .pv-prev, .pv-next { display: none; } }
```

- [ ] **Step 5: Locale keys**

| key | en | tr | de |
|---|---|---|---|
| `members.photos` | Photos | Fotoğraflar | Fotos |
| `photos.of` | Photo {{ n }} of {{ count }} | Fotoğraf {{ n }}/{{ count }} | Foto {{ n }} von {{ count }} |
| `photos.prev` | Previous photo | Önceki fotoğraf | Vorheriges Foto |
| `photos.next` | Next photo | Sonraki fotoğraf | Nächstes Foto |
| `photos.more` | More | Daha fazla | Mehr |
| `photos.close` | Close | Kapat | Schließen |
| `photos.save` | Save photo | Fotoğrafı kaydet | Foto speichern |
| `photos.copy` | Copy photo | Fotoğrafı kopyala | Foto kopieren |
| `photos.copied` | Photo copied. | Fotoğraf kopyalandı. | Foto kopiert. |
| `photos.copy_failed` | Couldn't copy the photo. | Fotoğraf kopyalanamadı. | Das Foto konnte nicht kopiert werden. |

- [ ] **Step 6: Build checks** — `cargo test -p laklak-app`, wasm check, trunk build.

- [ ] **Step 7: Manual check (two users sharing a space; B has 4 photos, one a GIF)** — A clicks B's name: the Photos row with "4" sits under About me, the GIF is still until hovered; clicking photo 2 closes the card and opens the viewer on "Photo 2 of 4", whole and uncropped; arrows, ← → and the strip move (4 → 1 wraps); Esc closes the menu if open, else the viewer; ⋯ › Save photo downloads it (web) / opens it in the browser (desktop app); Copy photo pastes into the composer as an image. B blocks A → A's card shows no Photos row. Phone width (preview mobile preset): the row scrolls sideways, swipe moves in the viewer, the prev/next buttons hide. A user with one photo: no arrows, no strip. Türkçe and Deutsch: no overflow.

- [ ] **Step 8: CHANGELOG** under `### New` / `### Yeni` / `### Neu`:

en:
```
- **Photos on your profile.** Add up to five photos under About me in Settings › Profile and drag them into order.
  They show as a row in your profile card, the same in every space; click one to see it whole, with arrows (or ← →) to
  the others, Save photo and Copy photo. People you blocked don't see them.
```
tr:
```
- **Profilinde fotoğraflar.** Ayarlar › Profil'de Hakkımda'nın altına en fazla beş fotoğraf ekle ve sürükleyerek
  sırala. Profil kartında bir sıra halinde görünürler, her alanda aynı; birine tıklayınca tamamını görürsün, oklarla
  (ya da ← →) diğerlerine geçersin, Fotoğrafı kaydet ve Fotoğrafı kopyala da orada. Engellediğin kişiler onları görmez.
```
de:
```
- **Fotos in deinem Profil.** Füge in Einstellungen › Profil unter Über mich bis zu fünf Fotos hinzu und zieh sie in die
  richtige Reihenfolge. Sie erscheinen als Reihe in deiner Profilkarte, in jedem Space gleich; ein Klick zeigt ein Foto
  ganz, mit Pfeilen (oder ← →) zu den anderen, Foto speichern und Foto kopieren. Leute, die du blockiert hast, sehen sie
  nicht.
```

- [ ] **Step 9: Commit** (photos.rs, members.rs, store.rs, modals.rs, util.rs, ui/mod.rs, glue.js, icons.rs, style.css, locales, CHANGELOGs), message `Profile card photos row and photo viewer` + a body line naming glue.js, store.rs `Modal` and the locales as shared + Co-Authored-By line.

---

### Task 5: Report photo and the admin side (board FeatPhotos 2 menu, "Keeping it safe")

**Files:**
- Modify: `crates/app/src/store.rs` (`Modal`)
- Modify: `crates/app/src/ui/modals.rs:43` (dispatch), `:310-352` (`ReportDialog`)
- Modify: `crates/app/src/ui/photos.rs` (viewer menu item)
- Modify: `crates/app/src/ui/settings.rs:351-445` (`ReportsTab`)
- Modify: `crates/app/style.css`, `locales/*.json`, the three CHANGELOGs

**Interfaces:**
- Consumes: Task 2's route and `Report.photo` / `Report.photo_url`; Task 4's viewer menu.
- Produces: `Modal::ReportPhoto { user: Id, photo: Id }`. `ReportDialog` takes `path: String, title: &'static str, note: &'static str` (keys, shown with `text(key, &[])`); `Modal::Report { channel, message }` passes `/api/channels/{channel}/messages/{message}/report`, `"modals.report.title"`, `"modals.report.note"`; `Modal::ReportPhoto { user, photo }` passes `/api/users/{user}/photos/{photo}/report`, `"modals.report.photo_title"`, `"modals.report.photo_note"`. Reasons, textarea, button and thanks toast stay shared.

- [ ] **Step 1: Report photo…** — in the viewer's menu, when `user != s.me_id()` and `ServerInfo.moderation`: a separator, then `MenuItem::new(text("photos.report"), …).danger()` setting `Modal::ReportPhoto { user, photo: current.id }` (it replaces the viewer).

- [ ] **Step 2: `ReportDialog` generalised** as above; dispatch both variants.

- [ ] **Step 3: Reports tab.** For an open report with `r.photo`: above the reason, the label `settings.reports.photo` (muted small) and either `<img class="report-photo" src=api::url(url)>` (whole, `max-width: 240px; max-height: 240px; object-fit: contain; border-radius: 6px; display: block`, no click: a modal would close Settings) or, with `photo_url == None`, the muted line `settings.reports.photo_gone`; no blockquote. The delete button reads `settings.reports.remove_photo` instead of `delete_message` (still only when `message_exists`, same `delete` action). Resolved photo reports use `settings.reports.done_photo` instead of `done_line`. `resolution_label` already maps `photo_removed` through `settings.reports.res_photo_removed`.

- [ ] **Step 4: Locale keys** (new, and two changed values)

| key | en | tr | de |
|---|---|---|---|
| `photos.report` | Report photo… | Fotoğrafı bildir… | Foto melden… |
| `modals.report.photo_title` | Report photo | Fotoğrafı bildir | Foto melden |
| `modals.report.photo_note` | The server's admins see the photo and what you write here. Its owner isn't told who reported it. | Sunucunun yöneticileri fotoğrafı ve burada yazdıklarını görür. Fotoğrafın sahibine kimin bildirdiği söylenmez. | Die Admins des Servers sehen das Foto und deinen Text hier. Wem das Foto gehört, erfährt nicht, wer es gemeldet hat. |
| `settings.reports.photo` | Profile photo | Profil fotoğrafı | Profilfoto |
| `settings.reports.photo_gone` | The photo is no longer on their profile. | Fotoğraf artık profilinde değil. | Das Foto ist nicht mehr im Profil. |
| `settings.reports.remove_photo` | Remove photo | Fotoğrafı kaldır | Foto entfernen |
| `settings.reports.res_photo_removed` | Photo removed | Fotoğraf kaldırıldı | Foto entfernt |
| `settings.reports.done_photo` | {{ time }} · {{ resolution }}: a profile photo ({{ author }}) | {{ time }} · {{ resolution }}: bir profil fotoğrafı ({{ author }}) | {{ time }} · {{ resolution }}: ein Profilfoto ({{ author }}) |
| `settings.reports.hint` (changed) | Messages and profile photos people reported to this server's admins. Resolved reports go after 90 days. | İnsanların bu sunucunun yöneticilerine bildirdiği mesajlar ve profil fotoğrafları. Çözülen şikayetler 90 gün sonra silinir. | Nachrichten und Profilfotos, die Leute den Admins dieses Servers gemeldet haben. Erledigte Meldungen werden nach 90 Tagen entfernt. |
| `store.reported` (changed) | New report: Settings › Reports | Yeni şikayet: Ayarlar › Şikayetler | Neue Meldung: Einstellungen › Meldungen |

- [ ] **Step 5: Build checks** — `cargo test -p laklak-app`, wasm check, trunk build.

- [ ] **Step 6: Manual check (A = server admin, B and C share a space with A)** — C opens B's photo › ⋯ › Report photo…: the dialog says "Report photo" with the photo note; Report → thanks toast; A gets "New report: Settings › Reports". The Reports tab shows "Profile photo", the whole photo, the reason, Dismiss / Remove photo / Suspend author. Remove photo → B's card loses only that photo; the resolved line reads "… · Photo removed: a profile photo (B)". C reports another one, B removes it → the report says "The photo is no longer on their profile." with no Remove button. On your own photo there's no Report item. Türkçe and Deutsch.

- [ ] **Step 7: CHANGELOG** under `### New` / `### Yeni` / `### Neu`, after Task 4's entry:

en:
```
- **Report a profile photo.** In the photo viewer, ⋯ › Report photo… sends it to the server's admins. In Settings ›
  Reports they see the photo and can remove just that one, without touching the rest of the profile.
```
tr:
```
- **Profil fotoğrafını bildir.** Fotoğraf görüntüleyicide ⋯ › Fotoğrafı bildir… onu sunucunun yöneticilerine
  gönderir. Ayarlar › Şikayetler'de fotoğrafı görürler ve profilin geri kalanına dokunmadan yalnızca onu
  kaldırabilirler.
```
de:
```
- **Ein Profilfoto melden.** In der Fotoansicht schickt ⋯ › Foto melden… es an die Admins des Servers. In
  Einstellungen › Meldungen sehen sie das Foto und können genau dieses entfernen, ohne den Rest des Profils anzufassen.
```

- [ ] **Step 8: Commit** (store.rs, modals.rs, photos.rs, settings.rs, style.css, locales, CHANGELOGs), message `Report a profile photo; admins see it and remove just that one` + Co-Authored-By line.

---

## After the last task

Run the full green command and the web build once more, then use superpowers:finishing-a-development-branch. Merging into `main` and releasing 0.15.0 (all three tracks together) need the user's OK (spec, Constraints).

## For the user (not blocking the build)

- **Reordering on phones:** native drag and drop is mouse-first; Android's WebView may not drag the slots. If testers on phones need it, the cheap follow-up is a long-press menu "Move left / Move right" on a slot.
- **Evidence after removal:** per the spec, removing a photo deletes the file, so a reported photo the owner removes in time is gone for the admin too (the report says so). Keeping a copy for open reports would need the report to hold the upload; say if you want that.
- **Older admin apps** (Android until its update) show photo reports as empty message reports; their "Delete message" removes the photo.
