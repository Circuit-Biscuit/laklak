//! Calls: Rust side. Media itself runs in `glue.js` (WebRTC lives in the webview).

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::{Id, VoiceState, VoiceUpdate};
use serde::Deserialize;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::prelude::*;

use crate::sound::{self, Sound};
use crate::store::{Call, store};
use crate::{api, i18n, util};

#[wasm_bindgen(module = "/glue.js")]
extern "C" {
    #[wasm_bindgen(js_name = voiceSetHandler)]
    fn set_handler(cb: &Closure<dyn FnMut(String)>);
    #[wasm_bindgen(js_name = voiceJoin, catch)]
    async fn js_join(base: &str, token: &str, channel: f64, me: f64, opts: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = voiceLeave)]
    fn js_leave();
    #[wasm_bindgen(js_name = voiceSetMuted)]
    fn js_muted(on: bool);
    #[wasm_bindgen(js_name = voiceSetDeafened)]
    fn js_deafened(on: bool);
    #[wasm_bindgen(js_name = voiceSetVolumes)]
    fn js_volumes(json: &str);
    #[wasm_bindgen(js_name = voiceSetPtt)]
    fn js_ptt_mode(on: bool);
    #[wasm_bindgen(js_name = voicePtt)]
    fn js_ptt(down: bool);
    #[wasm_bindgen(js_name = voiceSetCamera, catch)]
    async fn js_camera(on: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = voiceSetScreen, catch)]
    async fn js_screen(on: bool, no_sound: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = voiceAttach)]
    pub fn attach(el: &web_sys::HtmlVideoElement, key: &str);
    #[wasm_bindgen(js_name = voiceHas)]
    pub fn has(key: &str) -> bool;
    #[wasm_bindgen(js_name = voiceDevices)]
    async fn js_devices() -> JsValue;
    #[wasm_bindgen(js_name = voiceSetDevices)]
    async fn js_set_devices(input: &str, output: &str, noise: &str, echo: bool, agc: bool);
    #[wasm_bindgen(js_name = voiceSetCameraDevice, catch)]
    async fn js_set_camera_device(id: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = cameraPreview, catch)]
    pub async fn camera_preview(el: &web_sys::HtmlVideoElement, id: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = cameraPreviewStop)]
    pub fn camera_preview_stop();
    #[wasm_bindgen(js_name = voiceSetStream)]
    async fn js_set_stream(json: &str);
    #[wasm_bindgen(js_name = voiceSetCameraQuality)]
    async fn js_set_camera_quality(json: &str);
    #[wasm_bindgen(js_name = voiceStats)]
    async fn js_stats(key: &str) -> JsValue;
    #[wasm_bindgen(js_name = voiceMicLevel)]
    pub fn mic_level() -> f64;
    #[wasm_bindgen(js_name = voiceConn)]
    async fn js_conn() -> JsValue;
    #[wasm_bindgen(js_name = voiceSetLayer)]
    fn js_set_layer(key: &str, want: &str);
    #[wasm_bindgen(js_name = voiceCanPopOut)]
    pub fn can_pop_out() -> bool;
    #[wasm_bindgen(js_name = voicePopOut)]
    pub async fn pop_out(el: &web_sys::HtmlVideoElement) -> JsValue;
    #[wasm_bindgen(js_name = voicePopIn)]
    pub fn pop_in();
    #[wasm_bindgen(js_name = androidSetWatching)]
    pub fn android_set_watching(on: bool);
}

/// Playback gain of each person's voice and stream sound ("<user>:mic" / "<user>:screen_audio"): percent / 100,
/// capped at 200%; 0 if muted for you, and for a stream you don't watch.
pub fn gains(st: &crate::store::Settings, watched: &HashSet<Id>, people: &[Id]) -> HashMap<String, f64> {
    let g = |m: &HashMap<Id, u16>, u: Id| if st.local_mutes.contains(&u) { 0.0 } else { f64::from(m.get(&u).copied().unwrap_or(100).min(200)) / 100.0 };
    let mut out = HashMap::new();
    for &u in people {
        out.insert(format!("{u}:mic"), g(&st.user_volumes, u));
        out.insert(format!("{u}:screen_audio"), if watched.contains(&u) { g(&st.stream_volumes, u) } else { 0.0 });
    }
    out
}

