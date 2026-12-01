//! Profiles: the full profile page (look, facts, games, badges, showcase blocks), space badges and the
//! "Who plays…?" filter. `GET /api/users/{id}/profile`, `PUT /api/me/profile`, `/api/spaces/{id}/badges`,
//! `/api/spaces/{id}/games`, `/api/spaces/{id}/players`, `GET /api/games/search?q=`.

use serde::{Deserialize, Serialize};

use crate::{Id, Millis, Photo};

/// Favourite games on a profile.
pub const MAX_GAMES: usize = 6;
pub const MAX_LANGUAGES: usize = 5;
pub const MAX_INTERESTS: usize = 12;
/// One interest tag, one language, the country.
pub const MAX_TAG_LEN: usize = 24;
pub const MAX_COUNTRY_LEN: usize = 40;
pub const MAX_PRONOUNS_LEN: usize = 24;
pub const MAX_TIME_ZONE_LEN: usize = 64;
pub const MAX_GAME_NAME_LEN: usize = 64;
/// Rank and main role on a game ("Premier 18,450", "Entry").
pub const MAX_RANK_LEN: usize = 32;
pub const MAX_HOURS: u32 = 100_000;
/// The free text block.
pub const MAX_TEXT_TITLE_LEN: usize = 40;
pub const MAX_TEXT_LEN: usize = 500;
/// Badges someone may hide (more than exist, so any set fits).
pub const MAX_HIDDEN: usize = 100;
/// Looking for group switches itself off after this long (and when you join a call).
pub const LFG_MS: Millis = 3 * 3600 * 1000;
/// Space badges.
pub const MAX_SPACE_BADGES: usize = 50;
pub const MAX_BADGE_NAME_LEN: usize = 32;
pub const MAX_BADGE_WHAT_LEN: usize = 100;
pub const MAX_BADGE_RECIPIENTS: usize = 200;
/// Steam store search: the most characters in a query, the most results.
pub const MAX_SEARCH_LEN: usize = 64;
pub const MAX_SEARCH_RESULTS: usize = 8;

/// Header backgrounds: preset gradients (`profile.bg.<id>`), drawn by the app.
pub const GRADIENTS: [&str; 8] = ["splash", "neon", "sunset", "aurora", "ember", "deep_sea", "forest", "night"];
/// Header backgrounds: preset patterns over the accent colour (`profile.img.<id>`).
pub const IMAGES: [&str; 4] = ["dots", "grid", "stripes", "stars"];
/// Accent swatches the editor offers (any `#rrggbb` is accepted).
pub const ACCENTS: [&str; 8] = ["#f0609e", "#30d5c8", "#f6c344", "#7ee8a2", "#9b8cff", "#ff8a5c", "#5fb3e3", "#f0f1fa"];
/// Avatar frames; the ones after `FREE_FRAMES` are unlocked by a badge (`Badge::frame`).
pub const FRAMES: [&str; 7] = ["none", "accent", "splash", "double", "flame", "gold", "neon"];
pub const FREE_FRAMES: usize = 4;
/// Showcase blocks (`profile.block.<id>`), in their default order.
pub const BLOCKS: [&str; 7] = ["about", "common", "games", "badges", "word", "photos", "text"];
/// Pictures a space badge can have instead of an upload (icon names).
pub const BADGE_ICONS: [&str; 8] = ["star", "trophy", "flame", "shield", "heart", "crown", "gamepad", "bolt"];

/// Automatic badges: (kind, goal, the avatar frame it unlocks). Key `<kind>_<goal>`; text `badges.<key>.name` /
/// `.what`. `word_streak`: best run of days with every word found; `word_wins`: such days; `voice`: hours in
/// calls; `stream`: streams started; `stream_audience`: people watching one stream at once. Plus `since_<year>`
/// (`badges.since.*`), the year you joined.
pub const AUTO_BADGES: [(&str, u32, Option<&str>); 10] = [
    ("word_streak", 7, None),
    ("word_streak", 30, None),
    ("word_streak", 100, Some("flame")),
    ("word_wins", 1, None),
    ("word_wins", 50, Some("gold")),
    ("voice", 10, None),
    ("voice", 100, None),
    ("voice", 1000, Some("neon")),
    ("stream", 1, None),
    ("stream_audience", 10, None),
];

