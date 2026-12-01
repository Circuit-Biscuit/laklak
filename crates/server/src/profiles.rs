//! Profiles (design B): the profile page's data, badges (automatic ones from activity, space ones from admins),
//! "usually online" from presence, "Who plays…?" for a space's member list and the Steam store search proxy.
//!
//! Automatic badges are worked out from data on every request; rarity (the share of members with each badge) is
//! worked out for everyone at once and kept for a while. Covers of Steam games load in the app from Steam's CDN;
//! only the store search goes through here (Steam sends no CORS headers).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use laklak_proto::profile::*;
use laklak_proto::{Id, Millis, Photo, VoiceState, perm};
use serde::{Deserialize, Serialize};

use crate::auth::{Auth, clean};
use crate::spaces::require;
use crate::{ApiErr, R, St, bad, conflict, db, games, not_found, now_ms, photos};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;
/// How long the rarity table and a search result are kept.
const RARITY_TTL: Duration = Duration::from_secs(600);
const SEARCH_TTL: Duration = Duration::from_secs(600);
/// Store searches per person per minute, and calls to Steam per minute from the whole server.
const SEARCHES_PER_MIN: usize = 30;
const STEAM_CALLS_PER_MIN: usize = 60;
/// "Usually online" looks back this many days.
const ONLINE_DAYS: i64 = 28;

/// Automatic badges (`laklak_proto::profile::AUTO_BADGES`).
const RULES: [(&str, u32, Option<&str>); 10] = AUTO_BADGES;

type Calls = (Vec<Instant>, HashMap<Id, Vec<Instant>>);

/// Kept in memory: Steam search results and rate limits, the rarity table.
#[derive(Default)]
pub struct Cache {
    search: Mutex<HashMap<String, (Instant, Vec<StoreGame>)>>,
    /// Calls to Steam lately, and searches per person lately.
    calls: Mutex<Calls>,
    /// Held while it's worked out, so only one request does it at a time.
    rarity: tokio::sync::Mutex<Option<(Instant, HashMap<String, f32>)>>,
}

/// What `profiles.data` holds.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    look: Look,
    #[serde(default)]
    facts: Facts,
    #[serde(default)]
    interests: Vec<String>,
    #[serde(default)]
    text_title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    hidden_badges: Vec<String>,
}

// ---------------------------------------------------------------- activity and badges

/// What badges are worked out from, for one person.
#[derive(Default)]
struct Activity {
    joined_year: u32,
    joined_at: Millis,
    best_streak: u32,
    streak: u32,
    wins: u32,
    points: i64,
    week: Vec<bool>,
    voice_hours: u32,
    streams: u32,
    best_audience: u32,
    /// When a word goal was reached ("word_streak_7" → that day).
    reached: HashMap<String, Millis>,
}

impl Activity {
    fn value(&self, kind: &str) -> u32 {
        match kind {
            "word_streak" => self.best_streak,
            "word_wins" => self.wins,
            "voice" => self.voice_hours,
            "stream" => self.streams,
            "stream_audience" => self.best_audience,
            _ => 0,
        }
    }

    /// Keys of the automatic badges earned.
    fn earned(&self) -> Vec<String> {
        let mut v: Vec<String> = RULES
            .iter()
            .filter(|(k, goal, _)| self.value(k) >= *goal)
            .map(|(k, goal, _)| format!("{k}_{goal}"))
            .collect();
        v.push(format!("since_{}", self.joined_year));
        v
    }
}

/// The year of a time (UTC).
fn year_of(ms: Millis) -> u32 {
    // Howard Hinnant's civil_from_days, year only.
    let z = ms.div_euclid(DAY_MS) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    (yoe + era * 400 + i64::from(mp >= 10)) as u32
}

/// Everyone's activity (`user` = None) or one person's. Bots and deleted accounts don't count.
async fn activities(st: &St, user: Option<Id>) -> R<HashMap<Id, Activity>> {
    let people: Vec<(Id, Millis)> = sqlx::query_as(
        "SELECT id, created_at FROM users WHERE bot = 0 AND password_hash != '!deleted' AND (?1 IS NULL OR id = ?1)",
    )
    .bind(user)
    .fetch_all(&st.db)
    .await?;
    let mut out: HashMap<Id, Activity> = people
        .into_iter()
        .map(|(id, at)| (id, Activity { joined_year: year_of(at), joined_at: at, ..Default::default() }))
        .collect();
    let stats: Vec<(Id, i64, i64, i64)> = sqlx::query_as(
        "SELECT user_id, voice_ms, streams, best_audience FROM user_stats WHERE ?1 IS NULL OR user_id = ?1",
    )
    .bind(user)
    .fetch_all(&st.db)
    .await?;
    for (id, voice_ms, streams, audience) in stats {
        if let Some(a) = out.get_mut(&id) {
            a.voice_hours = (voice_ms / HOUR_MS) as u32;
            a.streams = streams as u32;
            a.best_audience = audience as u32;
        }
    }
    let (today, _) = games::today(st);
    match user {
        // One person: everything the profile shows.
        Some(_) => {
            for (id, w) in games::word_days(st, user).await? {
                let Some(a) = out.get_mut(&id) else { continue };
                a.points = w.points;
                a.week = (today - 6..=today).map(|d| w.days.contains_key(&d)).collect();
                tally(a, w.days.iter().filter(|d| *d.1).map(|d| *d.0), today);
            }
        }
        // Everyone (rarity): only the days won, from one aggregate query.
        None => {
            let won = games::won_days(st).await?;
            for chunk in won.chunk_by(|x, y| x.0 == y.0) {
                if let Some(a) = out.get_mut(&chunk[0].0) {
                    tally(a, chunk.iter().map(|d| d.1), today);
                }
            }
        }
    }
    Ok(out)
}

