//! Daily Word: our five-letter word game. Three words per language per day, played in order, the same for everyone
//! on the server; six tries each, two clues (a letter, a hint) at a point each, hard mode, streaks, points and
//! standings per space, the day's result posted to the space's game channel and a morning summary (by the "Daily
//! Word" bot) that tags yesterday's players.
//!
//! An answer never leaves the server until you've finished that word (clues come from here too), and every guess is checked here, so it can't be read
//! out of the app and results can't be faked. Answers come from our own curated lists (`words/`), shuffled with a
//! secret per-server seed, so the public lists don't give the order away.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use axum::Json;
use axum::extract::{Query, State};
use laklak_proto::word::{self, Clue, ClueReq, GuessReq, Mark, Overview, Player, Standing, Stats, Status, Today, WordResult};
use laklak_proto::{Event, Id, MessageKind};
use serde::Deserialize;

use crate::auth::Auth;
use crate::{R, St, bad, conflict, db, messages, now_ms};

/// #1 is 2026-11-20 (days since 1970-01-01).
const DAY_ONE: i64 = 20777;
const DAY_MS: i64 = 86_400_000;
/// The morning summary goes out at this local hour.
const SUMMARY_HOUR: i64 = 9;

struct Lang {
    /// Answers in this server's secret order.
    answers: Vec<String>,
    allowed: HashSet<String>,
    /// A short description of each answer (`word<TAB>hint`).
    hints: HashMap<String, String>,
}

static LANGS: OnceLock<HashMap<&'static str, Lang>> = OnceLock::new();

fn lines(s: &str) -> impl Iterator<Item = String> + '_ {
    s.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string)
}

/// Load the word lists and shuffle the answers with this server's seed (made once, kept in `game_meta`).
pub async fn init(st: &St) -> anyhow::Result<()> {
    let seed: Option<String> = sqlx::query_scalar("SELECT value FROM game_meta WHERE key = 'seed'").fetch_optional(&st.db).await?;
    let seed: u64 = match seed.and_then(|s| s.parse().ok()) {
        Some(s) => s,
        None => {
            let s: u64 = rand::random();
            sqlx::query("INSERT OR REPLACE INTO game_meta (key, value) VALUES ('seed', ?)").bind(s.to_string()).execute(&st.db).await?;
            s
        }
    };
    let mut map = HashMap::new();
    for (code, answers, allowed, extra, hints) in WORD_LISTS {
        let mut answers: Vec<String> = lines(answers).collect();
        answers.sort();
        answers.dedup();
        let allowed: HashSet<String> = lines(allowed).chain(lines(extra)).chain(answers.iter().cloned()).collect();
        shuffle(&mut answers, seed ^ fnv(code));
        map.insert(code, Lang { answers, allowed, hints: hints_of(hints) });
    }
    let _ = LANGS.set(map);
    Ok(())
}

/// Per language: answers, allowed guesses, more allowed guesses, hints.
const WORD_LISTS: [(&str, &str, &str, &str, &str); 2] = [
    (
        "en",
        include_str!("../words/en_answers.txt"),
        include_str!("../words/en_allowed.txt"),
        include_str!("../words/en_extra_allowed.txt"),
        include_str!("../words/en_hints.txt"),
    ),
    (
        "tr",
        include_str!("../words/tr_answers.txt"),
        include_str!("../words/tr_allowed.txt"),
        include_str!("../words/tr_extra_allowed.txt"),
        include_str!("../words/tr_hints.txt"),
    ),
];