/// `#rrggbb`.
pub fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// The header background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Background {
    /// One of `GRADIENTS`.
    Gradient(String),
    /// One of `IMAGES`.
    Image(String),
    /// An image upload of yours (upload id).
    Upload(Id),
}

impl Default for Background {
    fn default() -> Self {
        Background::Gradient("splash".into())
    }
}

/// A showcase block and whether it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub on: bool,
}

/// Every block of `BLOCKS` once, in `blocks`' order (unknown and repeated ones dropped), missing ones added on.
pub fn normalize_blocks(blocks: &[Block]) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    for b in blocks {
        if BLOCKS.contains(&b.id.as_str()) && !out.iter().any(|o| o.id == b.id) {
            out.push(b.clone());
        }
    }
    for id in BLOCKS {
        if !out.iter().any(|o| o.id == id) {
            out.push(Block { id: id.into(), on: true });
        }
    }
    out
}

/// How a profile looks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default)]
    pub background: Background,
    /// `#rrggbb`, or empty for the app's accent.
    #[serde(default)]
    pub accent: String,
    /// One of `FRAMES`; empty = none.
    #[serde(default)]
    pub frame: String,
    /// Badge key shown in the header (`Badge::key`).
    #[serde(default)]
    pub featured: Option<String>,
    /// All of `BLOCKS`, in order.
    #[serde(default)]
    pub blocks: Vec<Block>,
}

/// The facts strip.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    #[serde(default)]
    pub languages: Vec<String>,
    /// IANA name, e.g. `Europe/Istanbul`.
    #[serde(default)]
    pub time_zone: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub pronouns: String,
}

/// A favourite game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Game {
    /// Steam app id (cover from Steam's CDN), or none for a game added by name.
    #[serde(default)]
    pub appid: Option<u32>,
    pub name: String,
    /// Games not on Steam: the cover colour (`#rrggbb`).
    #[serde(default)]
    pub color: String,
    /// Games not on Steam: an uploaded cover (upload id; in a reply `cover_url` has its URL).
    #[serde(default)]
    pub cover: Option<Id>,
    #[serde(default)]
    pub cover_url: Option<String>,
    /// Self-reported.
    #[serde(default)]
    pub rank: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub hours: u32,
    /// Looking for group. Saving `true` keeps a running LFG's end time or starts a new one (`LFG_MS`).
    #[serde(default)]
    pub lfg: bool,
    /// When LFG ends (replies only).
    #[serde(default)]
    pub lfg_until: Option<Millis>,
}

/// Same game: the same Steam app, or (not on Steam) the same name ignoring case.
pub fn same_game(a_appid: Option<u32>, a_name: &str, b_appid: Option<u32>, b_name: &str) -> bool {
    match (a_appid, b_appid) {
        (Some(a), Some(b)) => a == b,
        (None, None) => a_name.trim().to_lowercase() == b_name.trim().to_lowercase(),
        _ => false,
    }
}

/// Five rarities by the share of members who have a badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    /// From the share of members (percent) who have it.
    pub fn of(percent: f32) -> Rarity {
        match percent {
            p if p >= 35.0 => Rarity::Common,
            p if p >= 10.0 => Rarity::Uncommon,
            p if p >= 5.0 => Rarity::Rare,
            p if p >= 1.0 => Rarity::Epic,
            _ => Rarity::Legendary,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
            Rarity::Legendary => "legendary",
        }
    }
}

/// A space badge as it shows on a profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceBadgeInfo {
    pub id: Id,
    pub space_id: Id,
    pub space_name: String,
    pub name: String,
    pub description: String,
    pub color: String,
    /// One of `BADGE_ICONS`, used when there's no picture.
    pub icon: String,
    pub image: Option<String>,
}

/// A badge on a profile: an automatic one (`kind` + `goal`, text from `badges.<kind>.name` / `.what` with
/// `{{ n }}` = goal) or a space badge (`space`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Badge {
    /// `<kind>_<goal>` for automatic badges, `space_<id>` for space badges.
    pub key: String,
    /// `word_streak`, `word_wins`, `voice`, `stream`, `stream_audience`, `since`, or `space`.
    pub kind: String,
    /// Days, wins, hours, people, or the year.
    pub goal: u32,
    /// Earned, and when (none: locked).
    pub earned_at: Option<Millis>,
    /// Locked badges, on your own profile only: (where you are, the goal).
    #[serde(default)]
    pub progress: Option<(u32, u32)>,
    /// Automatic badges: the share of members who have it, in percent.
    #[serde(default)]
    pub share: Option<f32>,
    /// The owner hid it (only they see hidden badges).
    #[serde(default)]
    pub hidden: bool,
    /// The avatar frame it unlocks.
    #[serde(default)]
    pub frame: Option<String>,
    #[serde(default)]
    pub space: Option<SpaceBadgeInfo>,
}