/// Wins and streaks from the days (in order) with every word found.
fn tally(a: &mut Activity, won_days: impl Iterator<Item = i64>, today: i64) {
    let (mut run, mut last) = (0u32, None::<i64>);
    for d in won_days {
        run = if last == Some(d - 1) { run + 1 } else { 1 };
        last = Some(d);
        a.wins += 1;
        a.best_streak = a.best_streak.max(run);
        for (kind, n) in [("word_streak", run), ("word_wins", a.wins)] {
            a.reached.entry(format!("{kind}_{n}")).or_insert(d * DAY_MS);
        }
    }
    a.streak = if last.is_some_and(|d| d >= today - 1) { run } else { 0 };
}

/// The share of members (percent) who have each automatic badge, kept `RARITY_TTL`; one request works it out while
/// the others wait for it.
// ponytail: one aggregate query over all Daily Word plays per TTL; a running tally if servers get big.
async fn rarity(st: &St) -> R<HashMap<String, f32>> {
    let mut cache = st.profiles.rarity.lock().await;
    if let Some((at, map)) = &*cache
        && at.elapsed() < RARITY_TTL
    {
        return Ok(map.clone());
    }
    let all = activities(st, None).await?;
    let mut counts: HashMap<String, u32> = HashMap::new();
    for a in all.values() {
        for k in a.earned() {
            *counts.entry(k).or_default() += 1;
        }
    }
    let total = all.len().max(1) as f32;
    let map: HashMap<String, f32> = counts.into_iter().map(|(k, n)| (k, n as f32 * 100.0 / total)).collect();
    *cache = Some((Instant::now(), map.clone()));
    Ok(map)
}

/// Someone's space badges as `viewer` sees them (only from spaces the viewer is in, unless they're their own):
/// (badge, given at).
async fn space_badges_of(st: &St, user: Id, viewer: Id) -> R<Vec<(SpaceBadgeInfo, Millis)>> {
    type Row = (Id, Id, String, String, String, String, String, Option<String>, Option<String>, Option<String>, Millis);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT b.id, b.space_id, s.name, b.name, b.description, b.color, b.icon, up.token, up.filename, up.url, g.given_at
         FROM space_badge_grants g JOIN space_badges b ON b.id = g.badge_id JOIN spaces s ON s.id = b.space_id
         LEFT JOIN uploads up ON up.id = b.image_id
         WHERE g.user_id = ?1 AND (?1 = ?2 OR b.space_id IN (SELECT space_id FROM members WHERE user_id = ?2))
         ORDER BY g.given_at",
    )
    .bind(user)
    .bind(viewer)
    .fetch_all(&st.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, space_id, space_name, name, description, color, icon, token, filename, url, at)| {
            let image = url.or_else(|| token.zip(filename).map(|(t, f)| db::file_url(&t, &f)));
            (SpaceBadgeInfo { id, space_id, space_name, name, description, color, icon, image }, at)
        })
        .collect())
}

/// Someone's badges as `viewer` sees them, and the frames they unlocked.
async fn badges(st: &St, user: Id, viewer: Id, a: &Activity, hidden: &[String]) -> R<(Vec<Badge>, Vec<String>)> {
    let own = user == viewer;
    // Remember when each badge was first seen earned.
    let earned = a.earned();
    for k in &earned {
        let at = if k.starts_with("since_") { a.joined_at } else { a.reached.get(k).copied().unwrap_or_else(now_ms) };
        sqlx::query("INSERT OR IGNORE INTO badges_earned (user_id, badge, earned_at) VALUES (?, ?, ?)")
            .bind(user)
            .bind(k)
            .bind(at)
            .execute(&st.db)
            .await?;
    }
    let dates: HashMap<String, Millis> =
        sqlx::query_as::<_, (String, Millis)>("SELECT badge, earned_at FROM badges_earned WHERE user_id = ?")
            .bind(user)
            .fetch_all(&st.db)
            .await?
            .into_iter()
            .collect();
    let shares = rarity(st).await?;
    let mut out = vec![];
    let mut frames: Vec<String> = FRAMES[..FREE_FRAMES].iter().map(|f| f.to_string()).collect();
    let since = ("since", a.joined_year, None);
    for (kind, goal, frame) in RULES.iter().copied().chain([since]) {
        let key = format!("{kind}_{goal}");
        let got = earned.contains(&key);
        // A hidden badge's frame isn't unlocked as far as others know (it would give the badge away).
        if got && (own || !hidden.contains(&key)) && let Some(f) = frame {
            frames.push(f.into());
        }
        out.push(Badge {
            earned_at: got.then(|| dates.get(&key).copied().unwrap_or(a.joined_at)),
            progress: (own && !got).then(|| (a.value(kind).min(goal), goal)),
            share: Some(shares.get(&key).copied().unwrap_or(0.0)),
            hidden: hidden.contains(&key),
            frame: frame.map(str::to_string),
            space: None,
            kind: kind.into(),
            goal,
            key,
        });
    }
    for (b, at) in space_badges_of(st, user, viewer).await? {
        let key = format!("space_{}", b.id);
        out.push(Badge {
            hidden: hidden.contains(&key),
            key,
            kind: "space".into(),
            goal: 0,
            earned_at: Some(at),
            progress: None,
            share: None,
            frame: None,
            space: Some(b),
        });
    }
    if !own {
        out.retain(|b| !b.hidden);
    }
    // Earned first (rarest first), then the ones on the way; space badges last.
    out.sort_by(|x, y| {
        let rank = |b: &Badge| (b.space.is_some(), b.earned_at.is_none());
        rank(x).cmp(&rank(y)).then(x.share.unwrap_or(100.0).total_cmp(&y.share.unwrap_or(100.0)))
    });
    Ok((out, frames))
}

