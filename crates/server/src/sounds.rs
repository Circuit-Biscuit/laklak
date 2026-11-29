//! A Space's soundboard: starter clips bundled in the server, uploaded sounds, Space settings › Sounds.
//! Playing a sound in a call is `voice::play_sound`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use laklak_proto::{
    CreateSound, Event, Id, MAX_SOUND_BYTES, MAX_SOUND_MS, MAX_SOUND_NAME, MAX_SOUNDS, SoundDef, UpdateSound, perm,
};
use sqlx::SqlitePool;

use crate::auth::{Auth, clean, release_upload};
use crate::spaces::require;
use crate::{R, St, bad, conflict, db, not_found, now_ms};

/// (key in `STARTER_SOUNDS` order, the clip, its length in ms).
/// PLACEHOLDERS until the real clips exist (content task): replace the file, keep the key, update the length.
pub const STARTERS: [(&str, &[u8], u32); 6] = [
    ("applause", include_bytes!("../sounds/placeholder-applause.wav"), 1200),
    ("crickets", include_bytes!("../sounds/placeholder-crickets.wav"), 1200),
    ("drumroll", include_bytes!("../sounds/placeholder-drumroll.wav"), 1600),
    ("sad_trombone", include_bytes!("../sounds/placeholder-sad_trombone.wav"), 2000),
    ("victory", include_bytes!("../sounds/placeholder-victory.wav"), 900),
    ("rimshot", include_bytes!("../sounds/placeholder-rimshot.wav"), 540),
];

/// The audio type the file's first bytes say it is (MP3, OGG or WAV), whatever its name claims.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"ID3") || (b.len() >= 2 && b[0] == 0xFF && b[1] & 0xE0 == 0xE0) {
        Some("audio/mpeg")
    } else if b.starts_with(b"OggS") {
        Some("audio/ogg")
    } else if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE" {
        Some("audio/wav")
    } else {
        None
    }
}

type Row = (Id, Option<String>, Option<String>, i64, i64, Option<Id>, Option<String>, Option<String>);

/// A Space's sounds in the order added.
pub async fn list(db: &SqlitePool, space: Id) -> R<Vec<SoundDef>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.id, s.name, s.starter, s.duration_ms, s.volume, s.added_by, u.token, u.filename
         FROM sounds s LEFT JOIN uploads u ON u.id = s.upload_id WHERE s.space_id = ? ORDER BY s.id",
    )
    .bind(space)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, name, starter, ms, volume, added_by, token, filename)| {
            let (url, ms) = match (&starter, token.zip(filename)) {
                (Some(key), _) => {
                    let (_, _, ms) = STARTERS.iter().find(|s| s.0 == key)?;
                    (format!("/api/sounds/starter/{key}?v={}", crate::VERSION), *ms)
                }
                (None, Some((t, f))) => (db::file_url(&t, &f), ms as u32),
                (None, None) => return None,
            };
            Some(SoundDef { id, name: name.unwrap_or_default(), starter, url, duration_ms: ms, volume: volume.clamp(0, 100) as u8, added_by })
        })
        .collect())
}