fn hints_of(s: &str) -> HashMap<String, String> {
    lines(s).filter_map(|l| l.split_once('\t').map(|(w, h)| (w.trim().to_string(), h.trim().to_string()))).collect()
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

/// Fisher–Yates with splitmix64: the same seed always gives the same order.
fn shuffle(v: &mut [String], mut seed: u64) {
    let mut next = || {
        seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    };
    for i in (1..v.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

fn lang(code: &str) -> R<&'static Lang> {
    LANGS.get().and_then(|m| m.get(code)).ok_or_else(|| bad("lang_unsupported", "pick a language: en or tr"))
}

/// Today's day number in the game's time zone, and when tomorrow starts (ms).
pub(crate) fn today(st: &St) -> (i64, i64) {
    let offset = st.cfg.game_utc_offset_min * 60_000;
    let local = now_ms() + offset;
    let day = local.div_euclid(DAY_MS);
    (day, (day + 1) * DAY_MS - offset)
}

/// The day's answer number `word` (1..=WORDS; 0 is the single word of a day from before there were three).
fn answer(l: &Lang, day: i64, word: u8) -> &str {
    let d = day - DAY_ONE;
    let i = if word == 0 { d } else { d * word::WORDS as i64 + i64::from(word) - 1 };
    &l.answers[i.rem_euclid(l.answers.len() as i64) as usize]
}

/// One word of a player's day.
struct Play {
    user: Id,
    lang: String,
    day: i64,
    word: u8,
    guesses: Vec<String>,
    hard: bool,
    solved: bool,
    finished_at: Option<i64>,
    /// The letter clue's position.
    letter: Option<u8>,
    hint: bool,
}

/// `SELECT` a `Row` from word_plays (static SQL, for sqlx).
macro_rules! select_plays {
    ($rest:literal) => {
        concat!("SELECT user_id, lang, day, word, guesses, hard, solved, finished_at, clue_letter, clue_hint FROM word_plays ", $rest)
    };
}
type Row = (Id, String, i64, i64, String, bool, bool, Option<i64>, Option<i64>, bool);

impl From<Row> for Play {
    fn from((user, lang, day, word, g, hard, solved, finished_at, letter, hint): Row) -> Play {
        let guesses = serde_json::from_str(&g).unwrap_or_default();
        Play { user, lang, day, word: word as u8, guesses, hard, solved, finished_at, letter: letter.map(|l| l as u8), hint }
    }
}

impl Play {
    fn new(user: Id, lang: &str, day: i64, word: u8) -> Play {
        Play { user, lang: lang.into(), day, word, guesses: vec![], hard: false, solved: false, finished_at: None, letter: None, hint: false }
    }

    fn clues(&self) -> u8 {
        u8::from(self.letter.is_some()) + u8::from(self.hint)
    }

    /// Once finished: `points()` less a point per clue, never below 0.
    fn points(&self) -> i64 {
        if self.finished_at.is_none() { 0 } else { (points(self.guesses.len(), self.solved) - i64::from(self.clues())).max(0) }
    }

    fn status(&self) -> Status {
        if self.solved {
            Status::Won
        } else if self.finished_at.is_some() {
            Status::Lost
        } else {
            Status::Playing
        }
    }

    fn result(&self) -> WordResult {
        WordResult { status: self.status(), tries: self.guesses.len() as u8, clues: self.clues(), points: self.points() }
    }

    async fn save(&self, st: &St, space: Option<Id>) -> R<()> {
        sqlx::query(
            "INSERT INTO word_plays (user_id, lang, day, word, guesses, hard, solved, finished_at, space_id, clue_letter, clue_hint)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (user_id, lang, day, word) DO UPDATE SET guesses = excluded.guesses, hard = excluded.hard,
               solved = excluded.solved, finished_at = excluded.finished_at, space_id = COALESCE(excluded.space_id, word_plays.space_id),
               clue_letter = excluded.clue_letter, clue_hint = excluded.clue_hint",
        )
        .bind(self.user)
        .bind(&self.lang)
        .bind(self.day)
        .bind(self.word)
        .bind(serde_json::to_string(&self.guesses).unwrap_or_default())
        .bind(self.hard)
        .bind(self.solved)
        .bind(self.finished_at)
        .bind(space)
        .bind(self.letter)
        .bind(self.hint)
        .execute(&st.db)
        .await?;
        Ok(())
    }
}

/// Your words of `day` (not a day's single word from before), in order.
async fn plays(st: &St, user: Id, code: &str, day: i64) -> R<Vec<Play>> {
    let rows: Vec<Row> = sqlx::query_as(select_plays!("WHERE user_id = ? AND lang = ? AND day = ? AND word > 0 ORDER BY word"))
        .bind(user)
        .bind(code)
        .bind(day)
        .fetch_all(&st.db)
        .await?;
    Ok(rows.into_iter().map(Play::from).collect())
}

/// The word you're on: the first one not finished (the last once the day is done).
fn current(plays: &[Play]) -> u8 {
    (1..=word::WORDS as u8).find(|k| !plays.iter().any(|p| p.word == *k && p.finished_at.is_some())).unwrap_or(word::WORDS as u8)
}

/// The word you're on, ready to play (new if you haven't started it), or a conflict once the day is done.
async fn playing(st: &St, user: Id, code: &str, day: i64) -> R<Play> {
    let mine = plays(st, user, code, day).await?;
    let k = current(&mine);
    let p = mine.into_iter().find(|p| p.word == k).unwrap_or_else(|| Play::new(user, code, day, k));
    if p.finished_at.is_some() {
        return Err(conflict("puzzle_finished", "you've finished today's words — new ones come tomorrow"));
    }
    Ok(p)
}

fn marks(p: &Play, answer: &str) -> Vec<Vec<Mark>> {
    p.guesses.iter().map(|g| word::score(g, answer)).collect()
}

/// Points for one finished word: 6 for one try … 1 for six, 0 for a miss.
fn points(tries: usize, solved: bool) -> i64 {
    if solved { 7 - tries as i64 } else { 0 }
}

#[derive(Deserialize)]
pub struct WordQuery {
    pub lang: String,
    pub space_id: Option<Id>,
    /// Which of today's words to show (default: the one you're on).
    pub word: Option<u8>,
}

pub async fn get(State(st): State<St>, auth: Auth, Query(q): Query<WordQuery>) -> R<Json<Overview>> {
    Ok(Json(overview(&st, auth.user, &q.lang, q.space_id, q.word).await?))
}

pub async fn guess(State(st): State<St>, auth: Auth, Json(req): Json<GuessReq>) -> R<Json<Overview>> {
    let l = lang(&req.lang)?;
    let (day, _) = today(&st);
    let word = word::normalize(&req.lang, &req.word);
    if word.chars().count() != word::LENGTH {
        return Err(bad("word_length", "five letters, please"));
    }
    if !l.allowed.contains(&word) {
        return Err(bad("word_unknown", "not in the word list"));
    }
    let mut p = playing(&st, auth.user, &req.lang, day).await?;
    let answer = answer(l, day, p.word);
    if p.guesses.is_empty() {
        p.hard = req.hard;
    }
    if p.hard {
        let earlier: Vec<word::Guess> = p.guesses.iter().map(|g| word::Guess { word: g.clone(), marks: word::score(g, answer) }).collect();
        if let Some(miss) = word::hard_mode_miss(&req.lang, &word, &earlier) {
            return Err(match miss {
                word::HardMiss::Letter { pos, letter } => {
                    bad("hard_mode_letter", format!("hard mode: letter {pos} must be {letter}")).arg("pos", pos).arg("letter", letter)
                }
                word::HardMiss::Has { letter } => {
                    bad("hard_mode_has", format!("hard mode: the word has {letter}")).arg("letter", letter)
                }
            });
        }
    }
    p.guesses.push(word.clone());
    p.solved = word == answer;
    if p.solved || p.guesses.len() >= word::TRIES {
        p.finished_at = Some(now_ms());
    }
    p.save(&st, req.space_id).await?;
    if p.finished_at.is_some()
        && usize::from(p.word) == word::WORDS
        && let Some(space) = req.space_id
    {
        let _ = post_result(&st, auth.user, space, &req.lang, day).await;
    }
    Ok(Json(overview(&st, auth.user, &req.lang, req.space_id, Some(p.word)).await?))
}

/// Take a clue on the word you're on. The server picks the letter, so the answer stays here.
pub async fn clue(State(st): State<St>, auth: Auth, Json(req): Json<ClueReq>) -> R<Json<Overview>> {
    let l = lang(&req.lang)?;
    let (day, _) = today(&st);
    let mut p = playing(&st, auth.user, &req.lang, day).await?;
    match req.clue {
        Clue::Letter if p.letter.is_none() => {
            let answer: Vec<char> = answer(l, day, p.word).chars().collect();
            let open: Vec<usize> = (0..word::LENGTH).filter(|i| !p.guesses.iter().any(|g| g.chars().nth(*i) == Some(answer[*i]))).collect();
            p.letter = open.get(rand::random::<u32>() as usize % open.len().max(1)).map(|i| *i as u8);
        }
        Clue::Hint => p.hint = true,
        Clue::Letter => {}
    }
    p.save(&st, req.space_id).await?;
    Ok(Json(overview(&st, auth.user, &req.lang, req.space_id, Some(p.word)).await?))
}

fn flag(code: &str) -> &'static str {
    word::LANGS.iter().find(|(c, ..)| *c == code).map_or("", |(_, _, f)| f)
}

/// The spoiler-free day result: points, each word's tries (and a 💡 per clue), the grids side by side.
fn share_text(lang: &str, l: &Lang, plays: &[Play]) -> String {
    let Some(first) = plays.first() else { return String::new() };
    let hard = if plays.iter().all(|p| p.hard) { crate::lang::t(lang, "games.hard", &[]) } else { String::new() };
    let total: i64 = plays.iter().map(Play::points).sum();
    let head = crate::lang::t(
        lang,
        "games.share",
        &[
            ("flag", flag(&first.lang)),
            ("day", &(first.day - DAY_ONE + 1).to_string()),
            ("points", &total.to_string()),
            ("max", &(word::WORDS * 6).to_string()),
            ("hard", &hard),
        ],
    );
    let words: Vec<String> = plays
        .iter()
        .map(|p| format!("{}/6{}", if p.solved { p.guesses.len().to_string() } else { "X".into() }, "💡".repeat(p.clues().into())))
        .collect();
    let grids: Vec<Vec<String>> = plays
        .iter()
        .map(|p| {
            marks(p, answer(l, p.day, p.word))
                .iter()
                .map(|row| row.iter().map(|m| match m { Mark::Correct => "🟩", Mark::Present => "🟨", Mark::Absent => "⬛" }).collect())
                .collect()
        })
        .collect();
    let rows: Vec<String> = (0..grids.iter().map(Vec::len).max().unwrap_or(0))
        .map(|r| grids.iter().map(|g| g.get(r).cloned().unwrap_or_else(|| "⬜".repeat(word::LENGTH))).collect::<Vec<_>>().join(" "))
        .collect();
    format!("{head}\n{}\n{}", words.join(" · "), rows.join("\n"))
}

/// The day's result, as the player's own message in the space's game channel (if they may post there).
async fn post_result(st: &St, user: Id, space: Id, code: &str, day: i64) -> R<()> {
    let Some(channel) = game_channel(st, space).await? else { return Ok(()) };
    let acc = db::access(&st.db, user, channel).await?;
    if !acc.can_post() {
        return Ok(());
    }
    let lang = crate::lang::user_lang(&st.db, user).await;
    let content = share_text(lang, self::lang(code)?, &plays(st, user, code, day).await?);
    messages::post_system(st, &acc.ch, user, MessageKind::Default, None, &content).await?;
    Ok(())
}

async fn game_channel(st: &St, space: Id) -> R<Option<Id>> {
    Ok(sqlx::query_scalar::<_, Option<Id>>("SELECT game_channel_id FROM spaces WHERE id = ?")
        .bind(space)
        .fetch_optional(&st.db)
        .await?
        .flatten())
}

/// A player's words of one day that count (the three, or a day's single word from before there were three), and
/// whether they're all finished.
fn day_words(rows: &[Play]) -> (Vec<&Play>, bool) {
    let new = rows.iter().any(|p| p.word > 0);
    let words: Vec<&Play> = rows.iter().filter(|p| (p.word > 0) == new).collect();
    let done = words.iter().filter(|p| p.finished_at.is_some()).count() == if new { word::WORDS } else { 1 };
    (words, done)
}

/// One player's Daily Word days, for profiles and badges: each day played (either language) and whether every word
/// of it was found in one language; and all their points.
#[derive(Default)]
pub(crate) struct WordDays {
    pub days: std::collections::BTreeMap<i64, bool>,
    pub points: i64,
}

/// Everyone's days (user, day) with every word of the day found in one language, for badge rarity: one aggregate
/// query that reads no guesses (rows from before three words: that day's single word found).
pub(crate) async fn won_days(st: &St) -> R<Vec<(Id, i64)>> {
    Ok(sqlx::query_as(
        "SELECT DISTINCT user_id, day FROM (SELECT user_id, day FROM word_plays GROUP BY user_id, lang, day
           HAVING CASE WHEN MAX(word) > 0 THEN SUM(word > 0 AND solved = 1 AND finished_at IS NOT NULL) = ?
                  ELSE SUM(solved = 1 AND finished_at IS NOT NULL) > 0 END)
         ORDER BY user_id, day",
    )
    .bind(word::WORDS as i64)
    .fetch_all(&st.db)
    .await?)
}