// ---------------------------------------------------------------- reading a profile

async fn stored(st: &St, user: Id) -> R<(Stored, Option<Id>, Option<String>)> {
    type Row = (String, Option<Id>, Option<String>, Option<String>, Option<String>);
    let row: Option<Row> = sqlx::query_as(
        "SELECT p.data, p.bg_upload, up.token, up.filename, up.url FROM profiles p LEFT JOIN uploads up ON up.id = p.bg_upload
         WHERE p.user_id = ?",
    )
    .bind(user)
    .fetch_optional(&st.db)
    .await?;
    let Some((data, bg, token, filename, url)) = row else { return Ok((Stored::default(), None, None)) };
    let mut s: Stored = serde_json::from_str(&data).unwrap_or_default();
    // The upload may be gone (an admin removed it, the GC took it).
    if matches!(s.look.background, Background::Upload(_)) && bg.is_none() {
        s.look.background = Background::default();
    }
    Ok((s, bg, url.or_else(|| token.zip(filename).map(|(t, f)| db::file_url(&t, &f)))))
}

/// Someone's games, in order, with each cover upload's id.
async fn games_of(st: &St, user: Id) -> R<Vec<Game>> {
    type Row = (
        Option<i64>,
        String,
        String,
        Option<Id>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
        i64,
        Option<Millis>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT g.appid, g.name, g.color, g.cover_upload, up.token, up.filename, up.url, g.rank, g.role, g.hours, g.lfg_until
         FROM profile_games g LEFT JOIN uploads up ON up.id = g.cover_upload WHERE g.user_id = ? ORDER BY g.position",
    )
    .bind(user)
    .fetch_all(&st.db)
    .await?;
    let now = now_ms();
    Ok(rows
        .into_iter()
        .map(|(appid, name, color, cover, token, filename, url, rank, role, hours, until)| {
            let until = until.filter(|&u| u > now);
            Game {
                appid: appid.map(|a| a as u32),
                name,
                color,
                cover,
                cover_url: url.or_else(|| token.zip(filename).map(|(t, f)| db::file_url(&t, &f))),
                rank,
                role,
                hours: hours as u32,
                lfg: until.is_some(),
                lfg_until: until,
            }
        })
        .collect())
}

async fn profile(st: &St, user: Id, viewer: Id) -> R<Profile> {
    if !photos::can_see(st, viewer, user).await? {
        return Err(not_found("user_not_found", "user"));
    }
    let (data, _, background_url) = stored(st, user).await?;
    let activity = activities(st, Some(user)).await?.remove(&user).unwrap_or_default();
    let own = user == viewer;
    let (mut badges, mut frames) = badges(st, user, viewer, &activity, &data.hidden_badges).await?;
    let mut look = data.look;
    look.blocks = normalize_blocks(&look.blocks);
    if !frames.contains(&look.frame) {
        look.frame = "none".into();
    }
    if !own {
        frames.clear();
    }
    if look.featured.as_ref().is_some_and(|k| !badges.iter().any(|b| &b.key == k && b.earned_at.is_some() && !b.hidden))
    {
        look.featured = None;
    }
    // Others don't get what's behind a block the owner switched off.
    let on: Vec<String> = look.blocks.iter().filter(|b| b.on).map(|b| b.id.clone()).collect();
    let shown = |id: &str| own || on.iter().any(|b| b == id);
    let games = if shown("games") { games_of(st, user).await? } else { vec![] };
    if !shown("badges") {
        badges.retain(|b| look.featured.as_ref() == Some(&b.key));
    }
    let cutoff = now_ms() / HOUR_MS - ONLINE_DAYS * 24;
    let hours: Vec<i64> = sqlx::query_scalar("SELECT hour FROM online_hours WHERE user_id = ? AND hour >= ?")
        .bind(user)
        .bind(cutoff)
        .fetch_all(&st.db)
        .await?;
    let mut online_hours = vec![0u16; 24];
    for h in hours {
        online_hours[h.rem_euclid(24) as usize] += 1;
    }
    let in_common = if own || !shown("common") {
        None
    } else {
        let spaces: Vec<Id> = sqlx::query_scalar(
            "SELECT m1.space_id FROM members m1 JOIN members m2 ON m2.space_id = m1.space_id
             WHERE m1.user_id = ? AND m2.user_id = ? ORDER BY m1.space_id",
        )
        .bind(user)
        .bind(viewer)
        .fetch_all(&st.db)
        .await?;
        let mine = games_of(st, viewer).await?;
        let shared = games
            .iter()
            .filter(|g| mine.iter().any(|m| same_game(g.appid, &g.name, m.appid, &m.name)))
            .map(|g| g.name.clone())
            .collect();
        Some(InCommon { spaces, games: shared })
    };
    // Like `photos::list`: none for people they blocked.
    let blocked: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM blocks WHERE user_id = ? AND blocked_id = ?)")
        .bind(user)
        .bind(viewer)
        .fetch_one(&st.db)
        .await?;
    let photos = if blocked || !shown("photos") {
        vec![]
    } else {
        let rows: Vec<(Id, String, String, Option<String>)> = sqlx::query_as(
            "SELECT u.id, u.token, u.filename, u.url FROM profile_photos p JOIN uploads u ON u.id = p.upload_id
             WHERE p.user_id = ? ORDER BY p.position",
        )
        .bind(user)
        .fetch_all(&st.db)
        .await?;
        rows.into_iter().map(|(id, t, f, url)| Photo { id, url: url.unwrap_or_else(|| db::file_url(&t, &f)) }).collect()
    };
    Ok(Profile {
        user_id: user,
        look,
        background_url,
        facts: data.facts,
        interests: if shown("about") { data.interests } else { vec![] },
        text_title: if shown("text") { data.text_title } else { String::new() },
        text: if shown("text") { data.text } else { String::new() },
        games,
        badges,
        frames,
        word: if shown("word") {
            WordSummary {
                streak: activity.streak,
                best: activity.best_streak,
                wins: activity.wins,
                points: activity.points,
                week: if activity.week.is_empty() { vec![false; 7] } else { activity.week },
            }
        } else {
            WordSummary { week: vec![false; 7], ..Default::default() }
        },
        voice_hours: if shown("badges") { activity.voice_hours } else { 0 },
        online_hours,
        in_common,
        photos,
    })
}