fn volumes() -> serde_json::Value {
    let s = store();
    let c = s.call.get_untracked();
    let people: Vec<Id> = c.channel.map(|ch| s.voice_in(ch).into_iter().map(|v| v.user_id).collect()).unwrap_or_default();
    let gains = s.settings.with_untracked(|st| gains(st, &c.watched, &people));
    let master = f64::from(s.prefs.with_untracked(|p| p.output_volume.min(100))) / 100.0;
    serde_json::json!({ "master": master, "gains": gains })
}

/// Hand the saved volumes to the media code (call again whenever they, or who is in the call, change).
pub fn apply_volumes() {
    js_volumes(&volumes().to_string());
}

/// Pick the quality of someone's camera or screen you receive ("<user>:<kind>"): "auto", "h" (as sent), "m"
/// (720p) or "l" (360p). The server switches at the stream's next keyframe; kept across reconnects.
pub fn set_layer(key: &str, want: &str) {
    store().call.update(|c| {
        if want == "auto" {
            c.layers.remove(key);
        } else {
            c.layers.insert(key.to_string(), want.to_string());
        }
    });
    js_set_layer(key, want);
}

/// What a video stream is doing right now (see `voiceStats` in glue.js).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Stats {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    pub codec: String,
    /// "none", "bandwidth", "cpu" or "other" (sending only).
    pub limit: String,
}

/// `local:screen`, `local:cam`, `<user>:screen`, `<user>:cam`.
pub async fn stats(key: &str) -> Option<Stats> {
    serde_json::from_str(&js_stats(key).await.as_string()?).ok()
}