/// Daily Word on a profile (both languages; a day counts once every word of it was found in one).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WordSummary {
    pub streak: u32,
    pub best: u32,
    /// Days with every word found.
    pub wins: u32,
    pub points: i64,
    /// The last seven days, oldest first: played.
    pub week: Vec<bool>,
}

/// What you share with someone: spaces (ids; you know their names) and favourite games (names).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InCommon {
    pub spaces: Vec<Id>,
    pub games: Vec<String>,
}

/// `GET /api/users/{id}/profile`: someone's profile as you see it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub user_id: Id,
    pub look: Look,
    /// The uploaded background's URL.
    pub background_url: Option<String>,
    pub facts: Facts,
    pub interests: Vec<String>,
    pub text_title: String,
    pub text: String,
    pub games: Vec<Game>,
    /// Earned ones first; space badges last.
    pub badges: Vec<Badge>,
    /// Frames the owner may pick (`FRAMES` they unlocked).
    pub frames: Vec<String>,
    pub word: WordSummary,
    pub voice_hours: u32,
    /// Days seen online in the last four weeks, per UTC hour of the day (24 values).
    pub online_hours: Vec<u16>,
    /// Not on your own profile.
    pub in_common: Option<InCommon>,
    pub photos: Vec<Photo>,
}

/// `PUT /api/me/profile`: everything at once (what Save in Edit profile sends).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileEdit {
    pub look: Look,
    pub facts: Facts,
    pub interests: Vec<String>,
    #[serde(default)]
    pub text_title: String,
    #[serde(default)]
    pub text: String,
    pub games: Vec<Game>,
    /// Badge keys hidden from your profile.
    #[serde(default)]
    pub hidden_badges: Vec<String>,
}

/// A space badge with who holds it (`GET /api/spaces/{id}/badges`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceBadge {
    pub id: Id,
    pub space_id: Id,
    pub name: String,
    pub description: String,
    pub color: String,
    pub icon: String,
    pub image: Option<String>,
    /// The picture's upload id (send it back to keep the picture).
    #[serde(default)]
    pub image_id: Option<Id>,
    /// (user, given at).
    pub recipients: Vec<(Id, Millis)>,
}

/// Create or change a space badge (people with Manage space). Recipients left out of a change lose it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpaceBadgeEdit {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub color: String,
    #[serde(default)]
    pub icon: String,
    /// An image upload; `None` keeps the icon.
    #[serde(default)]
    pub image: Option<Id>,
    pub recipients: Vec<Id>,
}

/// A game people in a space have on their profiles (`GET /api/spaces/{id}/games`), most played first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceGame {
    pub appid: Option<u32>,
    pub name: String,
    pub color: String,
    pub cover_url: Option<String>,
    pub players: u32,
    pub lfg: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpaceGames {
    pub games: Vec<SpaceGame>,
    /// Members looking for a group in any game now.
    pub lfg: Vec<Id>,
}

/// Someone who plays the filtered game (`GET /api/spaces/{id}/players?appid=` or `?name=`): looking for a group
/// first, then by rank, people without a rank last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GamePlayer {
    pub user_id: Id,
    pub game: Game,
}

/// A Steam store search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoreGame {
    pub appid: u32,
    pub name: String,
}

/// Steam's library cover (2:3), and its wide header as the fallback.
pub fn steam_cover(appid: u32) -> (String, String) {
    let base = format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}");
    (format!("{base}/library_600x900.jpg"), format!("{base}/header.jpg"))
}