/// `GET /api/users/{id}/profile`: someone's profile as you see it (404 unless you share a space or a DM).
pub async fn get(State(st): State<St>, auth: Auth, Path(user): Path<Id>) -> R<Json<Profile>> {
    Ok(Json(profile(&st, user, auth.user).await?))
}

// ---------------------------------------------------------------- saving your profile

/// Empty, or `clean`.
fn optional(s: &str, max: usize, what: &'static str) -> R<String> {
    if s.trim().is_empty() { Ok(String::new()) } else { clean(s, max, what) }
}

/// A list of short texts: at most `max_items` (counted before anything else), each `clean`, repeats (ignoring case)
/// dropped.
fn tags(list: &[String], max_items: usize, max_len: usize, what: &'static str, code: &'static str) -> R<Vec<String>> {
    if list.len() > max_items {
        return Err(bad(code, format!("at most {max_items}")).arg("max", max_items));
    }
    let mut seen = HashSet::new();
    let mut out: Vec<String> = vec![];
    for t in list {
        let t = clean(t, max_len, what)?;
        if seen.insert(t.to_lowercase()) {
            out.push(t);
        }
    }
    Ok(out)
}

fn color(s: &str) -> R<String> {
    if s.is_empty() || is_color(s) { Ok(s.to_lowercase()) } else { Err(bad("color_invalid", "colours are #rrggbb")) }
}

/// An image upload of `user`'s that's free to use, or one of `current` (already theirs here).
async fn image_upload(st: &St, user: Id, upload: Id, current: &[Id]) -> R<()> {
    let width: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT width FROM uploads WHERE id = ? AND owner_id = ? AND message_id IS NULL
         AND ((used = 0 AND created_at > 0) OR id IN (SELECT value FROM json_each(?)))",
    )
    .bind(upload)
    .bind(user)
    .bind(db::json_ids(current))
    .fetch_optional(&st.db)
    .await?;
    match width {
        None => Err(bad("upload_unknown", "unknown upload")),
        Some(None) => Err(bad("upload_not_image", "that upload is not an image")),
        Some(Some(_)) => Ok(()),
    }
}

