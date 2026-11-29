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

/// A clip's length in ms, measured from the file (the uploader's app could claim anything, and every listener's
/// browser decodes the whole file). None: not a WAV, MP3, Opus or Vorbis file we can read.
pub fn measure(b: &[u8]) -> Option<u64> {
    match sniff(b)? {
        "audio/wav" => wav_ms(b),
        "audio/ogg" => ogg_ms(b),
        _ => mp3_ms(b),
    }
}

/// The data chunk's size (as far as the file goes) ÷ the byte rate.
fn wav_ms(b: &[u8]) -> Option<u64> {
    let le32 = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let (mut i, mut rate) = (12, 0);
    while i + 8 <= b.len() {
        let (id, size, body) = (&b[i..i + 4], le32(i + 4)?, i + 8);
        if id == b"fmt " {
            rate = le32(body + 8)?;
        } else if id == b"data" {
            let data = size.min(b.len() - body) as u64;
            return (rate > 0).then(|| data * 1000 / rate as u64);
        }
        i = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

/// Opus: the sum of every packet's duration (from its TOC byte) minus the pre-skip, which granule positions can't
/// fake. Vorbis: the highest granule position ÷ the sample rate, refused (as too long) when that implies more than
/// `MAX_VORBIS_BPS`: real Vorbis stays well under it even at q10, a file whose granules understate it doesn't.
// ponytail: a very low-bitrate Vorbis stream that understates its length by less than that bound still passes;
// the real fix is counting samples per packet from the setup header's modes and block sizes.
fn ogg_ms(b: &[u8]) -> Option<u64> {
    let (mut i, mut packet, mut first) = (0, Vec::new(), true);
    let (mut opus, mut rate, mut pre_skip, mut samples, mut granule) = (false, 0u64, 0u64, 0u64, 0u64);
    while i + 27 <= b.len() {
        if &b[i..i + 4] != b"OggS" {
            i += 1; // decoders resync on the next page, so do we
            continue;
        }
        let n = b[i + 26] as usize;
        let Some(lacing) = b.get(i + 27..i + 27 + n) else { break };
        let g = u64::from_le_bytes(b[i + 6..i + 14].try_into().ok()?);
        if g != u64::MAX {
            granule = granule.max(g);
        }
        let mut p = i + 27 + n;
        for &l in lacing {
            let Some(seg) = b.get(p..p + l as usize) else { break };
            packet.extend_from_slice(seg);
            p += l as usize;
            if l == 255 {
                continue; // the packet goes on
            }
            if first {
                first = false;
                if packet.starts_with(b"OpusHead") && packet.len() >= 12 {
                    (opus, rate, pre_skip) = (true, 48000, u64::from(u16::from_le_bytes([packet[10], packet[11]])));
                } else if packet.starts_with(b"\x01vorbis") && packet.len() >= 16 {
                    rate = u64::from(u32::from_le_bytes(packet[12..16].try_into().ok()?));
                } else {
                    return None;
                }
            } else if opus && !packet.starts_with(b"OpusTags") {
                samples += opus_samples(&packet);
            }
            packet.clear();
        }
        i = p;
    }
    if rate == 0 {
        return None;
    }
    let ms = if opus { samples.saturating_sub(pre_skip) } else { granule } * 1000 / rate;
    if !opus && ms > 0 && b.len() as u64 * 8 * 1000 / ms > MAX_VORBIS_BPS {
        return Some(u64::MAX);
    }
    Some(ms)
}

/// Above this, a Vorbis file's granule positions understate its length (bits per second).
const MAX_VORBIS_BPS: u64 = 640_000;

/// Samples (at 48 kHz) in one Opus packet, from its TOC byte (RFC 6716 §3.1).
fn opus_samples(p: &[u8]) -> u64 {
    let Some(&toc) = p.first() else { return 0 };
    let config = usize::from(toc >> 3);
    let frame = match config {
        0..=11 => [480, 960, 1920, 2880][config % 4],
        12..=15 => [480, 960][config % 2],
        _ => [120, 240, 480, 960][config % 4],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => p.get(1).map_or(0, |c| u64::from(c & 0x3F)),
    };
    frame * frames
}

/// Every MPEG audio frame's samples, skipping an ID3v2 tag and resyncing past junk the way decoders do.
fn mp3_ms(b: &[u8]) -> Option<u64> {
    let mut i = 0;
    if b.len() >= 10 && b.starts_with(b"ID3") {
        let size = b[6..10].iter().fold(0usize, |a, &x| a << 7 | usize::from(x & 0x7F));
        i = 10 + size + if b[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let (mut ms, mut frames) = (0f64, 0);
    while i + 4 <= b.len() {
        match mp3_frame(&b[i..i + 4]) {
            Some((len, samples, rate)) => {
                ms += f64::from(samples) * 1000.0 / f64::from(rate);
                frames += 1;
                i += len;
            }
            None => i += 1,
        }
    }
    (frames > 0).then_some(ms as u64)
}

/// (frame length in bytes, samples, sample rate) of a valid MPEG audio frame header.
fn mp3_frame(h: &[u8]) -> Option<(usize, u32, u32)> {
    const KBPS: [[u32; 15]; 5] = [
        [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448], // MPEG-1 Layer I
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],    // MPEG-1 Layer II
        [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],     // MPEG-1 Layer III
        [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],    // MPEG-2/2.5 Layer I
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],         // MPEG-2/2.5 Layer II, III
    ];
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let (version, layer) = ((h[1] >> 3) & 3, (h[1] >> 1) & 3);
    let (bitrate, rate, pad) = (usize::from(h[2] >> 4), usize::from((h[2] >> 2) & 3), u32::from((h[2] >> 1) & 1));
    if version == 1 || layer == 0 || bitrate == 0 || bitrate == 15 || rate == 3 {
        return None;
    }
    let v1 = version == 3;
    let rate = [[11025, 12000, 8000], [0; 3], [22050, 24000, 16000], [44100, 48000, 32000]][usize::from(version)][rate];
    let table = match (v1, layer) {
        (true, 3) => 0,
        (true, 2) => 1,
        (true, _) => 2,
        (false, 3) => 3,
        (false, _) => 4,
    };
    let bps = KBPS[table][bitrate] * 1000;
    let samples = match layer {
        3 => 384,
        2 => 1152,
        _ if v1 => 1152,
        _ => 576,
    };
    let len = if layer == 3 { (12 * bps / rate + pad) * 4 } else { samples / 8 * bps / rate + pad };
    Some((len as usize, samples, rate))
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
    let bad_type = || bad("sound_bad_type", "sounds must be MP3, OGG or WAV files");
    let ct = sniff(&bytes).ok_or_else(bad_type)?;
    // Measured here: `req.duration_ms` is only what the uploader's app saw. 100 ms grace for codec padding.
    let ms = measure(&bytes).filter(|&ms| ms > 0).ok_or_else(bad_type)?;
    if ms > u64::from(MAX_SOUND_MS) + 100 {
        return Err(bad("sound_too_long", "sounds can be at most 5 seconds long"));
    }
    let id = st.id();
    let mut tx = st.db.begin().await?;
    // Claiming the upload first takes the write lock, so the count below can't race another add.
    let claimed = sqlx::query("UPDATE uploads SET used = 1, content_type = ? WHERE id = ? AND used = 0")
        .bind(ct)
        .bind(req.upload_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if claimed != 1 {
        return Err(bad("upload_unknown", "unknown upload"));
    }
    // Only sounds `list` shows count (a row whose file is gone doesn't).
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sounds s LEFT JOIN uploads u ON u.id = s.upload_id
         WHERE s.space_id = ? AND (s.starter IS NOT NULL OR u.id IS NOT NULL)",
    )
    .bind(space)
    .fetch_one(&mut *tx)
    .await?;
    if count as usize >= MAX_SOUNDS {
        return Err(conflict("sounds_full", format!("a space can have at most {MAX_SOUNDS} sounds")).arg("max", MAX_SOUNDS));
    }
    sqlx::query(
        "INSERT INTO sounds (id, space_id, name, upload_id, duration_ms, volume, added_by, created_at) VALUES (?, ?, ?, ?, ?, 100, ?, ?)",
    )
    .bind(id)
    .bind(space)
    .bind(name)
    .bind(req.upload_id)
    .bind(ms.min(u64::from(MAX_SOUND_MS)) as i64)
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

    /// A WAV header saying `rate` bytes per second, a data chunk claiming `claimed` bytes, then `len` bytes.
    pub(crate) fn wav(rate: u32, claimed: u32, len: usize) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        b.extend(rate.to_le_bytes()); // sample rate (8-bit mono: = byte rate)
        b.extend(rate.to_le_bytes()); // byte rate
        b.extend(b"\x01\0\x08\0data");
        b.extend(claimed.to_le_bytes());
        b.resize(b.len() + len, 128);
        b
    }

    /// One Ogg page holding whole `packets`.
    fn ogg_page(granule: u64, packets: &[Vec<u8>]) -> Vec<u8> {
        let mut lacing = vec![];
        for p in packets {
            lacing.extend(std::iter::repeat_n(255u8, p.len() / 255));
            lacing.push((p.len() % 255) as u8);
        }
        let mut b = b"OggS\0\0".to_vec();
        b.extend(granule.to_le_bytes());
        b.extend([0; 12]); // serial, sequence, CRC
        b.push(lacing.len() as u8);
        b.extend(lacing);
        packets.iter().for_each(|p| b.extend(p));
        b
    }

    /// Opus: `n` packets of 20 ms (CELT, one frame), 312 samples pre-skip, every page claiming `granule`.
    fn opus(n: usize, granule: u64) -> Vec<u8> {
        let mut head = b"OpusHead\x01\x01".to_vec();
        head.extend(312u16.to_le_bytes());
        head.extend(48000u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let mut b = ogg_page(0, &[head]);
        b.extend(ogg_page(0, &[b"OpusTags\0\0\0\0\0\0\0\0".to_vec()]));
        for chunk in vec![vec![0xF8u8, 0]; n].chunks(50) {
            b.extend(ogg_page(granule, chunk));
        }
        b
    }

    fn vorbis(rate: u32, granule: u64) -> Vec<u8> {
        let mut id = b"\x01vorbis\0\0\0\0\x01".to_vec();
        id.extend(rate.to_le_bytes());
        id.extend([0; 13]);
        let mut b = ogg_page(0, &[id]);
        b.extend(ogg_page(granule, &[vec![0; 40]]));
        b
    }

    /// MPEG-1 Layer III, 128 kbit/s, 44.1 kHz: 417-byte frames of 1152 samples (26.1 ms).
    fn mp3(frames: usize) -> Vec<u8> {
        let mut f = vec![0xFF, 0xFB, 0x90, 0x00];
        f.resize(417, 0);
        f.repeat(frames)
    }

    #[test]
    fn measures_clips_itself() {
        assert_eq!(measure(&wav(16000, 32000, 32000)), Some(2000));
        assert_eq!(measure(&wav(16000, u32::MAX, 32000)), Some(2000), "a data size past the end counts what is there");
        assert_eq!(measure(&opus(100, 960)), Some(1993), "100 × 20 ms minus the pre-skip");
        assert_eq!(measure(&opus(1000, 960)), Some(19993), "packets count, not the (lying) granule positions");
        assert_eq!(measure(&vorbis(44100, 88200)), Some(2000));
        let mut lying = vorbis(44100, 44100);
        for _ in 0..4 {
            lying.extend(ogg_page(44100, &[vec![0; 60_000]]));
        }
        assert!(measure(&lying) > Some(5100), "240 KB said to last 1 s: its granules understate it");
        assert_eq!(measure(&mp3(77)), Some(2011));
        let mut tagged = b"ID3\x04\0\0\0\0\0\x0a".to_vec();
        tagged.extend([0; 10]);
        tagged.extend(mp3(40));
        tagged.extend(b"junk that a decoder skips");
        tagged.extend(mp3(37));
        assert_eq!(measure(&tagged), Some(2011), "an ID3 tag and junk between frames");
        assert_eq!(measure(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(measure(&ogg_page(0, &[b"fLaC".to_vec()])), None, "Ogg we can't measure");
    }

    #[test]
    fn starters_match_their_files() {
        assert_eq!(STARTERS.map(|s| s.0), laklak_proto::STARTER_SOUNDS);
        for (key, bytes, ms) in STARTERS {
            assert!(sniff(bytes).is_some() && ms <= laklak_proto::MAX_SOUND_MS, "{key}");
            assert_eq!(measure(bytes), Some(u64::from(ms)), "{key}: length in STARTERS");
        }
    }
}
