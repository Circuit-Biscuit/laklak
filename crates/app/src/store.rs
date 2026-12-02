//! All app state, as signals, plus the actions that change it.
//!
//! One `Store` (a bundle of `Copy` signal handles) lives for the whole app. Gateway events land in
//! `apply`, user actions go through the functions at the bottom, which update the UI first
//! (optimistically) and then tell the server.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// A shared action. Plain `Arc`s (not arena `Callback`s) so menus and dialogs can never outlive them.
pub type Action = Arc<dyn Fn() + Send + Sync>;

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::*;
use serde::{Deserialize, Serialize};

use crate::{api, util};

// ---------------------------------------------------------------- types

/// Settings synced between your devices (stored on the server as JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "dark", "darker", "midnight", "light" or "system".
    pub theme: String,
    /// Colour theme (a gradient from `ui::settings::GRADIENTS`); empty = none. It brings its own light/dark base.
    pub gradient: String,
    /// Accent colour as `#rrggbb`; empty = the default blurple.
    pub accent: String,
    /// App icon variant (taskbar, tray, browser tab); see `APP_ICONS` in glue.js.
    pub app_icon: String,
    pub compact: bool,
    pub font_size: u8,
    /// Space between message groups, in px.
    pub group_spacing: u8,
    /// Show link previews (YouTube, pages, pictures).
    pub embeds: bool,
    /// Accessibility: colour saturation in %, reduced motion, underlined links.
    pub saturation: u8,
    pub reduce_motion: bool,
    pub underline_links: bool,
    pub notifications: bool,
    /// Notify (and play a sound) for every message, not only DMs and mentions.
    pub notify_all: bool,
    pub sounds: bool,
    /// Which message sound: "chime", "pop", "soft" or "ping".
    pub message_sound: String,
    /// Unread badge on the taskbar / dock / tray icon, and flashing the taskbar on a notification.
    pub badge: bool,
    pub flash: bool,
    /// Muted spaces and channels: no unread marks, no notifications.
    pub muted: Vec<Id>,
    /// Collapsed categories.
    pub collapsed: Vec<Id>,
    pub show_members: bool,
    /// Recently used reactions, most recent first.
    pub recent_emoji: Vec<String>,
    /// Starred GIFs, newest first.
    pub fav_gifs: Vec<Gif>,
    /// Turn `:)` into 🙂 when sending, like Discord.
    pub emoticons: bool,
    /// Settings saved before Splash became the default lack this; `migrate` moves them to Splash once.
    #[serde(default)]
    pub splash_default: bool,
    /// Show what's new after an update.
    pub whats_new: bool,
    // voice
    /// Open every screen share by itself, with its sound; off = a card until Watch.
    pub auto_watch: bool,
    /// A sound and a "Watch" card when someone in your call starts streaming.
    pub stream_alerts: bool,
    /// Screen share presets you saved (names come from the numbers, see `ui::share`).
    pub share_presets: Vec<StreamPrefs>,
    /// Per-person volume in % (0-200; missing = 100): their voice, and their stream's sound.
    pub user_volumes: HashMap<Id, u16>,
    pub stream_volumes: HashMap<Id, u16>,
    /// People muted for you only (voice and stream).
    pub local_mutes: Vec<Id>,
    // channels
    /// Favorite channels, newest last: pinned to the top of their space.
    pub favorites: Vec<Id>,
    /// Only DMs, @mentions and favorite channels ring; the rest stay quiet (unread counts still show).
    pub only_favorites_notify: bool,
    /// Play GIFs in chat right away; off = a still until pointed at or opened.
    pub gif_autoplay: bool,
    // people
    /// Privacy (read by the server, moderation::refusal): who can start a DM, "spaces" or "nobody".
    pub dm_from: String,
    /// Who can ring you: "same" (as messages) or "nobody".
    pub calls_from: String,
    /// Send typing indicators.
    pub typing: bool,
    /// Spaces whose members can't DM or ring you (unless you share another space).
    pub dm_blocked_spaces: Vec<Id>,
    /// Chosen interface language: "tr", "en", "de", or empty = follow this device.
    pub lang: String,
    /// The language this device last showed (`i18n` keeps it current), for server-side text.
    pub ui_lang: String,
    // soundboard
    /// Hear the sounds people play in your calls.
    pub soundboard_on: bool,
    /// Their volume in %, 0-100.
    pub soundboard_volume: u16,
    /// Sound ids shown first in the soundboard (deleted ones are skipped, not pruned).
    pub soundboard_favorites: Vec<Id>,
    // overlay
    /// Show the in-game overlay (desktop app only; other devices just keep the settings).
    pub overlay: bool,
    /// Your call in the overlay: "all", "talking" (only people talking) or "off".
    pub overlay_call: String,
    /// DM and @mention toasts in the overlay.
    pub overlay_messages: bool,
    /// Corner of each box: "tl", "tr", "bl" or "br".
    pub overlay_call_corner: String,
    pub overlay_msg_corner: String,
    /// Where a box was dragged: its corner's point, as fractions of the screen. None = in its corner.
    pub overlay_call_at: Option<(f64, f64)>,
    pub overlay_msg_at: Option<(f64, f64)>,
    /// "s", "m" or "l".
    pub overlay_size: String,
    /// See-through in % (0-80).
    pub overlay_see_through: u8,
}

impl Settings {
    /// One-time: plain Dark (the old default) becomes Splash. Other picks stay. True if it changed anything.
    pub fn migrate(&mut self) -> bool {
        if self.splash_default {
            return false;
        }
        if self.theme == "dark" && self.gradient.is_empty() {
            self.gradient = "splash".into();
        }
        self.splash_default = true;
        true
    }
}

/// A GIF from the GIF picker (KLIPY).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gif {
    /// What gets sent: the full-size animated WebP.
    pub url: String,
    /// The small one for the picker.
    pub preview: String,
    pub width: u32,
    pub height: u32,
    /// KLIPY's name for it (for their share count).
    #[serde(default)]
    pub slug: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "dark".into(),
            // Splash is the default look; picking a base theme in settings clears it.
            gradient: "splash".into(),
            splash_default: true,
            accent: String::new(),
            app_icon: "classic".into(),
            compact: false,
            font_size: 16,
            group_spacing: 16,
            embeds: true,
            saturation: 100,
            reduce_motion: false,
            underline_links: false,
            notifications: true,
            // ponytail: small teams want every message; per-space levels when spaces get big.
            notify_all: true,
            sounds: true,
            message_sound: "chime".into(),
            badge: true,
            flash: true,
            muted: vec![],
            collapsed: vec![],
            show_members: true,
            recent_emoji: vec!["👍".into(), "❤️".into(), "😂".into(), "🎉".into(), "👀".into()],
            fav_gifs: vec![],
            emoticons: true,
            whats_new: true,
            // voice
            auto_watch: false,
            stream_alerts: true,
            share_presets: vec![],
            user_volumes: HashMap::new(),
            stream_volumes: HashMap::new(),
            local_mutes: vec![],
            favorites: vec![],
            only_favorites_notify: false,
            gif_autoplay: false,
            dm_from: "spaces".into(),
            calls_from: "same".into(),
            typing: true,
            dm_blocked_spaces: vec![],
            lang: String::new(),
            ui_lang: String::new(),
            // soundboard
            soundboard_on: true,
            soundboard_volume: 60,
            soundboard_favorites: vec![],
            // overlay
            overlay: false,
            overlay_call: "all".into(),
            overlay_messages: true,
            overlay_call_corner: "tl".into(),
            overlay_msg_corner: "br".into(),
            overlay_call_at: None,
            overlay_msg_at: None,
            overlay_size: "m".into(),
            overlay_see_through: 30,
        }
    }
}

/// Channel sidebar width: (default, narrowest, widest) in px.
pub const SIDEBAR_WIDTH: (u16, u16, u16) = (240, 200, 480);
/// Member list width: (default, narrowest, widest) in px.
pub const MEMBERS_WIDTH: (u16, u16, u16) = (240, 200, 420);
/// Height of the people row under a focused video in a call: (default, lowest, highest) in px.
pub const CALL_ROW_HEIGHT: (u16, u16, u16) = (144, 72, 400);

/// Per-device preferences (never synced: devices, keys and windows differ per machine).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoicePrefs {
    pub input: String,
    pub output: String,
    /// Camera `deviceId`; empty = the system default.
    pub camera: String,
    pub push_to_talk: bool,
    /// `KeyboardEvent.code`, e.g. "Backquote".
    pub ptt_key: String,
    /// Off / Standard (the browser's filter) / Strong (RNNoise): see `voice::noise_mode`.
    pub noise_suppression: bool,
    /// With `noise_suppression`: RNNoise ("Strong") instead of the browser's filter.
    pub noise_ai: bool,
    /// The browser's echo cancellation and automatic gain control on the mic. With both off and no noise
    /// suppression the mic is sent at music quality (glue.js `micMusic`).
    pub echo_cancellation: bool,
    pub auto_gain: bool,
    /// Custom keybinds (global in the desktop app).
    pub keybinds: Vec<Keybind>,
    /// Desktop: the close button hides Laklak to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Desktop: when started with the computer, stay in the tray.
    pub start_minimized: bool,
    /// Desktop: page zoom in %.
    pub zoom: u16,
    /// How screen shares go out (the Go Live window).
    pub stream: StreamPrefs,
    /// Camera quality in calls.
    pub cam: CameraQuality,
    /// Channel sidebar width in px (dragged at its right edge).
    pub sidebar_width: u16,
    /// Member list width in px (dragged at its left edge).
    pub members_width: u16,
    /// Height of the people row under a focused video in px (dragged at its top edge).
    pub call_row_height: u16,
    /// Device presets (`crate::presets`), in the user's order.
    pub presets: Vec<crate::presets::DevicePreset>,
    /// The preset in use.
    pub preset: Option<u32>,
    /// Show the preset line in the voice card.
    pub preset_chip: bool,
    /// Overall volume of the call in %, 0-100.
    pub output_volume: u16,
    /// Calls show only cameras and streams; everyone else folds into one strip.
    pub video_only: bool,
}