/// `PUT /api/me/profile`: save everything from Edit profile at once; replies with your profile.
pub async fn put(State(st): State<St>, auth: Auth, Json(req): Json<ProfileEdit>) -> R<Json<Profile>> {
    let me = auth.user;
    let (_, old_bg, _) = stored(&st, me).await?;
    let old_games = games_of(&st, me).await?;
    let old_covers: Vec<Id> = old_games.iter().filter_map(|g| g.cover).collect();
    let held: Vec<Id> = old_covers.iter().copied().chain(old_bg).collect();

    // Look.
    let mut look = req.look;
    let bg = match &look.background {
        Background::Gradient(id) if GRADIENTS.contains(&id.as_str()) => None,
        Background::Image(id) if IMAGES.contains(&id.as_str()) => None,
        Background::Upload(id) => {
            image_upload(&st, me, *id, &held).await?;
            Some(*id)
        }
        _ => return Err(bad("profile_background_invalid", "unknown background")),
    };
    look.accent = color(&look.accent)?;
    let activity = activities(&st, Some(me)).await?.remove(&me).unwrap_or_default();
    let (badges, frames) = badges(&st, me, me, &activity, &req.hidden_badges).await?;
    if look.frame.is_empty() {
        look.frame = "none".into();
    }
    if !frames.contains(&look.frame) {
        return Err(bad("frame_locked", "that frame isn't unlocked"));
    }
    if let Some(k) = &look.featured
        && !badges.iter().any(|b| &b.key == k && b.earned_at.is_some())
    {
        return Err(bad("badge_not_earned", "you don't have that badge"));
    }
    look.blocks = normalize_blocks(&look.blocks);

    // Facts and text.
    let f = req.facts;
    let tz = f.time_zone.trim();
    if tz.chars().count() > MAX_TIME_ZONE_LEN || !tz.chars().all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c)) {
        return Err(bad("time_zone_invalid", "unknown time zone"));
    }
    let facts = Facts {
        languages: tags(&f.languages, MAX_LANGUAGES, MAX_TAG_LEN, "language", "languages_too_many")?,
        time_zone: tz.into(),
        country: optional(&f.country, MAX_COUNTRY_LEN, "country")?,
        pronouns: optional(&f.pronouns, MAX_PRONOUNS_LEN, "pronouns")?,
    };
    let interests = tags(&req.interests, MAX_INTERESTS, MAX_TAG_LEN, "interest", "interests_too_many")?;
    let text_title = optional(&req.text_title, MAX_TEXT_TITLE_LEN, "text_title")?;
    let text = req.text.trim().to_string();
    if text.chars().count() > MAX_TEXT_LEN {
        return Err(bad("field_too_long", "text is too long").arg("what_key", "field.text").arg("max", MAX_TEXT_LEN));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad("field_control_chars", "text contains control characters").arg("what_key", "field.text"));
    }
    if req.hidden_badges.len() > MAX_HIDDEN || req.hidden_badges.iter().any(|k| k.len() > 40) {
        return Err(bad("hidden_badges_invalid", "bad list of hidden badges"));
    }

    // Games.
    if req.games.len() > MAX_GAMES {
        return Err(bad("games_too_many", format!("at most {MAX_GAMES} games")).arg("max", MAX_GAMES));
    }
    let now = now_ms();
    let mut games: Vec<Game> = vec![];
    for g in req.games {
        if g.appid == Some(0) || (g.appid.is_some() && g.cover.is_some()) {
            return Err(bad("game_invalid", "a Steam game has Steam's cover"));
        }
        if g.hours > MAX_HOURS {
            return Err(bad("hours_too_many", "too many hours").arg("max", MAX_HOURS));
        }
        let name = clean(&g.name, MAX_GAME_NAME_LEN, "game_name")?;
        if games.iter().any(|o| same_game(o.appid, &o.name, g.appid, &name)) {
            return Err(bad("game_twice", "that game is on your list twice"));
        }
        if let Some(c) = g.cover {
            image_upload(&st, me, c, &held).await?;
        }
        let running = old_games.iter().find(|o| same_game(o.appid, &o.name, g.appid, &name)).and_then(|o| o.lfg_until);
        games.push(Game {
            appid: g.appid,
            name,
            color: color(&g.color)?,
            cover: g.cover,
            cover_url: None,
            rank: optional(&g.rank, MAX_RANK_LEN, "rank")?,
            role: optional(&g.role, MAX_RANK_LEN, "role")?,
            hours: g.hours,
            lfg: g.lfg,
            lfg_until: g.lfg.then(|| running.unwrap_or(now + LFG_MS)),
        });
    }
    let new_uploads: Vec<Id> = games.iter().filter_map(|g| g.cover).chain(bg).collect();
    if new_uploads.iter().collect::<HashSet<_>>().len() != new_uploads.len() {
        return Err(bad("upload_unknown", "one picture can't be used twice"));
    }

    let data = Stored { look, facts, interests, text_title, text, hidden_badges: req.hidden_badges };
    let mut tx = st.db.begin().await?;
    for &id in &new_uploads {
        sqlx::query("UPDATE uploads SET used = 1 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    }
    sqlx::query(
        "INSERT INTO profiles (user_id, data, bg_upload) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET data = excluded.data, bg_upload = excluded.bg_upload",
    )
    .bind(me)
    .bind(serde_json::to_string(&data).map_err(crate::internal)?)
    .bind(bg)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM profile_games WHERE user_id = ?").bind(me).execute(&mut *tx).await?;
    for (i, g) in games.iter().enumerate() {
        sqlx::query(
            "INSERT INTO profile_games (user_id, position, appid, name, color, cover_upload, rank, role, hours, lfg_until)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(me)
        .bind(i as i64)
        .bind(g.appid.map(i64::from))
        .bind(&g.name)
        .bind(&g.color)
        .bind(g.cover)
        .bind(&g.rank)
        .bind(&g.role)
        .bind(i64::from(g.hours))
        .bind(g.lfg_until)
        .execute(&mut *tx)
        .await?;
    }
    for id in held.into_iter().filter(|id| !new_uploads.contains(id)) {
        // As `auth::release_upload`, inside the transaction.
        sqlx::query("UPDATE uploads SET used = 0, created_at = 0 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(profile(&st, me, me).await?))
}

// ---------------------------------------------------------------- calls and presence

async fn log_err(what: &str, r: R<()>) {
    if let Err(e) = r {
        tracing::warn!("{what}: {}", e.msg);
    }
}

/// The most people watching each stream in `ch` now, kept as each streamer's best.
async fn note_audience(st: &St, ch: Id) -> R<()> {
    let states = st.voice.states_in(&HashSet::from([ch]));
    for s in states.iter().filter(|s| s.screen) {
        let n = states.iter().filter(|w| w.user_id != s.user_id && w.watching.contains(&s.user_id)).count();
        if n > 0 {
            sqlx::query(
                "INSERT INTO user_stats (user_id, best_audience) VALUES (?, ?)
                 ON CONFLICT (user_id) DO UPDATE SET best_audience = MAX(best_audience, excluded.best_audience)",
            )
            .bind(s.user_id)
            .bind(n as i64)
            .execute(&st.db)
            .await?;
        }
    }
    Ok(())
}

/// Someone joined a call: looking for group ends.
pub async fn joined_call(st: &St, user: Id, ch: Id) {
    let r = sqlx::query("UPDATE profile_games SET lfg_until = NULL WHERE user_id = ? AND lfg_until IS NOT NULL")
        .bind(user)
        .execute(&st.db)
        .await
        .map(|_| ())
        .map_err(ApiErr::from);
    log_err("ending LFG", r).await;
    log_err("stream audience", note_audience(st, ch).await).await;
}

/// Someone's call state changed (`started` = they just went live).
pub async fn call_changed(st: &St, user: Id, ch: Id, started: bool) {
    if started {
        let r = sqlx::query(
            "INSERT INTO user_stats (user_id, streams) VALUES (?, 1) ON CONFLICT (user_id) DO UPDATE SET streams = streams + 1",
        )
        .bind(user)
        .execute(&st.db)
        .await
        .map(|_| ())
        .map_err(ApiErr::from);
        log_err("counting a stream", r).await;
    }
    log_err("stream audience", note_audience(st, ch).await).await;
}

/// Someone left a call: count the time.
pub async fn left_call(st: &St, state: &VoiceState) {
    let ms = (now_ms() - state.joined_at).max(0);
    let r = sqlx::query(
        "INSERT INTO user_stats (user_id, voice_ms) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET voice_ms = voice_ms + excluded.voice_ms",
    )
    .bind(state.user_id)
    .bind(ms)
    .execute(&st.db)
    .await
    .map(|_| ())
    .map_err(ApiErr::from);
    log_err("counting call time", r).await;
}

/// Note this hour for everyone online now, and forget hours older than `ONLINE_DAYS`.
pub async fn note_online(st: &St) -> R<()> {
    let hour = now_ms() / HOUR_MS;
    sqlx::query("INSERT OR IGNORE INTO online_hours (user_id, hour) SELECT value, ? FROM json_each(?)")
        .bind(hour)
        .bind(db::json_ids(&st.hub.online()))
        .execute(&st.db)
        .await?;
    sqlx::query("DELETE FROM online_hours WHERE hour < ?").bind(hour - ONLINE_DAYS * 24).execute(&st.db).await?;
    Ok(())
}

/// Every ten minutes: who's online, for "usually online".
pub async fn sample_presence(st: St) {
    loop {
        tokio::time::sleep(Duration::from_secs(600)).await;
        log_err("noting who's online", note_online(&st).await).await;
    }
}

// ---------------------------------------------------------------- space badges

type BadgeRow = (Id, Id, String, String, String, String, Option<String>, Option<String>, Option<String>, Option<Id>);

async fn space_badge_list(st: &St, space: Id, only: Option<Id>) -> R<Vec<(SpaceBadge, Option<Id>)>> {
    let rows: Vec<BadgeRow> = sqlx::query_as(
        "SELECT b.id, b.space_id, b.name, b.description, b.color, b.icon, up.token, up.filename, up.url, b.image_id
         FROM space_badges b LEFT JOIN uploads up ON up.id = b.image_id
         WHERE b.space_id = ?1 AND (?2 IS NULL OR b.id = ?2) ORDER BY b.id",
    )
    .bind(space)
    .bind(only)
    .fetch_all(&st.db)
    .await?;
    let mut out = vec![];
    for (id, space_id, name, description, color, icon, token, filename, url, image_id) in rows {
        let recipients: Vec<(Id, Millis)> = sqlx::query_as(
            "SELECT user_id, given_at FROM space_badge_grants WHERE badge_id = ? ORDER BY given_at, user_id",
        )
        .bind(id)
        .fetch_all(&st.db)
        .await?;
        let image = url.or_else(|| token.zip(filename).map(|(t, f)| db::file_url(&t, &f)));
        out.push((SpaceBadge { id, space_id, name, description, color, icon, image, image_id, recipients }, image_id));
    }
    Ok(out)
}

/// `GET /api/spaces/{id}/badges`: the space's badges and who has them (members).
pub async fn list_badges(State(st): State<St>, auth: Auth, Path(space): Path<Id>) -> R<Json<Vec<SpaceBadge>>> {
    db::my_perms(&st.db, space, auth.user).await?;
    Ok(Json(space_badge_list(&st, space, None).await?.into_iter().map(|(b, _)| b).collect()))
}

/// A checked badge edit: (name, description, colour, icon, recipients).
async fn check_badge(st: &St, space: Id, me: Id, req: &SpaceBadgeEdit, current_image: Option<Id>) -> R<SpaceBadgeEdit> {
    let icon = if req.icon.is_empty() { "star".to_string() } else { req.icon.clone() };
    if !BADGE_ICONS.contains(&icon.as_str()) {
        return Err(bad("badge_icon_invalid", "unknown badge picture"));
    }
    if !is_color(&req.color) {
        return Err(bad("color_invalid", "colours are #rrggbb"));
    }
    // Keeping the picture is fine whoever uploaded it; a new one must be yours.
    if let Some(img) = req.image.filter(|&i| Some(i) != current_image) {
        image_upload(st, me, img, &[]).await?;
    }
    if req.recipients.len() > MAX_BADGE_RECIPIENTS {
        return Err(bad("badge_recipients_too_many", "too many people").arg("max", MAX_BADGE_RECIPIENTS));
    }
    let mut seen = HashSet::new();
    let recipients: Vec<Id> = req.recipients.iter().copied().filter(|r| seen.insert(*r)).collect();
    let members: HashSet<Id> = db::space_members(&st.db, space).await?.into_iter().collect();
    if recipients.iter().any(|r| !members.contains(r)) {
        return Err(bad("badge_recipient_not_member", "badges go to members of the space"));
    }
    Ok(SpaceBadgeEdit {
        name: clean(&req.name, MAX_BADGE_NAME_LEN, "badge_name")?,
        description: optional(&req.description, MAX_BADGE_WHAT_LEN, "badge_what")?,
        color: req.color.to_lowercase(),
        icon,
        image: req.image,
        recipients,
    })
}

/// Give the badge to `recipients` and take it from everyone else (keeping when the others got it).
async fn set_recipients(st: &St, badge: Id, me: Id, recipients: &[Id]) -> R<()> {
    let mut tx = st.db.begin().await?;
    sqlx::query(
        "DELETE FROM space_badge_grants WHERE badge_id = ? AND user_id NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(badge)
    .bind(db::json_ids(recipients))
    .execute(&mut *tx)
    .await?;
    for &r in recipients {
        sqlx::query(
            "INSERT OR IGNORE INTO space_badge_grants (badge_id, user_id, given_at, given_by) VALUES (?, ?, ?, ?)",
        )
        .bind(badge)
        .bind(r)
        .bind(now_ms())
        .bind(me)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// `POST /api/spaces/{id}/badges` (Manage space): make a badge and give it.
pub async fn create_badge(
    State(st): State<St>,
    auth: Auth,
    Path(space): Path<Id>,
    Json(req): Json<SpaceBadgeEdit>,
) -> R<Json<SpaceBadge>> {
    require(&st, space, auth.user, perm::MANAGE_SPACE).await?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM space_badges WHERE space_id = ?")
        .bind(space)
        .fetch_one(&st.db)
        .await?;
    if n as usize >= MAX_SPACE_BADGES {
        return Err(conflict("space_badges_limit", "this space has all the badges it can").arg("max", MAX_SPACE_BADGES));
    }
    let b = check_badge(&st, space, auth.user, &req, None).await?;
    let id = st.id();
    sqlx::query(
        "INSERT INTO space_badges (id, space_id, name, description, color, icon, image_id, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(space)
    .bind(&b.name)
    .bind(&b.description)
    .bind(&b.color)
    .bind(&b.icon)
    .bind(b.image)
    .bind(auth.user)
    .bind(now_ms())
    .execute(&st.db)
    .await?;
    if let Some(img) = b.image {
        sqlx::query("UPDATE uploads SET used = 1 WHERE id = ?").bind(img).execute(&st.db).await?;
    }
    set_recipients(&st, id, auth.user, &b.recipients).await?;
    one_badge(&st, space, id).await.map(Json)
}

async fn one_badge(st: &St, space: Id, id: Id) -> R<SpaceBadge> {
    space_badge_list(st, space, Some(id))
        .await?
        .pop()
        .map(|(b, _)| b)
        .ok_or_else(|| not_found("badge_not_found", "badge"))
}

/// `PATCH /api/spaces/{id}/badges/{badge}` (Manage space): change it; people left out of `recipients` lose it.
pub async fn update_badge(
    State(st): State<St>,
    auth: Auth,
    Path((space, badge)): Path<(Id, Id)>,
    Json(req): Json<SpaceBadgeEdit>,
) -> R<Json<SpaceBadge>> {
    require(&st, space, auth.user, perm::MANAGE_SPACE).await?;
    let (_, old_image) =
        space_badge_list(&st, space, Some(badge)).await?.pop().ok_or_else(|| not_found("badge_not_found", "badge"))?;
    let b = check_badge(&st, space, auth.user, &req, old_image).await?;
    sqlx::query("UPDATE space_badges SET name = ?, description = ?, color = ?, icon = ?, image_id = ? WHERE id = ?")
        .bind(&b.name)
        .bind(&b.description)
        .bind(&b.color)
        .bind(&b.icon)
        .bind(b.image)
        .bind(badge)
        .execute(&st.db)
        .await?;
    if b.image != old_image {
        crate::auth::release_upload(&st, old_image).await?;
        if let Some(img) = b.image {
            sqlx::query("UPDATE uploads SET used = 1 WHERE id = ?").bind(img).execute(&st.db).await?;
        }
    }
    set_recipients(&st, badge, auth.user, &b.recipients).await?;
    one_badge(&st, space, badge).await.map(Json)
}

/// `DELETE /api/spaces/{id}/badges/{badge}` (Manage space): everyone loses it.
pub async fn delete_badge(State(st): State<St>, auth: Auth, Path((space, badge)): Path<(Id, Id)>) -> R<StatusCode> {
    require(&st, space, auth.user, perm::MANAGE_SPACE).await?;
    let (_, image) =
        space_badge_list(&st, space, Some(badge)).await?.pop().ok_or_else(|| not_found("badge_not_found", "badge"))?;
    sqlx::query("DELETE FROM space_badges WHERE id = ?").bind(badge).execute(&st.db).await?;
    crate::auth::release_upload(&st, image).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- who plays…?

/// Every member's games in `space` (of those who show them): (user, game).
async fn space_games(st: &St, space: Id) -> R<Vec<(Id, Game)>> {
    let users = db::space_members(&st.db, space).await?;
    let mut out = vec![];
    // ponytail: one query per member; one joined query if spaces get thousands of members.
    for u in users {
        // Not someone who switched their games block off.
        let (data, ..) = stored(st, u).await?;
        if normalize_blocks(&data.look.blocks).iter().any(|b| b.id == "games" && b.on) {
            out.extend(games_of(st, u).await?.into_iter().map(|g| (u, g)));
        }
    }
    Ok(out)
}

/// `GET /api/spaces/{id}/games`: games people here have on their profiles, most played first, and who's looking
/// for a group.
pub async fn list_space_games(State(st): State<St>, auth: Auth, Path(space): Path<Id>) -> R<Json<SpaceGames>> {
    db::my_perms(&st.db, space, auth.user).await?;
    let mut out = SpaceGames::default();
    for (user, g) in space_games(&st, space).await? {
        if g.lfg && !out.lfg.contains(&user) {
            out.lfg.push(user);
        }
        match out.games.iter_mut().find(|o| same_game(o.appid, &o.name, g.appid, &g.name)) {
            Some(o) => {
                o.players += 1;
                o.lfg += u32::from(g.lfg);
            }
            None => out.games.push(SpaceGame {
                appid: g.appid,
                name: g.name,
                color: g.color,
                cover_url: g.cover_url,
                players: 1,
                lfg: u32::from(g.lfg),
            }),
        }
    }
    out.games.sort_by(|a, b| {
        b.players.cmp(&a.players).then(b.lfg.cmp(&a.lfg)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct PlayersQuery {
    pub appid: Option<u32>,
    pub name: Option<String>,
}

/// `GET /api/spaces/{id}/players?appid=` (or `?name=` for games not on Steam): who here plays it, looking for a
/// group first, then by rank, no rank last.
pub async fn list_players(
    State(st): State<St>,
    auth: Auth,
    Path(space): Path<Id>,
    Query(q): Query<PlayersQuery>,
) -> R<Json<Vec<GamePlayer>>> {
    db::my_perms(&st.db, space, auth.user).await?;
    let name = q.name.unwrap_or_default();
    if q.appid.is_none() && name.trim().is_empty() {
        return Err(bad("game_invalid", "which game?"));
    }
    let mut players: Vec<GamePlayer> = space_games(&st, space)
        .await?
        .into_iter()
        .filter(|(_, g)| same_game(g.appid, &g.name, q.appid, &name))
        .map(|(user_id, game)| GamePlayer { user_id, game })
        .collect();
    players.sort_by_key(|p| {
        (!p.game.lfg, std::cmp::Reverse(rank_score(&p.game.rank).map(|s| (1, s)).unwrap_or_default()))
    });
    Ok(Json(players))
}

// ---------------------------------------------------------------- Steam store search

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: String,
}

fn too_many(wait: Duration) -> ApiErr {
    ApiErr {
        status: StatusCode::TOO_MANY_REQUESTS,
        msg: "too many searches, try again in a moment".into(),
        retry_after_ms: Some(wait.as_millis() as u64),
        code: "searches_too_many",
        args: Vec::new(),
    }
}

/// `GET /api/games/search?q=`: Steam store search, names and app ids (covers come from Steam's CDN).
pub async fn search(State(st): State<St>, auth: Auth, Query(q): Query<SearchQuery>) -> R<Json<Vec<StoreGame>>> {
    let term = q.q.trim().to_string();
    if term.is_empty() || term.chars().count() > MAX_SEARCH_LEN || term.chars().any(char::is_control) {
        return Err(bad("search_query_invalid", "type a game's name"));
    }
    let key = term.to_lowercase();
    {
        let mut calls = st.profiles.calls.lock().unwrap();
        let mine = calls.1.entry(auth.user).or_default();
        mine.retain(|t| t.elapsed() < Duration::from_secs(60));
        if mine.len() >= SEARCHES_PER_MIN {
            return Err(too_many(Duration::from_secs(60).saturating_sub(mine[0].elapsed())));
        }
        mine.push(Instant::now());
    }
    if let Some((at, hit)) = st.profiles.search.lock().unwrap().get(&key)
        && at.elapsed() < SEARCH_TTL
    {
        return Ok(Json(hit.clone()));
    }
    {
        let mut calls = st.profiles.calls.lock().unwrap();
        calls.0.retain(|t| t.elapsed() < Duration::from_secs(60));
        if calls.0.len() >= STEAM_CALLS_PER_MIN {
            return Err(too_many(Duration::from_secs(60).saturating_sub(calls.0[0].elapsed())));
        }
        calls.0.push(Instant::now());
    }
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        utf8_percent_encode(&term, NON_ALPHANUMERIC)
    );
    let Some(v) = crate::embeds::fetch_json(&url).await else {
        return Err(ApiErr::new(StatusCode::BAD_GATEWAY, "search_unavailable", "Steam's store search didn't answer"));
    };
    let found = store_results(&v);
    let mut cache = st.profiles.search.lock().unwrap();
    if cache.len() > 2000 {
        cache.retain(|_, (at, _)| at.elapsed() < SEARCH_TTL);
    }
    cache.insert(key, (Instant::now(), found.clone()));
    Ok(Json(found))
}

/// Apps out of Steam's `storesearch` reply.
fn store_results(v: &serde_json::Value) -> Vec<StoreGame> {
    v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["type"].as_str().is_none_or(|t| t == "app"))
        .filter_map(|i| {
            let appid = u32::try_from(i["id"].as_u64()?).ok().filter(|&a| a > 0)?;
            let name: String = i["name"].as_str()?.chars().take(MAX_GAME_NAME_LEN).collect();
            Some(StoreGame { appid, name })
        })
        .take(MAX_SEARCH_RESULTS)
        .collect()
}

/// Fill the search cache (tests have no internet).
pub fn seed_search(st: &St, q: &str, games: Vec<StoreGame>) {
    st.profiles.search.lock().unwrap().insert(q.to_lowercase(), (Instant::now(), games));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years() {
        assert_eq!(year_of(laklak_proto::EPOCH_MS), 2026);
        assert_eq!(year_of(laklak_proto::EPOCH_MS - 1), 2025);
        assert_eq!(year_of(0), 1970);
        assert_eq!(year_of(951_782_400_000), 2000, "29 Feb 2000");
    }

    #[test]
    fn steam_reply() {
        let v = serde_json::json!({"total": 3, "items": [
            {"type": "app", "name": "Hades II", "id": 1145350},
            {"type": "sub", "name": "Bundle", "id": 5},
            {"type": "app", "name": "Broken"},
        ]});
        assert_eq!(store_results(&v), vec![StoreGame { appid: 1145350, name: "Hades II".into() }]);
        assert!(store_results(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn earned_keys() {
        let a = Activity { joined_year: 2026, best_streak: 30, wins: 1, voice_hours: 9, ..Default::default() };
        assert_eq!(a.earned(), ["word_streak_7", "word_streak_30", "word_wins_1", "since_2026"]);
    }
}