/// Every new Space's six starter sounds.
pub async fn add_starters(conn: &mut sqlx::SqliteConnection, space: Id, mut next_id: impl FnMut() -> Id) -> R<()> {
    let now = now_ms();
    for (key, ..) in STARTERS {
        sqlx::query("INSERT INTO sounds (id, space_id, starter, created_at) VALUES (?, ?, ?, ?)")
            .bind(next_id())
            .bind(space)
            .bind(key)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Tell the Space's members its sounds changed.
pub async fn changed(st: &St, space: Id) -> R<()> {
    let sounds = list(&st.db, space).await?;
    let members = db::space_members(&st.db, space).await?;
    st.hub.send(&members, &Event::SoundsUpdate { space_id: space, sounds });
    Ok(())
}

/// The sound's upload, or 404 when it isn't one of this Space's sounds.
async fn find(st: &St, space: Id, sound: Id) -> R<Option<Id>> {
    sqlx::query_scalar("SELECT upload_id FROM sounds WHERE id = ? AND space_id = ?")
        .bind(sound)
        .bind(space)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| not_found("sound_not_found", "sound"))
}

pub async fn create(
    State(st): State<St>,
    auth: Auth,
    Path(space): Path<Id>,
    Json(req): Json<CreateSound>,
) -> R<Json<SoundDef>> {
    let me = auth.user;
    require(&st, space, me, perm::MANAGE_SOUNDS).await?;
    let name = clean(&req.name, MAX_SOUND_NAME, "sound_name")?;
    if !(1..=MAX_SOUND_MS).contains(&req.duration_ms) {
        return Err(bad("sound_too_long", "sounds can be at most 5 seconds long"));
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sounds WHERE space_id = ?").bind(space).fetch_one(&st.db).await?;
    if count as usize >= MAX_SOUNDS {
        return Err(conflict("sounds_full", format!("a space can have at most {MAX_SOUNDS} sounds")).arg("max", MAX_SOUNDS));
    }
    let (token, size): (String, i64) = sqlx::query_as(
        "SELECT token, size FROM uploads WHERE id = ? AND owner_id = ? AND message_id IS NULL AND url IS NULL AND used = 0",
    )
    .bind(req.upload_id)
    .bind(me)
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(|| bad("upload_unknown", "unknown upload"))?;
    if size as u64 > MAX_SOUND_BYTES {
        return Err(bad("sound_too_big", "sounds can be at most 1 MB"));
    }
    let bytes = tokio::fs::read(st.cfg.data.join("files").join(&token)).await?;
    let ct = sniff(&bytes).ok_or_else(|| bad("sound_bad_type", "sounds must be MP3, OGG or WAV files"))?;
    let id = st.id();
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE uploads SET used = 1, content_type = ? WHERE id = ?").bind(ct).bind(req.upload_id).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO sounds (id, space_id, name, upload_id, duration_ms, volume, added_by, created_at) VALUES (?, ?, ?, ?, ?, 100, ?, ?)",
    )
    .bind(id)
    .bind(space)
    .bind(name)
    .bind(req.upload_id)
    .bind(req.duration_ms)
    .bind(me)
    .bind(now_ms())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    changed(&st, space).await?;
    let sound = list(&st.db, space).await?.into_iter().find(|s| s.id == id).ok_or_else(|| not_found("sound_not_found", "sound"))?;
    Ok(Json(sound))
}

pub async fn update(
    State(st): State<St>,
    auth: Auth,
    Path((space, sound)): Path<(Id, Id)>,
    Json(req): Json<UpdateSound>,
) -> R<StatusCode> {
    require(&st, space, auth.user, perm::MANAGE_SOUNDS).await?;
    find(&st, space, sound).await?;
    if let Some(name) = &req.name {
        let name = clean(name, MAX_SOUND_NAME, "sound_name")?;
        sqlx::query("UPDATE sounds SET name = ? WHERE id = ?").bind(name).bind(sound).execute(&st.db).await?;
    }
    if let Some(v) = req.volume {
        sqlx::query("UPDATE sounds SET volume = ? WHERE id = ?").bind(v.min(100)).bind(sound).execute(&st.db).await?;
    }
    changed(&st, space).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove(State(st): State<St>, auth: Auth, Path((space, sound)): Path<(Id, Id)>) -> R<StatusCode> {
    require(&st, space, auth.user, perm::MANAGE_SOUNDS).await?;
    let upload = find(&st, space, sound).await?;
    sqlx::query("DELETE FROM sounds WHERE id = ?").bind(sound).execute(&st.db).await?;
    release_upload(&st, upload).await?;
    changed(&st, space).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A starter clip (static content, so no sign-in, cached for good: its URL carries the server version).
pub async fn starter(Path(key): Path<String>) -> R<impl IntoResponse> {
    let (_, bytes, _) = STARTERS.iter().find(|s| s.0 == key).ok_or_else(|| not_found("sound_not_found", "sound"))?;
    Ok((
        [
            (header::CONTENT_TYPE, sniff(bytes).unwrap_or("application/octet-stream")),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        *bytes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_audio_only() {
        assert_eq!(sniff(b"ID3\x04\0\0\0\0\0\0"), Some("audio/mpeg"));
        assert_eq!(sniff(&[0xFF, 0xFB, 0x90, 0x00]), Some("audio/mpeg"));
        assert_eq!(sniff(b"OggS\0\x02\0\0"), Some("audio/ogg"));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), Some("audio/wav"));
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(sniff(b"RIFF\x24\0\0\0AVI "), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn starters_match_their_files() {
        assert_eq!(STARTERS.map(|s| s.0), laklak_proto::STARTER_SOUNDS);
        for (key, bytes, ms) in STARTERS {
            assert!(sniff(bytes).is_some() && ms <= laklak_proto::MAX_SOUND_MS, "{key}");
            if bytes.starts_with(b"RIFF") {
                let rate = u32::from_le_bytes(bytes[28..32].try_into().unwrap()) as usize; // bytes per second
                assert_eq!((bytes.len() - 44) * 1000 / rate, ms as usize, "{key}: length in STARTERS");
            }
        }
    }
}