/// Your connection to the call server, measured every 2 s (see `voiceConn` in glue.js).
#[derive(Deserialize, Clone, PartialEq, Default)]
pub struct Conn {
    pub rtt_ms: f64,
    pub loss_pct: f64,
    pub jitter_ms: f64,
    pub voice_kbps: u32,
    pub send_kbps: u32,
    pub recv_kbps: u32,
    pub recv_streams: u32,
    /// Packet loss of each other user's mic as you receive it.
    pub mic_loss: HashMap<Id, f64>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quality {
    Good,
    Fair,
    Poor,
}

pub fn quality(rtt_ms: f64, loss_pct: f64) -> Quality {
    if rtt_ms < 100.0 && loss_pct < 1.0 {
        Quality::Good
    } else if rtt_ms < 250.0 && loss_pct < 5.0 {
        Quality::Fair
    } else {
        Quality::Poor
    }
}

/// `None` outside a call.
pub fn conn() -> ArcRwSignal<Option<Conn>> {
    thread_local! { static C: ArcRwSignal<Option<Conn>> = ArcRwSignal::new(None); }
    C.with(Clone::clone)
}

thread_local! { static POLL: Cell<Option<IntervalHandle>> = const { Cell::new(None) }; }

fn poll_stop() {
    if let Some(h) = POLL.take() {
        h.clear();
    }
}

fn poll_start() {
    poll_stop();
    let tick = || {
        spawn_local(async {
            let c = js_conn().await.as_string().and_then(|j| serde_json::from_str(&j).ok());
            conn().try_set(c);
        });
    };
    POLL.set(set_interval_with_handle(tick, std::time::Duration::from_secs(2)).ok());
}

/// Hand the saved stream settings to the media code: a share in progress changes at once (no need to pick the
/// window again), the next one starts with them.
pub fn apply_stream() {
    let json = serde_json::to_string(&store().prefs.get_untracked().stream).unwrap_or_default();
    spawn_local(async move { js_set_stream(&json).await });
}

/// Apply the saved camera quality (a camera that's on changes in place).
pub fn apply_camera_quality() {
    let json = serde_json::to_string(&store().prefs.get_untracked().cam).unwrap_or_default();
    spawn_local(async move { js_set_camera_quality(&json).await });
}

/// The Screen buttons: choose how to share first (Go Live), or stop sharing.
pub fn screen_button() {
    let s = store();
    if s.call.with_untracked(|c| c.screen) {
        toggle_screen();
    } else {
        s.modal.set(Some(crate::store::Modal::GoLive));
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum JsEvent {
    Speaking { user: Id, on: bool },
    Tracks,
    State { state: String },
    Warn { code: String, #[serde(default)] detail: String },
    ScreenEnded,
    Pip { on: bool },
}

/// Bumped whenever remote or local tracks change, so video tiles re-attach.
pub fn tracks_version() -> ArcRwSignal<u32> {
    thread_local! { static V: ArcRwSignal<u32> = ArcRwSignal::new(0); }
    V.with(Clone::clone)
}

pub fn init() {
    let cb = Closure::<dyn FnMut(String)>::new(|json: String| {
        let Ok(ev) = serde_json::from_str::<JsEvent>(&json) else { return };
        let s = store();
        match ev {
            JsEvent::Speaking { user, on } => s.call.update(|c| {
                if on {
                    c.speaking.insert(user);
                } else {
                    c.speaking.remove(&user);
                }
            }),
            JsEvent::Tracks => tracks_version().update(|v| *v += 1),
            JsEvent::State { state } => match state.as_str() {
                "connected" => s.call.update(|c| c.connecting = false),
                "failed" => {
                    // Network changed or the server restarted: reconnect the call by itself.
                    if s.call.with_untracked(|c| c.channel.is_some()) {
                        s.toast(crate::i18n::text("voice.lost", &[]), true);
                        rejoin();
                    }
                }
                _ => {}
            },
            JsEvent::Pip { on } => {
                if !on {
                    s.call.update(|c| c.popped = None);
                }
            }
            JsEvent::Warn { code, detail } => {
                let key = format!("glue.{code}");
                let key = if laklak_proto::i18n::text("en", &key, &[]).is_some() { key } else { "glue.join_failed".into() };
                s.toast(crate::i18n::text(&key, &[("detail", &detail)]), true)
            }
            JsEvent::ScreenEnded => {
                s.call.update(|c| c.screen = false);
                push_state();
                tracks_version().update(|v| *v += 1);
            }
        }
    });
    set_handler(&cb);
    cb.forget();
    // Volumes, mutes, who is in the call and who you watch: keep the audio gains in step.
    Effect::new(move |_| {
        let s = store();
        s.settings.with(|x| (x.user_volumes.clone(), x.stream_volumes.clone(), x.local_mutes.clone()));
        s.prefs.with(|p| p.output_volume);
        s.call.with(|c| (c.channel, c.watched.clone()));
        s.voice.track();
        apply_volumes();
    });
    // UI sounds play on the chosen output from start-up, not only once a call set the devices.
    apply_devices();
}

/// "off", "standard" (the browser's own filter: steady hum only) or "strong" (RNNoise, crates/denoise).
pub fn noise_mode(p: &crate::store::VoicePrefs) -> &'static str {
    match (p.noise_suppression, p.noise_ai) {
        (false, _) => "off",
        (true, false) => "standard",
        (true, true) => "strong",
    }
}

fn opts_json() -> String {
    let s = store();
    let p = s.prefs.get_untracked();
    let c = s.call.get_untracked();
    serde_json::json!({
        "muted": c.muted, "deafened": c.deafened, "input": p.input, "output": p.output, "camera": p.camera,
        "ptt": p.push_to_talk, "noise": noise_mode(&p), "echo": p.echo_cancellation, "agc": p.auto_gain, "stream": p.stream, "cam": p.cam, "layers": c.layers, "watching": c.watched, "volumes": volumes(),
        "v": env!("CARGO_PKG_VERSION"),
    })
    .to_string()
}

/// Watch someone's screen share or camera: join that call if you aren't in it, open it, and show their tile big.
/// `kind` is "screen" or "cam", as in the call's tile keys.
pub fn watch(channel: Id, user: Id, kind: &str) {
    join(channel);
    if kind == "screen" {
        set_watch(user, true);
    }
    crate::store::open_channel(channel);
    store().call.update(|c| c.focus = Some(format!("{user}:{kind}")));
}

/// Join a voice channel or DM call (leaving any other call).
pub fn join(channel: Id) {
    let s = store();
    if s.call.with_untracked(|c| c.channel == Some(channel)) {
        return;
    }
    s.ringing.set(None);
    sound::ring(false);
    let (muted, deafened) = s.call.with_untracked(|c| (c.muted, c.deafened));
    let watched = if s.settings.with_untracked(|x| x.auto_watch) {
        s.voice_in(channel).into_iter().filter(|v| v.screen && v.user_id != s.me_id()).map(|v| v.user_id).collect()
    } else {
        Default::default()
    };
    s.call.set(Call { channel: Some(channel), connecting: true, muted, deafened, watched, ..Default::default() });
    connect(channel, true);
}

fn connect(channel: Id, announce: bool) {
    poll_start();
    let s = store();
    let me = s.me_id();
    spawn_local(async move {
        let base = {
            let b = api::server();
            if b.is_empty() { util::window().location().origin().unwrap_or_default() } else { b }
        };
        let r = js_join(&base, &api::token().unwrap_or_default(), channel as f64, me as f64, &opts_json()).await;
        if s.call.with_untracked(|c| c.channel != Some(channel)) {
            return; // left meanwhile
        }
        match r {
            Ok(_) => {
                push_state(); // a Watch clicked while joining
                if announce {
                    sound::play(Sound::Connect, s.settings.get_untracked().sounds);
                }
                // Stay "connecting" until ICE says connected (or give up after 15 s).
                set_timeout(
                    move || {
                        if s.call.with_untracked(|c| c.channel == Some(channel) && c.connecting) {
                            s.toast(crate::i18n::text("voice.udp", &[]), true);
                        }
                    },
                    std::time::Duration::from_secs(15),
                );
            }
            Err(e) => {
                let raw = e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).unwrap_or_default();
                let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let parsed = serde_json::from_value::<laklak_proto::ApiError>(v["body"].clone()).ok();
                let status = v["status"].as_u64().unwrap_or(0) as u16;
                let msg = if v.is_null() { crate::i18n::text("glue.join_failed", &[]) } else { crate::api::error_text(crate::i18n::current(), status, parsed.as_ref()) };
                s.toast(msg, true);
                s.call.update(|c| {
                    c.channel = None;
                    c.connecting = false;
                });
            }
        }
    });
}

/// Reconnect the current call (after a network blip or server restart).
pub fn rejoin() {
    let s = store();
    let Some(channel) = s.call.with_untracked(|c| c.channel) else { return };
    s.call.update(|c| {
        c.connecting = true;
        c.video = false;
        c.screen = false;
        // a share that ended while we were away must be watched again
        c.watched.retain(|&u| s.voice.with_untracked(|m| m.get(&u).is_some_and(|v| v.channel_id == channel && v.screen)));
    });
    set_timeout(move || connect(channel, false), std::time::Duration::from_millis(800));
}

pub fn leave() {
    let s = store();
    if s.call.with_untracked(|c| c.channel.is_none()) {
        return;
    }
    hang_up_local();
    sound::play(Sound::Disconnect, s.settings.get_untracked().sounds);
    spawn_local(async {
        let _ = api::act("DELETE", "/api/voice").await;
    });
}

/// Drop the media without telling the server (it already knows, or we're signing out).
pub fn hang_up_local() {
    js_leave();
    poll_stop();
    conn().set(None);
    let s = store();
    let me = s.me_id();
    s.call.update(|c| {
        let (muted, deafened) = (c.muted, c.deafened);
        *c = Call { muted, deafened, ..Default::default() };
    });
    s.voice.update(|v| {
        v.remove(&me);
    });
    tracks_version().update(|v| *v += 1);
}

fn push_state() {
    let c = store().call.get_untracked();
    if c.channel.is_none() {
        return;
    }
    let body = VoiceUpdate { muted: Some(c.muted), deafened: Some(c.deafened), video: Some(c.video), screen: Some(c.screen), watching: Some(c.watched.into_iter().collect()) };
    spawn_local(async move {
        let _: Result<(), _> = api::call("PATCH", "/api/voice", &body).await;
    });
}

/// Start or stop receiving someone's screen share; the server forwards nothing until you watch.
pub fn set_watch(user: Id, on: bool) {
    let mut changed = false;
    store().call.update(|c| {
        changed = if on { c.watched.insert(user) } else { c.watched.remove(&user) };
        if !on && c.popped.as_deref() == Some(&format!("{user}:screen")) {
            c.popped = None;
            pop_in();
        }
    });
    if changed {
        push_state();
    }
}

/// Moderators: mute or unmute someone for everyone in the call.
pub fn server_mute(space: Id, user: Id, on: bool) {
    spawn_local(async move {
        if let Err(e) = api::act(if on { "PUT" } else { "DELETE" }, &format!("/api/spaces/{space}/voice/{user}/mute")).await {
            store().error(e);
        }
    });
}

/// Moderators: drop someone from the call.
pub fn disconnect_user(space: Id, user: Id) {
    spawn_local(async move {
        if let Err(e) = api::act("DELETE", &format!("/api/spaces/{space}/voice/{user}")).await {
            store().error(e);
        }
    });
}

/// How many people in the call are watching `user`'s screen.
pub fn watchers(channel: Id, user: Id) -> usize {
    store().voice_in(channel).iter().filter(|v| v.watching.contains(&user)).count()
}

/// Did `new` start (Some(true)) or stop (Some(false)) sharing their screen? Joining isn't starting.
pub fn screen_change(old: Option<&VoiceState>, new: &VoiceState) -> Option<bool> {
    let was = old.is_some_and(|o| o.screen);
    (was != new.screen && (old.is_some() || new.screen)).then_some(new.screen)
}

/// Did `new` just start watching `me` (they weren't before, or are newly in the call)?
pub fn began_watching(old: Option<&VoiceState>, new: &VoiceState, me: Id) -> bool {
    new.watching.contains(&me) && !old.is_some_and(|o| o.watching.contains(&me))
}

/// Someone else in your call started or stopped sharing: open it, or tell you.
pub fn state_changed(old: Option<VoiceState>, new: &VoiceState) {
    let s = store();
    let me = s.me_id();
    let channel = new.channel_id;
    if new.user_id == me || s.call.with_untracked(|c| c.channel != Some(channel)) {
        return;
    }
    let user = new.user_id;
    if began_watching(old.as_ref(), new, me) && s.call.with_untracked(|c| c.screen) {
        sound::play(Sound::Watching, s.settings.get_untracked().sounds);
    }
    match screen_change(old.as_ref(), new) {
        Some(true) => {
            let st = s.settings.get_untracked();
            if st.auto_watch {
                set_watch(user, true);
            }
            if st.stream_alerts {
                let text = crate::i18n::text("notify.stream", &[("name", &s.name(user, None)), ("channel", &s.channel(channel).map(|c| s.channel_title(&c)).unwrap_or_default())]);
                s.toast_with(text.clone(), false, crate::i18n::text("voice.watch", &[]), move || watch(channel, user, "screen"));
                if !s.focused.get_untracked() {
                    crate::desktop::notify(&text, "", Some(channel));
                }
            }
        }
        Some(false) => set_watch(user, false),
        None => {}
    }
}

pub fn toggle_mute() {
    let s = store();
    let sounds = s.settings.get_untracked().sounds;
    s.call.update(|c| {
        if c.deafened {
            // Unmuting while deafened undeafens too, like Discord.
            c.deafened = false;
            c.muted = false;
        } else {
            c.muted = !c.muted;
        }
    });
    let c = s.call.get_untracked();
    js_deafened(c.deafened);
    js_muted(c.muted);
    sound::play(if c.muted { Sound::Mute } else { Sound::Unmute }, sounds);
    push_state();
}

pub fn toggle_deafen() {
    let s = store();
    let sounds = s.settings.get_untracked().sounds;
    s.call.update(|c| {
        c.deafened = !c.deafened;
        if c.deafened {
            c.muted = true;
        } else {
            c.muted = false;
        }
    });
    let c = s.call.get_untracked();
    js_deafened(c.deafened);
    js_muted(c.muted);
    sound::play(if c.deafened { Sound::Mute } else { Sound::Unmute }, sounds);
    push_state();
}

pub fn toggle_camera() {
    let s = store();
    let on = !s.call.with_untracked(|c| c.video);
    spawn_local(async move {
        match js_camera(on).await {
            Ok(v) => {
                s.call.update(|c| c.video = v.as_bool().unwrap_or(false));
                push_state();
            }
            Err(_) => s.toast(crate::i18n::text("voice.camera_failed", &[]), true),
        }
    });
}

pub fn toggle_screen() {
    share_screen(!store().call.with_untracked(|c| c.screen));
}

#[derive(Debug, PartialEq)]
enum ShareFailure {
    /// The picker was closed (or the share refused): nothing to say.
    Cancelled,
    /// The system wouldn't capture the computer's sound, so the whole share failed.
    Sound,
    Other,
}

fn share_failure(name: &str, message: &str) -> ShareFailure {
    match (name, message) {
        ("NotAllowedError", _) => ShareFailure::Cancelled,
        (_, "screen_audio") => ShareFailure::Sound,
        _ => ShareFailure::Other,
    }
}

/// Start (or, while live, redo: the picker opens again) or stop the screen share.
pub fn share_screen(on: bool) {
    share(on, false);
}

fn share(on: bool, no_sound: bool) {
    let s = store();
    spawn_local(async move {
        match js_screen(on, no_sound).await {
            Ok(v) => {
                let sharing = v.as_bool().unwrap_or(false);
                s.call.update(|c| {
                    let was = c.screen;
                    c.screen = sharing;
                    if sharing && !was {
                        c.focus = Some(format!("{}:screen", s.me_id()));
                    }
                });
                push_state();
            }
            Err(e) => {
                let field = |k: &str| js_sys::Reflect::get(&e, &k.into()).ok().and_then(|v| v.as_string()).unwrap_or_default();
                match share_failure(&field("name"), &field("message")) {
                    ShareFailure::Cancelled => {}
                    ShareFailure::Sound => s.toast_with(i18n::text("share.sound_failed", &[]), true,
                        i18n::text("share.without_sound", &[]), || share(true, true)),
                    ShareFailure::Other => s.toast(i18n::text("share.failed", &[("why", &field("name"))]), true),
                }
            }
        }
    });
}

pub fn set_ptt_mode(on: bool) {
    js_ptt_mode(on);
}

pub fn ptt(down: bool) {
    let s = store();
    if s.call.with_untracked(|c| c.ptt_down) == down {
        return;
    }
    s.call.update(|c| c.ptt_down = down);
    js_ptt(down);
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Device {
    pub kind: String,
    pub id: String,
    pub label: String,
}

pub async fn devices() -> Vec<Device> {
    js_devices().await.as_string().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn apply_devices() {
    let s = store();
    let p = s.prefs.get_untracked();
    spawn_local(async move {
        js_set_devices(&p.input, &p.output, noise_mode(&p), p.echo_cancellation, p.auto_gain).await;
        if js_set_camera_device(&p.camera).await.is_err() {
            s.toast(crate::i18n::text("voice.camera_switch_failed", &[]), true);
        }
    });
}

/// Change the voice prefs and make it so: save, switch devices, the input mode and the keybinds.
pub fn update_prefs(f: impl FnOnce(&mut crate::store::VoicePrefs)) {
    let s = store();
    s.prefs.update(|p| f(p));
    s.save_prefs();
    apply_devices();
    set_ptt_mode(s.prefs.with_untracked(|p| p.push_to_talk));
    crate::desktop::sync_keybinds();
}

/// Start a call in a DM: ring the others and join it; `video` turns the camera on once the call is up.
pub fn call_dm(channel: Id, video: bool) {
    spawn_local(async move {
        match api::act("POST", &format!("/api/channels/{channel}/ring")).await {
            Err(e) if e.code.as_deref() == Some("call_closed") => store().error(e),
            _ => {
                join(channel);
                if video {
                    let up = move || store().call.with_untracked(|c| c.channel == Some(channel) && !c.video);
                    set_timeout(move || if up() { toggle_camera() }, std::time::Duration::from_millis(1500));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_failures_are_told_apart() {
        // Cancelling the picker stays silent; Windows refusing the computer's sound must not look like a cancel.
        assert_eq!(share_failure("NotAllowedError", "Permission denied"), ShareFailure::Cancelled);
        assert_eq!(share_failure("Error", "screen_audio"), ShareFailure::Sound);
        assert_eq!(share_failure("NotReadableError", "Could not start video source"), ShareFailure::Other);
        assert_eq!(share_failure("AbortError", ""), ShareFailure::Other);
    }

    #[test]
    fn app_wide_signals_outlive_whoever_reads_them_first() {
        // The voice card's status line is often the first to read these; when it redraws, its owner is disposed.
        // That mustn't take the signals along (it left the status line stuck on "Online" in 0.15.0).
        let owner = Owner::new();
        owner.with(|| {
            conn().get_untracked();
            tracks_version().get_untracked();
            crate::presets::devices().get_untracked();
            crate::overlay::toasts().get_untracked();
            crate::overlay::unlocked().get_untracked();
            crate::overlay::supported().get_untracked();
        });
        owner.cleanup();
        assert!(conn().get_untracked().is_none());
        assert_eq!(tracks_version().get_untracked(), 0);
        assert!(crate::presets::devices().with_untracked(|d| d.is_empty()));
        assert!(crate::overlay::toasts().with_untracked(|t| t.is_empty()));
        assert!(!crate::overlay::unlocked().get_untracked());
        assert!(!crate::overlay::supported().get_untracked());
    }

    fn vs(screen: bool) -> VoiceState {
        VoiceState { user_id: 2, channel_id: 1, screen, ..Default::default() }
    }

    #[test]
    fn began_watching_me() {
        let w = |watching: Vec<Id>| VoiceState { user_id: 2, channel_id: 1, watching, ..Default::default() };
        assert!(began_watching(Some(&w(vec![])), &w(vec![1]), 1));
        assert!(!began_watching(Some(&w(vec![1])), &w(vec![1]), 1), "only when it starts");
        assert!(!began_watching(Some(&w(vec![])), &w(vec![3]), 1));
        assert!(began_watching(None, &w(vec![1]), 1), "rejoined while watching");
    }

    #[test]
    fn screen_changes() {
        assert_eq!(screen_change(Some(&vs(false)), &vs(true)), Some(true));
        assert_eq!(screen_change(Some(&vs(true)), &vs(false)), Some(false));
        assert_eq!(screen_change(Some(&vs(true)), &vs(true)), None);
        assert_eq!(screen_change(None, &vs(false)), None, "joining isn't sharing");
    }

    #[test]
    fn gains_per_person() {
        let mut st = crate::store::Settings::default();
        st.user_volumes.insert(7, 140);
        st.stream_volumes.insert(7, 80);
        st.user_volumes.insert(9, 250);
        st.local_mutes.push(8);
        let g = gains(&st, &[7, 8].into(), &[7, 8, 9]);
        assert_eq!((g["7:mic"], g["7:screen_audio"]), (1.4, 0.8));
        assert_eq!((g["8:mic"], g["8:screen_audio"]), (0.0, 0.0), "muted for you: voice and stream");
        assert_eq!(g["9:mic"], 2.0, "capped at 200%");
        assert_eq!(g["9:screen_audio"], 0.0, "a stream you don't watch stays silent (old servers forward it anyway)");
    }

    #[test]
    fn quality_bands() {
        assert_eq!(quality(99.0, 0.9), Quality::Good);
        assert_eq!(quality(100.0, 0.0), Quality::Fair);
        assert_eq!(quality(50.0, 1.0), Quality::Fair);
        assert_eq!(quality(249.0, 4.9), Quality::Fair);
        assert_eq!(quality(250.0, 0.0), Quality::Poor);
        assert_eq!(quality(20.0, 5.0), Quality::Poor);
    }
}