/// `WordDays` of one player, or of everyone.
pub(crate) async fn word_days(st: &St, user: Option<Id>) -> R<HashMap<Id, WordDays>> {
    let rows: Vec<Row> = match user {
        Some(u) => sqlx::query_as(select_plays!("WHERE user_id = ? ORDER BY day, user_id, lang, word")).bind(u).fetch_all(&st.db).await?,
        None => sqlx::query_as(select_plays!("ORDER BY day, user_id, lang, word")).fetch_all(&st.db).await?,
    };
    let rows: Vec<Play> = rows.into_iter().map(Play::from).collect();
    let mut out: HashMap<Id, WordDays> = HashMap::new();
    for group in rows.chunk_by(|a, b| (a.day, a.user, &a.lang) == (b.day, b.user, &b.lang)) {
        let (words, done) = day_words(group);
        let finished: Vec<&Play> = words.iter().copied().filter(|p| p.finished_at.is_some()).collect();
        let e = out.entry(group[0].user).or_default();
        *e.days.entry(group[0].day).or_default() |= done && finished.iter().all(|p| p.solved);
        e.points += finished.iter().map(|p| p.points()).sum::<i64>();
    }
    Ok(out)
}

async fn overview(st: &St, user: Id, code: &str, space: Option<Id>, show: Option<u8>) -> R<Overview> {
    let l = lang(code)?;
    let (day, next) = today(st);
    let mine = plays(st, user, code, day).await?;
    let k = show.unwrap_or(u8::MAX).clamp(1, current(&mine));
    let this = mine.iter().find(|p| p.word == k);
    let answer = answer(l, day, k);
    let state = this.map_or(Status::Playing, Play::status);
    let mut today = Today {
        lang: code.into(),
        number: day - DAY_ONE + 1,
        word: k,
        guesses: this.map(|p| p.guesses.iter().map(|g| word::Guess { word: g.clone(), marks: word::score(g, answer) }).collect()).unwrap_or_default(),
        hard: this.is_some_and(|p| p.hard),
        status: state,
        answer: (state != Status::Playing).then(|| answer.to_string()),
        letter: this.and_then(|p| p.letter).and_then(|i| answer.chars().nth(i.into()).map(|c| (i, word::display(code, &c.to_string())))),
        hint: this.filter(|p| p.hint).and_then(|_| l.hints.get(answer).cloned()),
        words: mine.iter().map(Play::result).collect(),
        share: None,
        next_in_ms: next - now_ms(),
    };
    if today.day_done() {
        today.share = Some(share_text(crate::lang::user_lang(&st.db, user).await, l, &mine));
    }
    // The space's people: who played today, and the standings.
    let members: Vec<Id> = match space {
        Some(sp) if db::is_member(&st.db, sp, user).await? => db::space_members(&st.db, sp).await?,
        _ => vec![user],
    };
    let rows: Vec<Row> =
        sqlx::query_as(select_plays!("WHERE user_id IN (SELECT value FROM json_each(?)) ORDER BY day, user_id, lang, word"))
            .bind(db::json_ids(&members))
            .fetch_all(&st.db)
            .await?;
    let rows: Vec<Play> = rows.into_iter().map(Play::from).collect();
    let mut players = vec![];
    let (mut week, mut month, mut all): (HashMap<Id, Standing>, HashMap<Id, Standing>, HashMap<Id, Standing>) = Default::default();
    let mut stats = Stats { distribution: vec![0; word::TRIES], ..Default::default() };
    let mut streak_days: Vec<(i64, bool)> = vec![];
    for group in rows.chunk_by(|a, b| (a.day, a.user, &a.lang) == (b.day, b.user, &b.lang)) {
        let (words, done) = day_words(group);
        let (uid, d, lc) = (group[0].user, group[0].day, group[0].lang.as_str());
        let finished: Vec<&Play> = words.iter().copied().filter(|p| p.finished_at.is_some()).collect();
        let pts: i64 = finished.iter().map(|p| p.points()).sum();
        let won = finished.iter().filter(|p| p.solved).count();
        let all_found = done && won == words.len();
        if lc == code && d == day {
            let status = if !done { Status::Playing } else if all_found { Status::Won } else { Status::Lost };
            players.push(Player { user_id: uid, done: finished.len() as u8, points: pts, status });
        }
        if uid == user && lc == code {
            for p in &finished {
                stats.played += 1;
                if p.solved {
                    stats.won += 1;
                    if let Some(slot) = stats.distribution.get_mut(p.guesses.len().saturating_sub(1)) {
                        *slot += 1;
                    }
                }
            }
        }
        // A day counts once its words are all finished, or once it's over.
        if !done && d >= day {
            continue;
        }
        if !finished.is_empty() {
            for (table, from) in [(&mut week, day - 6), (&mut month, day - 29), (&mut all, i64::MIN)] {
                if d >= from {
                    let e = table.entry(uid).or_insert(Standing { user_id: uid, points: 0, played: 0, won: 0 });
                    e.points += pts;
                    e.played += finished.len() as u32;
                    e.won += won as u32;
                }
            }
        }
        if uid == user && lc == code {
            streak_days.push((d, all_found));
        }
    }
    // Streaks: consecutive days with every word found; the current one may end today or yesterday.
    let (mut run, mut last) = (0u32, None::<i64>);
    for (d, solved) in &streak_days {
        run = if *solved && last == Some(d - 1) { run + 1 } else if *solved { 1 } else { 0 };
        last = solved.then_some(*d);
        stats.max_streak = stats.max_streak.max(run);
    }
    stats.current_streak = if last.is_some_and(|d| d >= day - 1) { run } else { 0 };
    players.sort_by_key(|p| (std::cmp::Reverse(p.done), std::cmp::Reverse(p.points)));
    let rank = |m: HashMap<Id, Standing>| {
        let mut v: Vec<Standing> = m.into_values().collect();
        v.sort_by_key(|s| (std::cmp::Reverse(s.points), std::cmp::Reverse(s.won), s.user_id));
        v
    };
    Ok(Overview { today, players, stats, week: rank(week), month: rank(month), all_time: rank(all) })
}