/// Ranks are free text; this orders them well enough to sort a list: a known tier word, then the biggest number
/// in it (roman numerals count). None for no rank.
// ponytail: one tier ladder for every game, and a higher number is better (true for ratings and most divisions,
// not for League's "Diamond I"); per-game rank lists if people ask for exact orders.
pub fn rank_score(rank: &str) -> Option<(usize, u64)> {
    const TIERS: [&str; 16] = [
        "iron",
        "bronze",
        "silver",
        "gold",
        "platinum",
        "emerald",
        "diamond",
        "ascendant",
        "master",
        "elite",
        "immortal",
        "grandmaster",
        "champion",
        "challenger",
        "radiant",
        "legend",
    ];
    let r = rank.trim().to_lowercase();
    if r.is_empty() {
        return None;
    }
    let tier = r
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| TIERS.iter().position(|t| *t == w).map(|i| i + 1))
        .max()
        .unwrap_or(0);
    let digits: String = r.chars().filter(|c| c.is_ascii_digit() || c.is_whitespace()).collect();
    let mut number = digits.split_whitespace().filter_map(|n| n.parse::<u64>().ok()).max().unwrap_or(0);
    if number == 0 {
        let roman = |w: &str| ["i", "ii", "iii", "iv", "v"].iter().position(|x| *x == w).map(|i| i as u64 + 1);
        number = r.split_whitespace().filter_map(roman).max().unwrap_or(0);
    }
    Some((tier, number))
}

/// "Usually online": the longest run of hours (in the viewer's time, `offset_min` east of UTC) with at least half
/// the busiest hour's days, if there's enough to go by. Returns (first hour, hour after the last), 0..24.
pub fn usual_hours(utc: &[u16], offset_min: i32) -> Option<(u8, u8)> {
    if utc.len() != 24 {
        return None;
    }
    let max = *utc.iter().max()?;
    if max < 3 {
        return None;
    }
    let shift = offset_min.div_euclid(60);
    let local = |h: i32| utc[(h - shift).rem_euclid(24) as usize];
    let busy: Vec<bool> = (0..24).map(|h| local(h) * 2 >= max).collect();
    if busy.iter().all(|b| *b) {
        return None;
    }
    // Longest circular run of busy hours.
    let (mut best, mut best_len) = (0, 0);
    for start in 0..24 {
        if busy[start] && !busy[(start + 23) % 24] {
            let len = (0..24).take_while(|i| busy[(start + i) % 24]).count();
            if len > best_len {
                (best, best_len) = (start, len);
            }
        }
    }
    (best_len > 0).then(|| (best as u8, ((best + best_len) % 24) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rarity_tiers() {
        assert_eq!(Rarity::of(62.0), Rarity::Common);
        assert_eq!(Rarity::of(24.0), Rarity::Uncommon);
        assert_eq!(Rarity::of(6.0), Rarity::Rare);
        assert_eq!(Rarity::of(1.8), Rarity::Epic);
        assert_eq!(Rarity::of(0.4), Rarity::Legendary);
    }

    #[test]
    fn ranks_sort() {
        assert!(rank_score("Premier 21,300") > rank_score("Premier 18,450"), "comma groups");
        assert!(rank_score("Diamond 2") > rank_score("Gold 3"));
        assert!(rank_score("Champion I") > rank_score("Diamond III"));
        assert_eq!(rank_score("  "), None);
        assert!(rank_score("Casual").is_some());
    }

    #[test]
    fn blocks_normalized() {
        let b = normalize_blocks(&[
            Block { id: "games".into(), on: false },
            Block { id: "nope".into(), on: true },
            Block { id: "games".into(), on: true },
        ]);
        assert_eq!(b.len(), BLOCKS.len());
        assert_eq!(b[0], Block { id: "games".into(), on: false });
        assert_eq!(b[1].id, "about");
    }

    #[test]
    fn usual_hours_wrap_midnight() {
        let mut h = [0u16; 24];
        for x in [18, 19, 20, 21, 22] {
            h[x] = 10; // UTC 18:00-23:00 is 21:00-02:00 in UTC+3
        }
        h[3] = 1;
        assert_eq!(usual_hours(&h, 180), Some((21, 2)));
        assert_eq!(usual_hours(&h, 0), Some((18, 23)));
        assert_eq!(usual_hours(&[1; 24], 0), None, "too little to go by");
        assert_eq!(usual_hours(&[5; 24], 0), None, "always on");
    }

    #[test]
    fn games_match() {
        assert!(same_game(Some(730), "CS2", Some(730), "Counter-Strike 2"));
        assert!(same_game(None, "Okey 101 ", None, "okey 101"));
        assert!(!same_game(Some(1), "Okey", None, "Okey"));
    }
}