/// Screen share quality. `height` 0 = the screen's own size; `kbps` 0 = auto (from size and frame rate).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamPrefs {
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    /// When the network or computer can't keep up: keep motion smooth (lower the resolution) instead of keeping
    /// text sharp (lower the frame rate).
    pub motion: bool,
    /// Share the sound of the window or screen too.
    pub audio: bool,
}

impl Default for StreamPrefs {
    fn default() -> Self {
        StreamPrefs { height: 1080, fps: 30, kbps: 0, motion: false, audio: true }
    }
}

/// Camera quality. `kbps` 0 = the browser's own choice; the server's limit applies either way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraQuality {
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
}

impl Default for CameraQuality {
    fn default() -> Self {
        CameraQuality { height: 720, fps: 30, kbps: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keybind {
    /// See `ui::settings::KEYBIND_ACTIONS`.
    pub action: String,
    /// "Ctrl+Shift+KeyM" — modifiers, then a `KeyboardEvent.code`; empty until recorded.
    pub keys: String,
}

impl Default for VoicePrefs {
    fn default() -> Self {
        VoicePrefs {
            input: String::new(),
            output: String::new(),
            camera: String::new(),
            push_to_talk: false,
            ptt_key: "Backquote".into(),
            noise_suppression: true,
            noise_ai: true,
            echo_cancellation: true,
            auto_gain: true,
            keybinds: vec![],
            close_to_tray: true,
            start_minimized: false,
            zoom: 100,
            stream: StreamPrefs::default(),
            cam: CameraQuality::default(),
            sidebar_width: SIDEBAR_WIDTH.0,
            members_width: MEMBERS_WIDTH.0,
            call_row_height: CALL_ROW_HEIGHT.0,
            presets: vec![],
            preset: None,
            preset_chip: true,
            output_volume: 100,
            video_only: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Log {
    /// Sorted by id. Unsent messages have huge ids so they sort last.
    pub msgs: Vec<Message>,
    pub more_before: bool,
    /// We are looking at an older stretch (after a jump), newer messages exist.
    pub more_after: bool,
    pub loading: bool,
    pub loaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conn {
    Connecting,
    Online,
    /// Lost; retrying at the given time.
    Retrying(Millis),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Nav {
    /// `None` = Home (direct messages).
    pub space: Option<Id>,
    pub channel: Option<Id>,
}

#[derive(Clone)]
pub enum Modal {
    CreateSpace,
    /// Space, and the channel the link opens (Invite to voice).
    Invite(Id, Option<Id>),
    CreateChannel { space: Id, kind: ChannelKind, parent: Option<Id> },
    EditChannel(Id),
    SpaceSettings(Id),
    UserSettings,
    QuickSwitcher,
    Shortcuts,
    NewDm,
    Image(String),
    Pins(Id),
    Nextcloud,
    CreateThread { channel: Id, message: Option<Id> },
    Threads(Id),
    ChannelPermissions(Id),
    /// Allow DMs and calls from one space's members.
    SpacePrivacy(Id),
    /// Daily Word, played from a space (results post there) or a DM.
    WordGame(Option<Id>),
    /// Screen share quality: before sharing (then Go Live), or live while sharing.
    GoLive,
    /// A server admin gives someone a temporary password.
    ResetPassword(Id),
    /// Report a message to the server's admins.
    Report { channel: Id, message: Id },
    /// Report someone's profile photo to the server's admins.
    ReportPhoto { user: Id, photo: Id },
    /// Someone's profile photos, big, from photo `index`.
    Photos { user: Id, photos: Vec<laklak_proto::Photo>, index: usize },
    Confirm { title: String, body: String, ok: String, action: Action, focus_cancel: bool },
    /// What's new after an update; holds the version seen before this start.
    WhatsNew(String),
    /// Make or change a space badge (Manage space), maybe for one person.
    GiveBadge { space: Id, badge: Option<Id>, to: Option<Id> },
}

#[derive(Clone)]
pub struct MenuItem {
    pub label: String,
    pub danger: bool,
    /// A status dot in front of the label (a `status_class`).
    pub dot: Option<&'static str>,
    pub action: Action,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, f: impl Fn() + Send + Sync + 'static) -> Self {
        MenuItem { label: label.into(), danger: false, dot: None, action: Arc::new(f) }
    }
    pub fn dot(mut self, status_class: &'static str) -> Self {
        self.dot = Some(status_class);
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

#[derive(Clone)]
pub struct Menu {
    pub x: i32,
    pub y: i32,
    /// `None` entries draw a separator.
    pub items: Vec<Option<MenuItem>>,
    /// The person this menu is about, for the call controls above the items.
    pub head: Option<Id>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Popout {
    pub user: Id,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone)]
pub struct Toast {
    pub id: u32,
    pub text: String,
    pub error: bool,
    /// A button in the toast, e.g. "Undo".
    pub button: Option<(String, Action)>,
}

/// Your own side of a call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub channel: Option<Id>,
    pub connecting: bool,
    pub muted: bool,
    pub deafened: bool,
    pub video: bool,
    pub screen: bool,
    /// Users currently speaking (yourself included).
    pub speaking: HashSet<Id>,
    /// Push-to-talk key held.
    pub ptt_down: bool,
    /// Tile shown large ("<user>:<kind>").
    pub focus: Option<String>,
    /// Quality picked per received camera or screen ("<user>:<kind>" -> "h" / "m" / "l"); not here = Auto.
    pub layers: HashMap<String, String>,
    /// Remote screen shares you are watching (the server sends nothing until you do).
    pub watched: HashSet<Id>,
    /// Tile ("<user>:<kind>") playing in a floating picture-in-picture window.
    pub popped: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub me: RwSignal<Option<User>>,
    pub my_status: RwSignal<Status>,
    pub info: RwSignal<Option<ServerInfo>>,
    pub nextcloud_session: RwSignal<bool>,
    /// Your e-mail for password resets (from `Ready`; only you see it).
    pub email: RwSignal<Option<String>>,
    /// Your account has two-factor sign-in on (from `Ready`).
    pub totp: RwSignal<bool>,
    /// People you blocked: their messages show folded.
    pub blocked: RwSignal<HashSet<Id>>,
    /// DMs the server refused to open for you (DM channel -> the server's line, e.g. "X isn't taking messages.").
    pub dm_closed: RwSignal<HashMap<Id, String>>,
    /// Server admins: reports waiting for a look.
    pub open_reports: RwSignal<u32>,
    pub users: RwSignal<HashMap<Id, User>>,
    pub presence: RwSignal<HashMap<Id, Status>>,
    pub spaces: RwSignal<Vec<Space>>,
    pub dms: RwSignal<Vec<Channel>>,
    pub read: RwSignal<HashMap<Id, ReadState>>,
    pub logs: RwSignal<HashMap<Id, Log>>,
    pub failed: RwSignal<HashSet<String>>,
    pub voice: RwSignal<HashMap<Id, VoiceState>>,
    pub typing: RwSignal<HashMap<Id, Vec<(Id, Millis)>>>,
    pub settings: RwSignal<Settings>,
    pub prefs: RwSignal<VoicePrefs>,
    pub conn: RwSignal<Conn>,
    pub ready: RwSignal<bool>,
    pub nav: RwSignal<Nav>,
    pub modal: RwSignal<Option<Modal>>,
    /// Open chat on a voice channel's row: open that channel's chat beside the call (taken by the channel's view).
    pub voice_chat: RwSignal<Option<Id>>,
    pub menu: RwSignal<Option<Menu>>,
    pub popout: RwSignal<Option<Popout>>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub reply_to: RwSignal<Option<Id>>,
    pub editing: RwSignal<Option<Id>>,
    /// Message to scroll to and flash.
    pub highlight: RwSignal<Option<Id>>,
    pub drafts: RwSignal<HashMap<Id, String>>,
    pub call: RwSignal<Call>,
    /// Incoming DM call waiting for an answer: (channel, caller).
    pub ringing: RwSignal<Option<(Id, Id)>>,
    pub shift: RwSignal<bool>,
    pub search: RwSignal<Option<(String, SearchResult)>>,
    pub focused: RwSignal<bool>,
    /// Thread open in the side panel.
    pub thread: RwSignal<Option<Id>>,
    /// Narrow screen (phone): one column at a time.
    pub mobile: RwSignal<bool>,
    /// Which column a phone shows.
    pub pane: RwSignal<Pane>,
    /// A newer Laklak (desktop app, Android): its version, and on Android the APK to download.
    pub update: RwSignal<Option<(String, Option<String>)>>,
    /// Someone's full profile, open in the main area instead of the channel.
    pub profile: RwSignal<Option<Id>>,
    /// Bumped when a profile changed here (saved, a badge given), so an open one reloads.
    pub profile_rev: RwSignal<u32>,
    /// Open your own profile in Edit profile, on this tab (and, for "space", this space).
    pub profile_edit: RwSignal<Option<(&'static str, Option<Id>)>>,
    /// "Who plays…?" on a space's member list: the game picked and who plays it.
    pub who_plays: RwSignal<Option<WhoPlays>>,
    /// Games on members' profiles and who's looking for a group, per space.
    pub space_games: RwSignal<HashMap<Id, laklak_proto::profile::SpaceGames>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WhoPlays {
    pub space: Id,
    pub game: laklak_proto::profile::SpaceGame,
    pub players: Vec<laklak_proto::profile::GamePlayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// Spaces and channel list.
    Nav,
    Chat,
    Members,
}

/// Phones show one column; anything narrower than this counts as a phone.
pub const MOBILE_MAX_WIDTH: f64 = 760.0;

pub fn window_is_narrow() -> bool {
    util::window().inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1200.0) < MOBILE_MAX_WIDTH
}

/// On a phone every screen you open (chat, thread, members, search) is a history entry, so Android's back
/// button and the in-app back arrow close them one at a time.
pub fn push_layer() {
    if store().mobile.get_untracked() {
        if let Ok(h) = util::window().history() {
            let _ = h.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", None);
        }
    }
}

/// The in-app back arrow (phones).
pub fn go_back() {
    if let Ok(h) = util::window().history() {
        let _ = h.back();
    }
}

/// Undo the top-most phone layer (called on `popstate`).
pub fn pop_layer() {
    let s = store();
    if !s.mobile.get_untracked() {
        return;
    }
    if s.profile.get_untracked().is_some() {
        s.profile.set(None);
    } else if s.thread.get_untracked().is_some() {
        s.thread.set(None);
    } else if s.pane.get_untracked() == Pane::Members {
        s.pane.set(Pane::Chat);
    } else if s.search.with_untracked(|r| r.is_some()) {
        s.search.set(None);
    } else if s.pane.get_untracked() == Pane::Chat {
        s.pane.set(Pane::Nav);
    }
}

static STORE: OnceLock<Store> = OnceLock::new();

pub fn store() -> Store {
    *STORE.get().expect("store initialised")
}

impl Store {
    pub fn init() -> Store {
        let prefs = util::storage_get("laklak.voice").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut settings: Settings = util::storage_get("laklak.settings").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        settings.migrate();
        let s = Store {
            me: RwSignal::new(None),
            my_status: RwSignal::new(Status::Online),
            info: RwSignal::new(None),
            nextcloud_session: RwSignal::new(false),
            email: RwSignal::new(None),
            totp: RwSignal::new(false),
            blocked: RwSignal::new(HashSet::new()),
            dm_closed: RwSignal::new(HashMap::new()),
            open_reports: RwSignal::new(0),
            users: RwSignal::new(HashMap::new()),
            presence: RwSignal::new(HashMap::new()),
            spaces: RwSignal::new(vec![]),
            dms: RwSignal::new(vec![]),
            read: RwSignal::new(HashMap::new()),
            logs: RwSignal::new(HashMap::new()),
            failed: RwSignal::new(HashSet::new()),
            voice: RwSignal::new(HashMap::new()),
            typing: RwSignal::new(HashMap::new()),
            settings: RwSignal::new(settings),
            prefs: RwSignal::new(prefs),
            conn: RwSignal::new(Conn::Connecting),
            ready: RwSignal::new(false),
            nav: RwSignal::new(Nav::default()),
            modal: RwSignal::new(None),
            voice_chat: RwSignal::new(None),
            menu: RwSignal::new(None),
            popout: RwSignal::new(None),
            toasts: RwSignal::new(vec![]),
            reply_to: RwSignal::new(None),
            editing: RwSignal::new(None),
            highlight: RwSignal::new(None),
            drafts: RwSignal::new(HashMap::new()),
            call: RwSignal::new(Call::default()),
            ringing: RwSignal::new(None),
            shift: RwSignal::new(false),
            search: RwSignal::new(None),
            focused: RwSignal::new(true),
            thread: RwSignal::new(None),
            mobile: RwSignal::new(window_is_narrow()),
            pane: RwSignal::new(Pane::Nav),
            update: RwSignal::new(None),
            profile: RwSignal::new(None),
            profile_rev: RwSignal::new(0),
            profile_edit: RwSignal::new(None),
            who_plays: RwSignal::new(None),
            space_games: RwSignal::new(HashMap::new()),
        };
        let _ = STORE.set(s);
        s
    }

    // ------------------------------------------------------------ lookups (reactive)

    pub fn me_id(&self) -> Id {
        self.me.with(|m| m.as_ref().map(|u| u.id).unwrap_or(0))
    }

    pub fn user(&self, id: Id) -> Option<User> {
        self.users.with(|u| u.get(&id).cloned())
    }

    pub fn space(&self, id: Id) -> Option<Space> {
        self.spaces.with(|s| s.iter().find(|s| s.id == id).cloned())
    }

    pub fn channel(&self, id: Id) -> Option<Channel> {
        self.spaces
            .with(|s| s.iter().flat_map(|s| s.channels.iter()).find(|c| c.id == id).cloned())
            .or_else(|| self.dms.with(|d| d.iter().find(|c| c.id == id).cloned()))
    }

    /// The server's line for a DM it won't open for you, while nobody has written in it yet.
    pub fn dm_closed_line(&self, channel: Id) -> Option<String> {
        self.dm_closed.with(|m| m.get(&channel).cloned()).filter(|_| self.channel(channel).is_some_and(|c| c.last_message_id.is_none()))
    }

    pub fn member(&self, space: Id, user: Id) -> Option<Member> {
        self.spaces.with(|s| {
            s.iter().find(|s| s.id == space).and_then(|s| s.members.iter().find(|m| m.user_id == user).cloned())
        })
    }

    /// What I may do in a space; `None` is a DM, where everyone may chat, pin and call.
    pub fn perms(&self, space: Option<Id>) -> u64 {
        let me = self.me_id();
        match space {
            Some(sp) => self.spaces.with(|v| v.iter().find(|x| x.id == sp).map_or(0, |x| x.permissions(me))),
            // Like the server: DM members chat, share, react, ping the group and call.
            None => perm::SEND_MESSAGES | perm::ATTACH_FILES | perm::ADD_REACTIONS | perm::MENTION_EVERYONE | perm::CONNECT,
        }
    }

    /// What I may do in one channel: my space permissions with its overrides (and its category's) applied.
    pub fn chan_perms(&self, channel: Id) -> u64 {
        let Some(c) = self.channel(channel) else { return 0 };
        let me = self.me_id();
        match c.space_id {
            Some(sp) => self.spaces.with(|v| v.iter().find(|x| x.id == sp).map_or(0, |x| x.channel_permissions(me, &c))),
            None => self.perms(None) | perm::VIEW_CHANNEL,
        }
    }

    pub fn can_in(&self, channel: Id, p: u64) -> bool {
        self.chan_perms(channel) & p == p
    }

    /// Pinning in a channel: anyone in a DM, Manage messages in a space.
    pub fn can_pin_in(&self, channel: Id) -> bool {
        self.channel(channel).is_some_and(|c| c.space_id.is_none()) || self.can_in(channel, perm::MANAGE_MESSAGES)
    }

    /// Hidden from @everyone (a private channel, or one in a private category).
    pub fn is_private(&self, channel: Id) -> bool {
        let Some(c) = self.channel(channel) else { return false };
        let Some(sp) = c.space_id else { return false };
        self.spaces.with(|v| v.iter().find(|x| x.id == sp).is_some_and(|x| x.is_private(&c)))
    }

    pub fn can(&self, space: Option<Id>, p: u64) -> bool {
        self.perms(space) & p == p
    }

    /// Position of `user`'s highest role in the space (owner: `i64::MAX`).
    pub fn rank(&self, space: Id, user: Id) -> i64 {
        self.spaces.with(|v| v.iter().find(|x| x.id == space).map_or(-1, |x| x.rank(user)))
    }

    /// I may act on `user` (kick, ban, nickname): they're below my highest role.
    pub fn outranks(&self, space: Id, user: Id) -> bool {
        self.rank(space, self.me_id()) > self.rank(space, user)
    }

    /// The colour of `user`'s highest coloured role there.
    pub fn role_color(&self, space: Option<Id>, user: Id) -> Option<String> {
        let sp = space?;
        self.spaces.with(|v| v.iter().find(|x| x.id == sp).and_then(|x| x.color_of(user).map(str::to_string)))
    }

    /// Nickname in the space, else display name.
    pub fn name(&self, user: Id, space: Option<Id>) -> String {
        if let Some(n) = space.and_then(|s| self.member(s, user)).and_then(|m| m.nickname) {
            return n;
        }
        self.user(user).map(|u| u.display_name).unwrap_or_else(|| crate::i18n::text("store.unknown_user", &[]))
    }

    /// Their status line in the space, else their own.
    pub fn status_text(&self, user: Id, space: Option<Id>) -> Option<String> {
        space
            .and_then(|s| self.member(s, user))
            .and_then(|m| m.custom_status)
            .or_else(|| self.user(user).and_then(|u| u.custom_status))
    }

    /// Their picture in the space, else their own.
    pub fn avatar(&self, user: Id, space: Option<Id>) -> Option<String> {
        space.and_then(|s| self.member(s, user)).and_then(|m| m.avatar).or_else(|| self.user(user).and_then(|u| u.avatar))
    }

    pub fn status(&self, user: Id) -> Status {
        if user == self.me_id() {
            let s = self.my_status.get();
            return if s == Status::Invisible { Status::Offline } else { s };
        }
        self.presence.with(|p| p.get(&user).copied().unwrap_or(Status::Offline))
    }

    /// Name shown for a channel: `general`, or the other people in a DM.
    pub fn channel_title(&self, c: &Channel) -> String {
        if c.kind.is_dm() {
            let me = self.me_id();
            let names: Vec<String> =
                c.recipients.iter().filter(|&&u| u != me).map(|&u| self.name(u, None)).collect();
            if !c.name.is_empty() && c.kind == ChannelKind::GroupDm {
                return c.name.clone();
            }
            if names.is_empty() { self.name(me, None) } else { names.join(", ") }
        } else {
            c.name.clone()
        }
    }

    /// Active threads of a channel, most recently active first.
    pub fn threads_of(&self, parent: Id) -> Vec<Channel> {
        let mut v: Vec<Channel> = self.spaces.with(|s| {
            s.iter()
                .flat_map(|s| s.channels.iter())
                .filter(|c| c.kind == ChannelKind::Thread && c.parent_id == Some(parent) && !c.thread.as_ref().is_some_and(|t| t.archived))
                .cloned()
                .collect()
        });
        v.sort_by_key(|c| std::cmp::Reverse(c.last_message_id.unwrap_or(c.id)));
        v
    }

    pub fn dm_partner(&self, c: &Channel) -> Option<Id> {
        let me = self.me_id();
        (c.kind == ChannelKind::Dm).then(|| c.recipients.iter().copied().find(|&u| u != me).unwrap_or(me))
    }

    pub fn muted(&self, id: Id) -> bool {
        self.settings.with(|s| s.muted.contains(&id))
    }

    pub fn unread(&self, c: &Channel) -> bool {
        let Some(last) = c.last_message_id else { return false };
        self.read.with(|r| r.get(&c.id).map(|r| r.last_read_id).unwrap_or(0)) < last
    }

    pub fn mentions(&self, channel: Id) -> u32 {
        self.read.with(|r| r.get(&channel).map(|r| r.mention_count).unwrap_or(0))
    }

    /// (has unread, mention count) for a whole space, skipping muted channels.
    pub fn space_badge(&self, space: Id) -> (bool, u32) {
        let Some(sp) = self.space(space) else { return (false, 0) };
        let space_muted = self.muted(space);
        let mut unread = false;
        let mut mentions = 0;
        for c in sp.channels.iter().filter(|c| c.kind.has_messages()) {
            if self.muted(c.id) {
                continue;
            }
            mentions += self.mentions(c.id);
            unread |= !space_muted && self.unread(c);
        }
        (unread, mentions)
    }

    /// DMs with unread messages, newest first (shown under the Home button).
    pub fn unread_dms(&self) -> Vec<(Channel, u32)> {
        let mut v: Vec<(Channel, u32)> = self
            .dms
            .get()
            .into_iter()
            .filter(|c| !self.muted(c.id) && self.unread(c))
            .map(|c| {
                let n = self.mentions(c.id).max(1);
                (c, n)
            })
            .collect();
        v.sort_by_key(|(c, _)| std::cmp::Reverse(c.last_message_id));
        v
    }

    /// (anything unread, mentions + unread DMs) across everything — the taskbar / tray badge.
    pub fn totals(&self) -> (bool, u32) {
        let dms = self.unread_dms();
        let mut unread = !dms.is_empty();
        let mut n: u32 = dms.iter().map(|(_, n)| n).sum();
        for sp in self.spaces.with(|s| s.iter().map(|s| s.id).collect::<Vec<_>>()) {
            let (u, m) = self.space_badge(sp);
            unread |= u;
            n += m;
        }
        (unread, n)
    }

    pub fn typing_in(&self, channel: Id) -> Vec<Id> {
        let me = self.me_id();
        self.typing.with(|t| t.get(&channel).map(|v| v.iter().map(|(u, _)| *u).filter(|&u| u != me).collect()).unwrap_or_default())
    }

    pub fn voice_in(&self, channel: Id) -> Vec<VoiceState> {
        let mut v: Vec<VoiceState> = self.voice.with(|m| m.values().filter(|s| s.channel_id == channel).cloned().collect());
        let space = self.channel(channel).and_then(|c| c.space_id);
        v.sort_by_cached_key(|s| (util::name_key(&self.name(s.user_id, space)), s.user_id));
        v
    }

    pub fn log(&self, channel: Id) -> Log {
        self.logs.with(|l| l.get(&channel).cloned().unwrap_or_default())
    }

    pub fn message(&self, channel: Id, id: Id) -> Option<Message> {
        self.logs.with(|l| l.get(&channel).and_then(|l| l.msgs.iter().find(|m| m.id == id).cloned()))
    }

    // ------------------------------------------------------------ small UI helpers

    pub fn toast(&self, text: impl Into<String>, error: bool) {
        self.push_toast(Toast { id: 0, text: text.into(), error, button: None });
    }

    /// A toast with a button (which also closes it).
    pub fn toast_with(&self, text: impl Into<String>, error: bool, button: impl Into<String>, f: impl Fn() + Send + Sync + 'static) {
        self.push_toast(Toast { id: 0, text: text.into(), error, button: Some((button.into(), Arc::new(f))) });
    }

    fn push_toast(&self, mut toast: Toast) {
        let id = (js_sys::Math::random() * 1e9) as u32;
        let has_button = toast.button.is_some();
        toast.id = id;
        self.toasts.update(|t| t.push(toast));
        let toasts = self.toasts;
        set_timeout(move || toasts.update(|t| t.retain(|x| x.id != id)), std::time::Duration::from_millis(if has_button { 6000 } else { 4500 }));
    }

    pub fn error(&self, e: api::Error) {
        self.toast(e.message, true);
    }

    pub fn confirm(&self, title: &str, body: &str, ok: &str, f: impl Fn() + Send + Sync + 'static) {
        self.confirm_with(title, body, ok, false, f);
    }

    /// Like `confirm`, with Cancel focused so a second Enter backs out.
    pub fn confirm_risky(&self, title: &str, body: &str, ok: &str, f: impl Fn() + Send + Sync + 'static) {
        self.confirm_with(title, body, ok, true, f);
    }

    fn confirm_with(&self, title: &str, body: &str, ok: &str, focus_cancel: bool, f: impl Fn() + Send + Sync + 'static) {
        self.modal.set(Some(Modal::Confirm {
            title: title.into(),
            body: body.into(),
            ok: ok.into(),
            action: Arc::new(f),
            focus_cancel,
        }));
    }

    pub fn open_menu(&self, ev: &web_sys::MouseEvent, items: Vec<Option<MenuItem>>) {
        ev.prevent_default();
        ev.stop_propagation();
        self.popout.set(None);
        self.menu.set(Some(Menu { x: ev.client_x(), y: ev.client_y(), items, head: None }));
    }

    pub fn open_profile(&self, ev: &web_sys::MouseEvent, user: Id) {
        ev.stop_propagation();
        self.menu.set(None);
        self.popout.set(Some(Popout { user, x: ev.client_x(), y: ev.client_y() }));
    }

    /// Saves go one at a time, always with the newest settings: two quick changes sent side by side could reach
    /// the server in the wrong order and the older one would win (or its echo would undo the newer one here).
    pub fn save_settings(&self) {
        util::storage_set("laklak.settings", &serde_json::to_string(&self.settings.get_untracked()).unwrap_or_default());
        let (saving, _) = SAVING.get();
        SAVING.set((true, saving));
        if saving {
            return;
        }
        let settings = self.settings;
        spawn_local(async move {
            loop {
                let json = serde_json::to_value(settings.get_untracked()).unwrap_or_default();
                let _: Result<(), _> = api::call("PUT", "/api/me/settings", &json).await;
                if !SAVING.get().1 {
                    break;
                }
                SAVING.set((true, false));
            }
            SAVING.set((false, false));
        });
    }

    pub fn update_settings(&self, f: impl FnOnce(&mut Settings)) {
        self.settings.update(f);
        self.save_settings();
    }

    pub fn save_prefs(&self) {
        util::storage_set("laklak.voice", &serde_json::to_string(&self.prefs.get_untracked()).unwrap_or_default());
    }
}

thread_local! {
    /// (a settings save is under way, settings changed again since it started)
    static SAVING: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// Back/forward stacks of visited places.
#[derive(Default)]
pub struct NavHistory {
    back: Vec<Nav>,
    fwd: Vec<Nav>,
}

impl NavHistory {
    pub fn visit(&mut self, from: Nav, to: Nav) {
        if from == to {
            return;
        }
        self.back.push(from);
        self.fwd.clear();
        // ponytail: 50 steps, in memory
        if self.back.len() > 50 {
            self.back.remove(0);
        }
    }

    fn step(from: &mut Vec<Nav>, to: &mut Vec<Nav>, current: Nav, valid: impl Fn(&Nav) -> bool) -> Option<Nav> {
        while let Some(n) = from.pop() {
            if valid(&n) {
                to.push(current);
                return Some(n);
            }
        }
        None
    }

    pub fn back(&mut self, current: Nav, valid: impl Fn(&Nav) -> bool) -> Option<Nav> {
        Self::step(&mut self.back, &mut self.fwd, current, valid)
    }

    pub fn forward(&mut self, current: Nav, valid: impl Fn(&Nav) -> bool) -> Option<Nav> {
        Self::step(&mut self.fwd, &mut self.back, current, valid)
    }
}

thread_local! {
    static HISTORY: std::cell::RefCell<NavHistory> = std::cell::RefCell::new(NavHistory::default());
    static REPLAYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn set_nav(nav: Nav) {
    let s = store();
    // Desktop: a profile fills the main area until you go somewhere else (phones close it with Back).
    if !s.mobile.get_untracked() && s.profile.get_untracked().is_some() {
        s.profile.set(None);
    }
    if !REPLAYING.get() {
        HISTORY.with(|h| h.borrow_mut().visit(s.nav.get_untracked(), nav));
    }
    s.nav.set(nav);
}

/// Mouse back / forward: the previous (or next) visited place that still exists.
pub fn nav_step(forward: bool) {
    let s = store();
    let cur = s.nav.get_untracked();
    let valid = |n: &Nav| match n.channel {
        Some(c) => s.channel(c).is_some(),
        None => n.space.is_none() || s.space(n.space.unwrap()).is_some(),
    };
    let target = HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        if forward { h.forward(cur, valid) } else { h.back(cur, valid) }
    });
    let Some(t) = target else { return };
    REPLAYING.set(true);
    match t.channel {
        Some(c) => open_channel(c),
        None => open_space(t.space),
    }
    REPLAYING.set(false);
}

// ---------------------------------------------------------------- navigation

pub fn open_space(space: Option<Id>) {
    let s = store();
    let key = format!("laklak.last.{}", space.unwrap_or(0));
    let remembered = util::storage_get(&key).and_then(|v| v.parse::<Id>().ok());
    let channel = match space {
        Some(sp) => {
            let chans = s.space(sp).map(|s| s.channels).unwrap_or_default();
            remembered
                .filter(|id| chans.iter().any(|c| c.id == *id && c.kind == ChannelKind::Text))
                // ponytail: "first visit" = nothing remembered on this device; an old member on a new device sees Rules once.
                .or_else(|| first_text_channel(&chans, Some(ChannelType::Rules)))
                .or_else(|| first_text_channel(&chans, None))
        }
        None => remembered.filter(|id| s.dms.with_untracked(|d| d.iter().any(|c| c.id == *id))),
    };
    set_nav(Nav { space, channel });
    if let Some(c) = channel {
        load_channel(c);
    }
}

/// First text channel in list order (never a bot trap); `ty` limits it to one channel type.
pub fn first_text_channel(chans: &[Channel], ty: Option<ChannelType>) -> Option<Id> {
    let mut v: Vec<&Channel> = chans.iter().filter(|c| c.kind == ChannelKind::Text && !c.bot_trap && ty.is_none_or(|t| c.channel_type == t)).collect();
    v.sort_by_key(|c| (chans.iter().find(|p| Some(p.id) == c.parent_id).map(|p| p.position).unwrap_or(-1), c.position));
    v.first().map(|c| c.id)
}

pub fn open_channel(channel: Id) {
    let s = store();
    let Some(c) = s.channel(channel) else { return };
    // Unlock a refused DM's composer; the next send asks the server again.
    s.dm_closed.update(|m| {
        m.remove(&channel);
    });
    // A thread opens in the side panel next to its channel.
    if c.kind == ChannelKind::Thread {
        if let Some(parent) = c.parent_id {
            if s.nav.get_untracked().channel != Some(parent) {
                open_channel(parent);
            }
            s.search.set(None);
            // From a phone's channel list: chat underneath, thread on top (back closes them in turn).
            if s.mobile.get_untracked() && s.pane.get_untracked() == Pane::Nav {
                push_layer();
                s.pane.set(Pane::Chat);
            }
            if s.thread.get_untracked() != Some(channel) {
                push_layer();
            }
            s.thread.set(Some(channel));
            load_channel(channel);
            return;
        }
    }
    s.thread.set(None);
    if s.mobile.get_untracked() && s.pane.get_untracked() == Pane::Nav {
        push_layer();
        s.pane.set(Pane::Chat);
    }
    set_nav(Nav { space: c.space_id, channel: Some(channel) });
    s.reply_to.set(None);
    s.editing.set(None);
    s.search.set(None);
    util::storage_set(&format!("laklak.last.{}", c.space_id.unwrap_or(0)), &channel.to_string());
    load_channel(channel);
}

/// Open (or create) the DM with someone.
pub fn open_dm(user: Id) {
    let s = store();
    let existing = s.dms.with_untracked(|d| {
        d.iter().find(|c| c.kind == ChannelKind::Dm && c.recipients.contains(&user) && (user != s.me_id() || c.recipients.len() == 1 || c.recipients.iter().all(|&r| r == user))).map(|c| c.id)
    });
    if let Some(id) = existing {
        s.popout.set(None);
        open_channel(id);
        return;
    }
    spawn_local(async move {
        match api::call::<_, Channel>("POST", "/api/dms", &CreateDm { recipients: vec![user] }).await {
            Ok(c) => {
                let id = c.id;
                upsert_dm(c);
                s.popout.set(None);
                open_channel(id);
            }
            Err(e) => s.error(e),
        }
    });
}

fn upsert_dm(c: Channel) {
    store().dms.update(|d| match d.iter_mut().find(|x| x.id == c.id) {
        Some(x) => *x = c,
        None => d.push(c),
    });
}

// ---------------------------------------------------------------- messages

const PAGE: usize = 50;

/// Make sure the newest messages of a channel are loaded.
pub fn load_channel(channel: Id) {
    let s = store();
    let log = s.logs.with_untracked(|l| l.get(&channel).cloned());
    if log.as_ref().is_some_and(|l| l.loaded || l.loading) {
        return;
    }
    fetch_latest(channel);
}

/// (Re)load the newest page and merge it in (also used after reconnecting).
pub fn fetch_latest(channel: Id) {
    let s = store();
    s.logs.update(|l| l.entry(channel).or_default().loading = true);
    spawn_local(async move {
        let r: Result<Vec<Message>, _> = api::get(&format!("/api/channels/{channel}/messages?limit={PAGE}")).await;
        s.logs.update(|l| {
            let log = l.entry(channel).or_default();
            log.loading = false;
            match r {
                Ok(msgs) => {
                    let full = msgs.len() >= PAGE;
                    if log.more_after || !log.loaded {
                        // Fresh start (or we were viewing an old window): replace, keep unsent ones.
                        let unsent: Vec<Message> = log.msgs.drain(..).filter(|m| m.id >= PENDING_BASE).collect();
                        log.msgs = msgs;
                        log.msgs.extend(unsent);
                        log.more_before = full;
                    } else {
                        merge(&mut log.msgs, msgs);
                    }
                    log.more_after = false;
                    log.loaded = true;
                }
                Err(_) => {}
            }
        });
    });
}

fn merge(into: &mut Vec<Message>, new: Vec<Message>) {
    for m in new {
        if let Some(n) = &m.nonce {
            into.retain(|x| !(x.id >= PENDING_BASE && x.nonce.as_ref() == Some(n)));
        }
        match into.binary_search_by_key(&m.id, |x| x.id) {
            Ok(i) => {
                // An older copy (the reply to your own send, say) can arrive after the previews did: keep them.
                let old = std::mem::replace(&mut into[i], m);
                let new = &mut into[i];
                if new.embeds.is_empty() && new.content == old.content && new.edited_at == old.edited_at {
                    new.embeds = old.embeds;
                }
            }
            Err(i) => into.insert(i, m),
        }
    }
}

pub fn load_older(channel: Id) {
    let s = store();
    let (busy, oldest) = s.logs.with_untracked(|l| {
        let log = l.get(&channel);
        (
            log.is_none_or(|l| l.loading || !l.more_before),
            log.and_then(|l| l.msgs.first().map(|m| m.id)),
        )
    });
    let Some(oldest) = oldest else { return };
    if busy {
        return;
    }
    s.logs.update(|l| l.entry(channel).or_default().loading = true);
    spawn_local(async move {
        let r: Result<Vec<Message>, _> = api::get(&format!("/api/channels/{channel}/messages?before={oldest}&limit={PAGE}")).await;
        s.logs.update(|l| {
            let log = l.entry(channel).or_default();
            log.loading = false;
            if let Ok(msgs) = r {
                log.more_before = msgs.len() >= PAGE;
                merge(&mut log.msgs, msgs);
            }
        });
    });
}

pub fn load_newer(channel: Id) {
    let s = store();
    let (busy, newest) = s.logs.with_untracked(|l| {
        let log = l.get(&channel);
        (
            log.is_none_or(|l| l.loading || !l.more_after),
            log.and_then(|l| l.msgs.iter().rev().find(|m| m.id < PENDING_BASE).map(|m| m.id)),
        )
    });
    let Some(newest) = newest else { return };
    if busy {
        return;
    }
    s.logs.update(|l| l.entry(channel).or_default().loading = true);
    spawn_local(async move {
        let r: Result<Vec<Message>, _> = api::get(&format!("/api/channels/{channel}/messages?after={newest}&limit={PAGE}")).await;
        s.logs.update(|l| {
            let log = l.entry(channel).or_default();
            log.loading = false;
            if let Ok(msgs) = r {
                log.more_after = msgs.len() >= PAGE;
                merge(&mut log.msgs, msgs);
            }
        });
    });
}

/// Scroll to a message, loading the stretch around it if needed.
pub fn jump_to(channel: Id, message: Id) {
    let s = store();
    if s.nav.get_untracked().channel != Some(channel) {
        open_channel(channel);
    }
    if s.message(channel, message).is_some() {
        s.highlight.set(Some(message));
        return;
    }
    s.logs.update(|l| l.entry(channel).or_default().loading = true);
    spawn_local(async move {
        let r: Result<Vec<Message>, _> =
            api::get(&format!("/api/channels/{channel}/messages?around={message}&limit={PAGE}")).await;
        s.logs.update(|l| {
            let log = l.entry(channel).or_default();
            log.loading = false;
            if let Ok(msgs) = r {
                log.more_before = true;
                log.more_after = msgs.last().map(|m| m.id) < s.channel(channel).and_then(|c| c.last_message_id);
                log.msgs = msgs;
                log.loaded = true;
            }
        });
        s.highlight.set(Some(message));
    });
}

/// Ids at or above this belong to messages not yet confirmed by the server.
pub const PENDING_BASE: Id = 1 << 52;

pub fn send_message(channel: Id, content: String, attachments: Vec<Attachment>, silent: bool, reply_ping: bool) {
    let s = store();
    let content = outgoing(&content);
    if content.is_empty() && attachments.is_empty() {
        return;
    }
    let reply_to = s.reply_to.get_untracked().filter(|r| s.message(channel, *r).is_some());
    if reply_to.is_some() {
        s.reply_to.set(None);
    }
    let nonce = util::nonce();
    let me = s.me_id();
    let pending = Message {
        id: PENDING_BASE + util::now(),
        channel_id: channel,
        author_id: me,
        kind: MessageKind::Default,
        content: content.clone(),
        created_at: util::now(),
        edited_at: None,
        reply: reply_to.and_then(|r| s.message(channel, r)).map(|m| ReplyPreview {
            id: m.id,
            author_id: m.author_id,
            content: m.content.chars().take(200).collect(),
            has_attachments: !m.attachments.is_empty(),
            deleted: false,
        }),
        attachments: attachments.clone(),
        reactions: vec![],
        mentions: parse_user_mentions(&content),
        mention_everyone: false,
        pinned: false,
        nonce: Some(nonce.clone()),
        thread: None,
        embeds: vec![],
    };
    s.logs.update(|l| l.entry(channel).or_default().msgs.push(pending));
    let body = SendMessage {
        content,
        reply_to,
        attachments: attachments.iter().map(|a| a.id).collect(),
        nonce: Some(nonce),
        silent,
        reply_ping: reply_ping && reply_to.is_some(),
    };
    post_message(channel, body);
}

fn post_message(channel: Id, body: SendMessage) {
    let s = store();
    let nonce = body.nonce.clone().unwrap_or_default();
    s.failed.update(|f| {
        f.remove(&nonce);
    });
    spawn_local(async move {
        // Retry transient failures; the nonce makes retries safe.
        let mut delay = 500;
        for attempt in 0..4 {
            match api::call::<_, Message>("POST", &format!("/api/channels/{channel}/messages"), &body).await {
                Ok(m) => {
                    on_message(m, false);
                    return;
                }
                Err(e) if e.status == 0 && attempt < 3 => {
                    gloo_timers::future::TimeoutFuture::new(delay).await;
                    delay *= 3;
                }
                Err(e) => {
                    s.failed.update(|f| {
                        f.insert(nonce.clone());
                    });
                    if e.code.as_deref() == Some("dm_closed") {
                        s.dm_closed.update(|m| {
                            m.insert(channel, e.message.clone());
                        });
                    }
                    if e.status != 0 {
                        s.error(e);
                    }
                    return;
                }
            }
        }
    });
}

/// Try sending a failed message again.
pub fn retry(channel: Id, nonce: String) {
    let s = store();
    let Some(m) = s.logs.with_untracked(|l| {
        l.get(&channel).and_then(|l| l.msgs.iter().find(|m| m.nonce.as_ref() == Some(&nonce)).cloned())
    }) else {
        return;
    };
    post_message(
        channel,
        SendMessage {
            content: m.content,
            reply_to: m.reply.map(|r| r.id),
            attachments: m.attachments.iter().map(|a| a.id).collect(),
            nonce: Some(nonce),
            silent: false,
            reply_ping: false,
        },
    );
}

pub fn discard_failed(channel: Id, nonce: String) {
    store().logs.update(|l| {
        if let Some(log) = l.get_mut(&channel) {
            log.msgs.retain(|m| m.nonce.as_ref() != Some(&nonce) || m.id < PENDING_BASE);
        }
    });
}

/// What the composer's text becomes when sent: `:shortcodes:` and (unless turned off) `:)` as emoji.
fn outgoing(content: &str) -> String {
    let content = util::expand_shortcodes(content.trim());
    if store().settings.with_untracked(|st| st.emoticons) { util::emoticons(&content) } else { content }
}

pub fn edit_message(channel: Id, id: Id, content: String) {
    let s = store();
    let content = outgoing(&content);
    s.editing.set(None);
    if s.message(channel, id).is_some_and(|m| m.content == content) {
        return;
    }
    s.logs.update(|l| {
        if let Some(m) = l.get_mut(&channel).and_then(|l| l.msgs.iter_mut().find(|m| m.id == id)) {
            m.content = content.clone();
            m.edited_at = Some(util::now());
        }
    });
    spawn_local(async move {
        if let Err(e) =
            api::call::<_, Message>("PATCH", &format!("/api/channels/{channel}/messages/{id}"), &EditMessage { content }).await
        {
            s.error(e);
            fetch_latest(channel);
        }
    });
}

pub fn delete_message(channel: Id, id: Id) {
    let s = store();
    remove_message(channel, id);
    spawn_local(async move {
        if let Err(e) = api::act("DELETE", &format!("/api/channels/{channel}/messages/{id}")).await {
            s.error(e);
            fetch_latest(channel);
        }
    });
}

/// Ask first, unless Shift is held (Discord's shortcut).
pub fn delete_with_confirm(channel: Id, id: Id) {
    let s = store();
    if s.shift.get_untracked() {
        delete_message(channel, id);
    } else {
        s.confirm(
            &crate::i18n::text("store.delete_message.title", &[]),
            &crate::i18n::text("store.delete_message.text", &[]),
            &crate::i18n::text("store.delete_message.ok", &[]),
            move || delete_message(channel, id),
        );
    }
}

fn remove_message(channel: Id, id: Id) {
    let s = store();
    s.logs.update(|l| {
        if let Some(log) = l.get_mut(&channel) {
            log.msgs.retain(|m| m.id != id);
            for m in log.msgs.iter_mut() {
                if let Some(r) = m.reply.as_mut().filter(|r| r.id == id) {
                    r.deleted = true;
                    r.content.clear();
                }
            }
        }
    });
}

pub fn toggle_reaction(channel: Id, id: Id, emoji: String) {
    let s = store();
    let me = s.me_id();
    let had = s.message(channel, id).is_some_and(|m| m.reactions.iter().any(|r| r.emoji == emoji && r.users.contains(&me)));
    apply_reaction(channel, id, me, &emoji, !had);
    if !had {
        s.update_settings(|st| {
            st.recent_emoji.retain(|e| *e != emoji);
            st.recent_emoji.insert(0, emoji.clone());
            st.recent_emoji.truncate(12);
        });
    }
    let method = if had { "DELETE" } else { "PUT" };
    spawn_local(async move {
        if let Err(e) = api::act(method, &format!("/api/channels/{channel}/messages/{id}/reactions/{}", api::enc(&emoji))).await {
            s.error(e);
            apply_reaction(channel, id, me, &emoji, had);
        }
    });
}

fn apply_reaction(channel: Id, id: Id, user: Id, emoji: &str, add: bool) {
    store().logs.update(|l| {
        let Some(m) = l.get_mut(&channel).and_then(|l| l.msgs.iter_mut().find(|m| m.id == id)) else { return };
        match m.reactions.iter_mut().position(|r| r.emoji == emoji) {
            Some(i) => {
                let r = &mut m.reactions[i];
                if add {
                    if !r.users.contains(&user) {
                        r.users.push(user);
                    }
                } else {
                    r.users.retain(|&u| u != user);
                    if r.users.is_empty() {
                        m.reactions.remove(i);
                    }
                }
            }
            None if add => m.reactions.push(Reaction { emoji: emoji.to_string(), users: vec![user] }),
            None => {}
        }
    });
}

pub fn set_pinned(channel: Id, id: Id, pin: bool) {
    let s = store();
    spawn_local(async move {
        let method = if pin { "PUT" } else { "DELETE" };
        match api::act(method, &format!("/api/channels/{channel}/pins/{id}")).await {
            Ok(()) => s.toast(crate::i18n::text(if pin { "store.pinned" } else { "store.unpinned" }, &[]), false),
            Err(e) => s.error(e),
        }
    });
}

/// Mark read up to `message` (or everything). Cheap to call often: it skips no-ops.
pub fn ack(channel: Id, message: Option<Id>) {
    let s = store();
    let Some(target) = message.or_else(|| s.channel(channel).and_then(|c| c.last_message_id)) else { return };
    let current = s.read.with_untracked(|r| r.get(&channel).copied());
    if current.is_some_and(|r| r.last_read_id >= target && r.mention_count == 0) {
        return;
    }
    set_read(channel, target);
}

/// Alt+click: mark unread from this message on.
pub fn mark_unread(channel: Id, message: Id) {
    let s = store();
    let prev = s.logs.with_untracked(|l| {
        l.get(&channel).and_then(|l| l.msgs.iter().rev().find(|m| m.id < message).map(|m| m.id))
    });
    set_read(channel, prev.unwrap_or(message - 1));
    s.toast(crate::i18n::text("store.marked_unread", &[]), false);
}

fn set_read(channel: Id, id: Id) {
    let s = store();
    s.read.update(|r| {
        let e = r.entry(channel).or_insert(ReadState { channel_id: channel, last_read_id: 0, mention_count: 0 });
        if id >= e.last_read_id {
            e.mention_count = 0;
        }
        e.last_read_id = id;
    });
    spawn_local(async move {
        let _: Result<(), _> = api::call("POST", &format!("/api/channels/{channel}/ack"), &Ack { message_id: id }).await;
    });
}

pub fn mark_space_read(space: Id) {
    let s = store();
    for c in s.space(space).map(|s| s.channels).unwrap_or_default() {
        if s.unread(&c) || s.mentions(c.id) > 0 {
            ack(c.id, None);
        }
    }
}

// ---------------------------------------------------------------- gateway events

pub fn apply(ev: Event) {
    let s = store();
    match ev {
        Event::Hello { .. } | Event::HeartbeatAck => {}
        Event::Ready(r) => apply_ready(*r),
        Event::MessageCreate(m) => on_message(m, true),
        Event::MessageUpdate(m) => {
            s.logs.update(|l| {
                if let Some(x) = l.get_mut(&m.channel_id).and_then(|l| l.msgs.iter_mut().find(|x| x.id == m.id)) {
                    *x = m.clone();
                }
                // Replies quoting it show the new text.
                if let Some(log) = l.get_mut(&m.channel_id) {
                    for x in log.msgs.iter_mut() {
                        if let Some(r) = x.reply.as_mut().filter(|r| r.id == m.id) {
                            r.content = m.content.chars().take(200).collect();
                        }
                    }
                }
            });
        }
        Event::MessageDelete { id, channel_id } => remove_message(channel_id, id),
        Event::ReactionAdd { channel_id, message_id, user_id, emoji } => {
            if user_id != s.me_id() || s.message(channel_id, message_id).is_some_and(|m| !m.reactions.iter().any(|r| r.emoji == emoji && r.users.contains(&user_id))) {
                apply_reaction(channel_id, message_id, user_id, &emoji, true)
            }
        }
        Event::ReactionRemove { channel_id, message_id, user_id, emoji } => apply_reaction(channel_id, message_id, user_id, &emoji, false),
        Event::TypingStart { channel_id, user_id } => {
            let until = util::now() + 10_000;
            s.typing.update(|t| {
                let v = t.entry(channel_id).or_default();
                v.retain(|(u, _)| *u != user_id);
                v.push((user_id, until));
            });
        }
        Event::PresenceUpdate(p) => s.presence.update(|m| {
            m.insert(p.user_id, p.status);
        }),
        Event::UserUpdate(u) => {
            if s.me_id() == u.id {
                s.me.set(Some(u.clone()));
            }
            s.users.update(|m| {
                m.insert(u.id, u);
            });
        }
        Event::SpaceCreate(mut sp) => {
            let users = std::mem::take(&mut sp.users);
            s.users.update(|m| m.extend(users.into_iter().map(|u| (u.id, u))));
            s.spaces.update(|v| match v.iter_mut().find(|x| x.id == sp.id) {
                Some(x) => *x = sp,
                None => v.push(sp),
            })
        }
        Event::SpaceUpdate { id, name, icon, owner_id } => s.spaces.update(|v| {
            if let Some(x) = v.iter_mut().find(|x| x.id == id) {
                x.name = name;
                x.icon = icon;
                x.owner_id = owner_id;
            }
        }),
        Event::SpaceDelete { id } => {
            s.spaces.update(|v| v.retain(|x| x.id != id));
            if s.nav.get_untracked().space == Some(id) {
                open_space(None);
            }
        }
        Event::ChannelCreate(c) | Event::ChannelUpdate(c) => match c.space_id {
            Some(sid) => s.spaces.update(|v| {
                if let Some(sp) = v.iter_mut().find(|x| x.id == sid) {
                    match sp.channels.iter_mut().find(|x| x.id == c.id) {
                        Some(x) => *x = c,
                        None => sp.channels.push(c),
                    }
                }
            }),
            None => upsert_dm(c),
        },
        Event::ChannelDelete { id, space_id } => {
            match space_id {
                Some(sid) => s.spaces.update(|v| {
                    if let Some(sp) = v.iter_mut().find(|x| x.id == sid) {
                        sp.channels.retain(|x| x.id != id);
                    }
                }),
                None => s.dms.update(|d| d.retain(|x| x.id != id)),
            }
            if s.thread.get_untracked() == Some(id) {
                s.thread.set(None);
            }
            if s.nav.get_untracked().channel == Some(id) {
                open_space(space_id);
            }
        }
        Event::MemberAdd { space_id, member, user } => {
            s.users.update(|m| {
                m.insert(user.id, user);
            });
            s.spaces.update(|v| {
                if let Some(sp) = v.iter_mut().find(|x| x.id == space_id) {
                    sp.members.retain(|m| m.user_id != member.user_id);
                    sp.members.push(member);
                }
            });
        }
        Event::RolesUpdate { space_id, roles, everyone_permissions } => s.spaces.update(|v| {
            if let Some(sp) = v.iter_mut().find(|x| x.id == space_id) {
                for m in &mut sp.members {
                    m.roles.retain(|r| roles.iter().any(|x| x.id == *r));
                }
                sp.roles = roles;
                sp.everyone_permissions = everyone_permissions;
            }
        }),
        Event::MemberUpdate { space_id, member } => s.spaces.update(|v| {
            if let Some(m) = v.iter_mut().find(|x| x.id == space_id).and_then(|sp| sp.members.iter_mut().find(|m| m.user_id == member.user_id)) {
                *m = member;
            }
        }),
        Event::MemberRemove { space_id, user_id } => {
            if user_id == s.me_id() {
                s.spaces.update(|v| v.retain(|x| x.id != space_id));
                if s.nav.get_untracked().space == Some(space_id) {
                    open_space(None);
                }
            } else {
                s.spaces.update(|v| {
                    if let Some(sp) = v.iter_mut().find(|x| x.id == space_id) {
                        sp.members.retain(|m| m.user_id != user_id);
                    }
                });
            }
        }
        Event::ReadStateUpdate(r) => s.read.update(|m| {
            m.insert(r.channel_id, r);
        }),
        Event::VoiceStateUpdate(v) => {
            if v.user_id != s.me_id() && s.call.with_untracked(|c| c.channel == Some(v.channel_id)) {
                let st = s.settings.get_untracked();
                match s.voice.with_untracked(|m| call_sound(m.get(&v.user_id), &v)) {
                    Some(crate::sound::Sound::StreamStart) if !st.stream_alerts => {}
                    Some(snd) => crate::sound::play(snd, st.sounds),
                    None => {}
                }
            }
            let old = s.voice.with_untracked(|m| m.get(&v.user_id).cloned());
            s.voice.update(|m| {
                m.insert(v.user_id, v.clone());
            });
            crate::voice::state_changed(old, &v);
        }
        Event::VoiceLeave { user_id, channel_id } => {
            s.voice.update(|m| {
                if m.get(&user_id).is_some_and(|v| v.channel_id == channel_id) {
                    m.remove(&user_id);
                }
            });
            if s.call.with_untracked(|c| c.watched.contains(&user_id)) {
                crate::voice::set_watch(user_id, false);
            }
            if user_id == s.me_id() {
                if s.call.with_untracked(|c| c.channel == Some(channel_id) && !c.connecting) {
                    crate::voice::hang_up_local();
                }
            } else if s.call.with_untracked(|c| c.channel == Some(channel_id)) {
                crate::sound::play(crate::sound::Sound::Leave, s.settings.get_untracked().sounds);
            }
        }
        Event::CallRing { channel_id, caller_id } => {
            if s.call.with_untracked(|c| c.channel.is_none()) {
                s.ringing.set(Some((channel_id, caller_id)));
                crate::sound::ring(true);
                let name = s.name(caller_id, None);
                crate::desktop::notify(&crate::i18n::text("notify.calling", &[("name", &name)]), &crate::i18n::text("notify.answer", &[]), Some(channel_id));
            }
        }
        Event::SoundsUpdate { space_id, sounds } => s.spaces.update(|v| {
            if let Some(sp) = v.iter_mut().find(|x| x.id == space_id) {
                sp.sounds = sounds;
            }
        }),
        Event::SoundPlay { channel_id, user_id, sound } => crate::soundboard::on_play(channel_id, user_id, sound),
        Event::ReportsChanged { open } => {
            if open > s.open_reports.get_untracked() {
                s.toast(crate::i18n::text("store.reported", &[]), false);
            }
            s.open_reports.set(open);
        }
        Event::SettingsUpdate(v) => {
            // While saving, ours are newer than any echo.
            if SAVING.get().0 {
                return;
            }
            if let Ok(st) = serde_json::from_value::<Settings>(v) {
                util::storage_set("laklak.settings", &serde_json::to_string(&st).unwrap_or_default());
                crate::i18n::follow_remote(&st.lang);
                s.settings.set(st);
            }
        }
        Event::InvalidSession => session_expired(),
    }
}

fn apply_ready(r: Ready) {
    let s = store();
    s.info.set(Some(r.server));
    s.nextcloud_session.set(r.nextcloud);
    s.email.set(r.email);
    s.totp.set(r.totp);
    s.blocked.set(r.blocked.iter().copied().collect());
    s.open_reports.set(r.open_reports);
    s.my_status.set(r.status);
    s.users.set(r.users.into_iter().map(|u| (u.id, u)).collect());
    s.me.set(Some(r.user));
    s.presence.set(r.presences.into_iter().map(|p| (p.user_id, p.status)).collect());
    s.spaces.set(r.spaces);
    s.dms.set(r.dms);
    s.read.set(r.read_states.into_iter().map(|r| (r.channel_id, r)).collect());
    s.voice.set(r.voice_states.into_iter().map(|v| (v.user_id, v)).collect());
    if let Ok(mut st) = serde_json::from_value::<Settings>(r.settings.clone()) {
        if r.settings.as_object().is_some_and(|o| !o.is_empty()) {
            let changed = st.migrate();
            let lang = st.lang.clone();
            s.settings.set(st);
            crate::i18n::follow(&lang);
            if changed {
                s.save_settings();
            }
        } else {
            // A brand-new account: nothing saved yet, so this device decides, and `ui_lang` still gets recorded.
            crate::i18n::follow("");
        }
    }
    // Reconnected: refresh what's on screen, forget the rest (it reloads on demand).
    let open = s.nav.get_untracked().channel;
    s.logs.update(|l| l.retain(|id, _| Some(*id) == open));
    if !s.ready.get_untracked() {
        s.ready.set(true);
        let last_space = util::storage_get("laklak.space").and_then(|v| v.parse::<Id>().ok());
        let space = last_space.filter(|id| s.spaces.with_untracked(|v| v.iter().any(|x| x.id == *id)));
        open_space(space.or_else(|| s.spaces.with_untracked(|v| v.first().map(|x| x.id))));
        if let Some((ch, m)) = util::take_channel_path().filter(|&(ch, _)| s.channel(ch).is_some()) {
            match m {
                Some(m) => jump_to(ch, m),
                None => open_channel(ch),
            }
        }
    } else if let Some(c) = open {
        if s.channel(c).is_some() {
            fetch_latest(c);
        } else {
            open_space(None);
        }
    }
    // A call that survived the reconnect is still ours; one the server forgot is over.
    if let Some(c) = s.call.with_untracked(|c| c.channel) {
        let me = s.me_id();
        if !s.voice.with_untracked(|v| v.get(&me).is_some_and(|v| v.channel_id == c)) && !s.call.with_untracked(|c| c.connecting) {
            crate::voice::rejoin();
        }
    }
}

fn on_message(m: Message, from_gateway: bool) {
    let s = store();
    let me = s.me_id();
    let channel = m.channel_id;
    let mine = m.author_id == me;
    // Bump the channel so unread state and DM ordering update.
    let bump = |c: &mut Channel| {
        if c.last_message_id.is_none_or(|l| l < m.id) {
            c.last_message_id = Some(m.id);
            if let Some(t) = c.thread.as_mut() {
                t.message_count += 1;
                t.archived = false;
            }
        }
    };
    // The card under the thread's first message counts along.
    if let Some(parent) = s.channel(channel).filter(|c| c.kind == ChannelKind::Thread).and_then(|c| c.parent_id) {
        s.logs.update(|l| {
            if let Some(log) = l.get_mut(&parent) {
                for x in log.msgs.iter_mut() {
                    if let Some(p) = x.thread.as_mut().filter(|p| p.id == channel && p.last_message_id.is_none_or(|l| l < m.id)) {
                        p.message_count += 1;
                        p.last_message_id = Some(m.id);
                        p.archived = false;
                    }
                }
            }
        });
    }
    let in_space = s.channel(channel).and_then(|c| c.space_id);
    match in_space {
        Some(sid) => s.spaces.update(|v| {
            if let Some(c) = v.iter_mut().find(|x| x.id == sid).and_then(|sp| sp.channels.iter_mut().find(|c| c.id == channel)) {
                bump(c);
            }
        }),
        None => s.dms.update(|d| {
            if let Some(c) = d.iter_mut().find(|c| c.id == channel) {
                bump(c);
            }
        }),
    }
    s.typing.update(|t| {
        if let Some(v) = t.get_mut(&channel) {
            v.retain(|(u, _)| *u != m.author_id);
        }
    });
    let viewing = s.nav.get_untracked().channel == Some(channel);
    s.logs.update(|l| {
        if let Some(log) = l.get_mut(&channel) {
            if log.loaded && !log.more_after {
                merge(&mut log.msgs, vec![m.clone()]);
            }
        }
    });
    if mine {
        if let Some(n) = &m.nonce {
            s.failed.update(|f| {
                f.remove(n);
            });
        }
        s.read.update(|r| {
            let e = r.entry(channel).or_insert(ReadState { channel_id: channel, last_read_id: 0, mention_count: 0 });
            e.last_read_id = e.last_read_id.max(m.id);
        });
        return;
    }
    if !from_gateway {
        return;
    }
    // Notify: DMs and mentions (or every message, by setting), unless muted, DND, or you're looking right at it.
    let c = s.channel(channel);
    let is_dm = c.as_ref().is_some_and(|c| c.kind.is_dm());
    let mentioned = m.mentions.contains(&me) || m.mention_everyone;
    let muted = s.muted(channel) || in_space.is_some_and(|sp| s.muted(sp));
    let looking = viewing && s.focused.get_untracked();
    let st = s.settings.get_untracked();
    let favorite = c.as_ref().is_some_and(|c| st.favorites.contains(&if c.kind == ChannelKind::Thread { c.parent_id.unwrap_or(channel) } else { channel }));
    if rings(&st, is_dm, mentioned, muted, favorite) && !looking && s.my_status.get_untracked() != Status::Dnd {
        crate::sound::play(crate::sound::Sound::Message, st.sounds);
        let author = s.name(m.author_id, in_space);
        let mut body = crate::markdown::plain(&m.content, &|id| s.name(id, in_space));
        if body.is_empty() && !m.attachments.is_empty() {
            body = crate::util::plural(crate::i18n::current(), "notify.files", m.attachments.len(), &[]);
        }
        if st.notifications {
            let title = match (&c, in_space.and_then(|sp| s.space(sp))) {
                (Some(c), Some(sp)) => format!("{author} (#{}, {})", c.name, sp.name),
                _ => author.clone(),
            };
            crate::desktop::notify(&title, &body, Some(channel));
        }
        // The in-game overlay shows DMs and @mentions, whatever the OS-notification switch says.
        if (is_dm || mentioned) && st.overlay && st.overlay_messages && crate::desktop::is_desktop() {
            let place = match &c {
                Some(c) if !is_dm => crate::i18n::text("overlay.in_channel", &[("channel", &format!("#{}", c.name))]),
                _ => crate::i18n::text("overlay.dm", &[]),
            };
            crate::overlay::push_toast(crate::overlay::MsgToast {
                channel,
                message: m.id,
                author: m.author_id,
                name: author,
                avatar: s.avatar(m.author_id, in_space).map(|a| api::url(&a)),
                place,
                line: crate::overlay::first_line(&body),
                ..Default::default()
            });
        }
    }
}

pub fn session_expired() {
    crate::voice::hang_up_local();
    crate::gateway::disconnect();
    util::storage_remove("laklak.token");
    api::set_token(None);
    let s = store();
    s.me.set(None);
    s.ready.set(false);
    s.logs.set(HashMap::new());
}

pub fn sign_out() {
    spawn_local(async {
        let _ = api::act("POST", "/api/auth/logout").await;
        session_expired();
    });
}

/// Choose your status (online / idle / dnd / invisible).
pub fn set_status(status: Status) {
    let s = store();
    s.my_status.set(status);
    spawn_local(async move {
        let body = UpdateMe { status: Some(status), ..Default::default() };
        if let Err(e) = api::call::<_, User>("PATCH", "/api/me", &body).await {
            s.error(e);
        }
    });
}

/// Block or unblock someone (their messages fold; they can't message or ring you).
pub fn set_blocked(user: Id, on: bool) {
    spawn_local(async move {
        let method = if on { "PUT" } else { "DELETE" };
        match api::act(method, &format!("/api/me/blocks/{user}")).await {
            Ok(()) => {
                let s = store();
                s.blocked.update(|b| {
                    if on {
                        b.insert(user);
                    } else {
                        b.remove(&user);
                    }
                });
                s.toast(crate::i18n::text(if on { "store.blocked" } else { "store.unblocked" }, &[]), false);
            }
            Err(e) => store().toast(e.message, true),
        }
    });
}

/// Does this message make a sound / notification (before "looking at it" and Do Not Disturb)?
pub fn rings(st: &Settings, is_dm: bool, mentioned: bool, muted: bool, favorite: bool) -> bool {
    (is_dm || mentioned || (st.notify_all && (!st.only_favorites_notify || favorite))) && !(muted && !mentioned)
}

/// The sound a voice-state update from someone else in your call plays: joining (also moving in from another
/// channel), or their screen share starting or stopping.
pub fn call_sound(prev: Option<&VoiceState>, v: &VoiceState) -> Option<crate::sound::Sound> {
    use crate::sound::Sound;
    match prev.filter(|p| p.channel_id == v.channel_id) {
        None => Some(Sound::Join),
        p => crate::voice::screen_change(p, v).map(|on| if on { Sound::StreamStart } else { Sound::StreamStop }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_text_channel_skips_bot_traps() {
        let ch = |id, position, bot_trap| Channel {
            id, space_id: Some(1), kind: ChannelKind::Text, name: format!("c{id}"), topic: String::new(), position, parent_id: None,
            read_only: false, channel_type: ChannelType::Text, slow_mode: 0, bot_trap,
            last_message_id: None, recipients: vec![], thread: None, overwrites: vec![],
        };
        assert_eq!(first_text_channel(&[ch(1, 0, true), ch(2, 1, false)], None), Some(2));
        assert_eq!(first_text_channel(&[ch(1, 0, true)], None), None);
    }

    #[test]
    fn favorites_decide_who_rings() {
        let mut st = Settings::default(); // notify_all = true
        assert!(rings(&st, false, false, false, false));
        st.only_favorites_notify = true;
        assert!(!rings(&st, false, false, false, false), "not a favorite: quiet");
        assert!(rings(&st, false, false, false, true));
        assert!(rings(&st, true, false, false, false), "DMs always");
        assert!(rings(&st, false, true, true, false), "mentions always, even muted");
        assert!(!rings(&st, false, false, true, true), "muted favorite: quiet");
    }

    #[test]
    fn whats_new_on_by_default_for_old_settings() {
        let old: Settings = serde_json::from_str(r#"{"theme":"dark","sounds":false}"#).unwrap();
        assert!(old.whats_new);
        assert!(Settings::default().whats_new);
    }

    #[test]
    fn call_sounds() {
        use crate::sound::Sound;
        let st = |ch: Id, screen: bool| VoiceState { user_id: 2, channel_id: ch, screen, ..Default::default() };
        assert_eq!(call_sound(None, &st(1, true)), Some(Sound::Join));
        assert_eq!(call_sound(Some(&st(9, false)), &st(1, false)), Some(Sound::Join), "moved in from another channel");
        assert_eq!(call_sound(Some(&st(1, false)), &st(1, true)), Some(Sound::StreamStart));
        assert_eq!(call_sound(Some(&st(1, true)), &st(1, false)), Some(Sound::StreamStop));
        assert_eq!(call_sound(Some(&st(1, true)), &st(1, true)), None);
    }

    #[test]
    fn nav_history_steps() {
        let n = |c: Id| Nav { space: Some(1), channel: Some(c) };
        let all = |_: &Nav| true;
        let mut h = NavHistory::default();
        h.visit(n(1), n(2));
        h.visit(n(2), n(3));
        h.visit(n(3), n(3));
        assert_eq!(h.back(n(3), all), Some(n(2)));
        assert_eq!(h.back(n(2), all), Some(n(1)));
        assert_eq!(h.back(n(1), all), None);
        assert_eq!(h.forward(n(1), all), Some(n(2)));
        h.visit(n(2), n(4));
        assert_eq!(h.forward(n(4), all), None, "a new visit drops the forward steps");
        let mut h = NavHistory::default();
        h.visit(n(1), n(2));
        h.visit(n(2), n(3));
        assert_eq!(h.back(n(3), |x| x.channel != Some(2)), Some(n(1)), "deleted channel skipped");
    }

    #[test]
    fn privacy_defaults_for_old_settings() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.dm_from.as_str(), old.calls_from.as_str(), old.typing), ("spaces", "same", true));
        assert!(old.dm_blocked_spaces.is_empty());
    }
}