// ---------------------------------------------------------------- the morning summary

/// Every few minutes: once it's past the summary hour, post yesterday's results to each space's game channel.
pub async fn summaries(st: St) {
    loop {
        if let Err(e) = summarize(&st).await {
            tracing::warn!("daily word summary: {}", e.msg);
        }
        tokio::time::sleep(Duration::from_secs(300)).await;
    }
}

async fn summarize(st: &St) -> R<()> {
    let (day, _) = today(st);
    let local_hour = (now_ms() + st.cfg.game_utc_offset_min * 60_000).rem_euclid(DAY_MS) / 3_600_000;
    if local_hour < SUMMARY_HOUR {
        return Ok(());
    }
    let yesterday = day - 1;
    let spaces: Vec<(Id, Id)> = sqlx::query_as(
        "SELECT id, game_channel_id FROM spaces WHERE game_channel_id IS NOT NULL
         AND id NOT IN (SELECT space_id FROM game_summaries WHERE day = ?)",
    )
    .bind(yesterday)
    .fetch_all(&st.db)
    .await?;
    for (space, channel) in spaces {
        sqlx::query("INSERT OR IGNORE INTO game_summaries (space_id, day) VALUES (?, ?)").bind(space).bind(yesterday).execute(&st.db).await?;
        let members = db::space_members(&st.db, space).await?;
        let mut lines = vec![];
        for (code, _, flag) in word::LANGS {
            let rows: Vec<Row> = sqlx::query_as(select_plays!("WHERE lang = ? AND day = ? AND user_id IN (SELECT value FROM json_each(?)) ORDER BY user_id, word"))
            .bind(code)
            .bind(yesterday)
            .bind(db::json_ids(&members))
            .fetch_all(&st.db)
            .await?;
            let rows: Vec<Play> = rows.into_iter().map(Play::from).collect();
            // Per player: day points out of the most they could have had, and when they finished.
            let mut ranked: Vec<(Id, i64, usize, i64)> = rows
                .chunk_by(|a, b| a.user == b.user)
                .filter_map(|group| {
                    let (words, _) = day_words(group);
                    let at = words.iter().filter_map(|p| p.finished_at).max()?;
                    Some((group[0].user, words.iter().map(|p| p.points()).sum(), if words[0].word == 0 { 6 } else { word::WORDS * 6 }, at))
                })
                .collect();
            if ranked.is_empty() {
                continue;
            }
            ranked.sort_by_key(|(_, pts, _, at)| (std::cmp::Reverse(*pts), *at));
            let parts: Vec<String> = ranked
                .iter()
                .enumerate()
                .map(|(i, (u, pts, max, _))| format!("{}<@{u}> {pts}/{max}", if i == 0 && *pts > 0 { "👑 " } else { "" }))
                .collect();
            lines.push(format!("{flag} {}", parts.join(" · ")));
        }
        if lines.is_empty() {
            continue;
        }
        let Ok(ch) = db::channel(&st.db, channel).await else { continue };
        let bot = bot_user(st, space).await?;
        let owner: Option<Id> = sqlx::query_scalar("SELECT owner_id FROM spaces WHERE id = ?").bind(space).fetch_optional(&st.db).await.ok().flatten();
        let lang = match owner {
            Some(o) => crate::lang::user_lang(&st.db, o).await,
            None => "en",
        };
        let content = crate::lang::t(lang, "games.recap", &[("day", &(yesterday - DAY_ONE + 1).to_string()), ("lines", &lines.join("\n"))]);
        messages::post_system(st, &ch, bot, MessageKind::Default, None, &content).await?;
    }
    Ok(())
}

/// The Daily Word bot (made on first use, can't sign in) as a member of `space`.
async fn bot_user(st: &St, space: Id) -> R<Id> {
    let existing: Option<Id> = sqlx::query_scalar("SELECT id FROM users WHERE bot = 1 AND display_name = 'Daily Word'").fetch_optional(&st.db).await?;
    let id = match existing {
        Some(id) => id,
        None => {
            let id = st.id();
            let mut name = "daily.word".to_string();
            for n in 2..50 {
                let taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username = ?)").bind(&name).fetch_one(&st.db).await?;
                if !taken {
                    break;
                }
                name = format!("daily.word{n}");
            }
            sqlx::query(
                "INSERT INTO users (id, username, display_name, password_hash, about, bot, created_at)
                 VALUES (?, ?, 'Daily Word', '!', 'Posts yesterday''s Daily Word results every morning.', 1, ?)",
            )
            .bind(id)
            .bind(&name)
            .bind(now_ms())
            .execute(&st.db)
            .await?;
            id
        }
    };
    let added = sqlx::query("INSERT OR IGNORE INTO members (space_id, user_id, role, joined_at) VALUES (?, ?, 'member', ?)")
        .bind(space)
        .bind(id)
        .bind(now_ms())
        .execute(&st.db)
        .await?;
    if added.rows_affected() > 0 {
        let s = db::space(&st.db, space).await?;
        if let (Some(member), Ok(user)) = (s.members.into_iter().find(|m| m.user_id == id), db::user(&st.db, id).await) {
            let all = db::space_members(&st.db, space).await?;
            st.hub.send(&all, &Event::MemberAdd { space_id: space, member, user });
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_order() {
        let mut a: Vec<String> = (0..50).map(|i| i.to_string()).collect();
        let mut b = a.clone();
        shuffle(&mut a, 42);
        shuffle(&mut b, 42);
        assert_eq!(a, b);
        let mut c = b.clone();
        shuffle(&mut c, 43);
        assert_ne!(b, c);
        assert_eq!(points(1, true), 6);
        assert_eq!(points(6, true), 1);
        assert_eq!(points(6, false), 0);
    }

    #[test]
    fn clues_cost_a_point_each() {
        let mut p = Play::new(1, "en", DAY_ONE, 1);
        p.guesses = vec!["crane".into(), "react".into()];
        assert_eq!(p.points(), 0, "nothing until it's finished");
        p.solved = true;
        p.finished_at = Some(1);
        assert_eq!(p.points(), 5);
        p.letter = Some(2);
        p.hint = true;
        assert_eq!(p.points(), 3);
        p.guesses = vec!["crane".into(); 6];
        assert_eq!(p.points(), 0, "never below zero");
        // the three words of a day, and a day from before
        let three = [1, 2, 3].map(|k| Play { finished_at: Some(1), ..Play::new(1, "en", DAY_ONE, k) });
        assert!(day_words(&three).1 && !day_words(&three[..2]).1);
        let old = [Play { finished_at: Some(1), ..Play::new(1, "en", DAY_ONE, 0) }];
        assert!(day_words(&old).1);
    }

    #[test]
    fn every_answer_has_a_hint() {
        for (code, answers, _, _, hints) in WORD_LISTS {
            let hints = hints_of(hints);
            for w in lines(answers) {
                let h = hints.get(&w).map(|h| word::normalize(code, h)).unwrap_or_default();
                assert!(!h.is_empty(), "{code}: no hint for {w}");
                assert!(!h.contains(&w), "{code}: the hint for {w} gives it away: {h}");
            }
        }
    }
}
