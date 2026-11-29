//! In-game overlay, main-window side (desktop app; Settings › Overlay). The main window owns everything the overlay
//! shows: one `OverlayState` goes to the shell on every change (`overlay_set`), and the shell passes it on to the
//! overlay window (`ui::overlay`). Clicks there come back as `overlay_action` strings.

use std::cell::{Cell, RefCell};

use leptos::prelude::*;
use laklak_proto::Id;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::store::{Settings, store};
use crate::{api, desktop, i18n, util};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: Id,
    pub name: String,
    pub avatar: Option<String>,
    pub talking: bool,
    pub muted: bool,
}

/// A DM or @mention shown in the overlay for 5 s.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MsgToast {
    pub id: u32,
    pub channel: Id,
    pub message: Id,
    pub author: Id,
    pub name: String,
    pub avatar: Option<String>,
    /// "in #general" or "Direct message".
    pub place: String,
    pub line: String,
}

/// What the overlay shows. The shell reads only `enabled`, `visible` and `key`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OverlayState {
    pub enabled: bool,
    pub visible: bool,
    /// The unlock combo, e.g. "Shift+F1".
    pub key: String,
    pub lang: String,
    pub call: Vec<Person>,
    pub only_talking: bool,
    pub muted: bool,
    pub deafened: bool,
    pub toasts: Vec<MsgToast>,
    pub call_corner: String,
    pub msg_corner: String,
    pub call_at: Option<(f64, f64)>,
    pub msg_at: Option<(f64, f64)>,
    pub size: String,
    pub see_through: u8,
}

/// `call` is (people, muted, deafened) while you're in a call. Shows while you're in a call or a toast is up, and
/// never while Laklak itself is in front.
pub fn build(st: &Settings, supported: bool, call: Option<(Vec<Person>, bool, bool)>, toasts: &[MsgToast], laklak_focused: bool, key: &str, lang: &str) -> OverlayState {
    if !(supported && st.overlay) {
        return OverlayState::default();
    }
    let call_on = st.overlay_call != "off";
    let in_call = call.is_some();
    let (people, muted, deafened) = call.unwrap_or_default();
    let toasts = if st.overlay_messages { toasts.to_vec() } else { vec![] };
    OverlayState {
        enabled: true,
        visible: !laklak_focused && ((in_call && call_on) || !toasts.is_empty()),
        key: key.into(),
        lang: lang.into(),
        call: if call_on { people } else { vec![] },
        only_talking: st.overlay_call == "talking",
        muted,
        deafened,
        toasts,
        call_corner: st.overlay_call_corner.clone(),
        msg_corner: st.overlay_msg_corner.clone(),
        call_at: st.overlay_call_at,
        msg_at: st.overlay_msg_at,
        size: st.overlay_size.clone(),
        see_through: st.overlay_see_through,
    }
}

/// A click in the overlay.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// "toggle_mute", "toggle_deafen" or "leave_call", run like the keybinds.
    Keybind(String),
    /// Channel, message.
    Open(Id, Id),
    /// A box dragged to this anchor point (fractions of the screen).
    Move { call: bool, x: f64, y: f64 },
}

pub fn parse_action(a: &str) -> Option<Action> {
    let frac = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
    match a.split(':').collect::<Vec<_>>()[..] {
        ["toggle_mute" | "toggle_deafen" | "leave_call"] => Some(Action::Keybind(a.into())),
        ["open", c, m] => Some(Action::Open(c.parse().ok()?, m.parse().ok()?)),
        ["move", which @ ("call" | "msg"), x, y] => Some(Action::Move { call: which == "call", x: frac(x)?, y: frac(y)? }),
        _ => None,
    }
}

pub fn toasts() -> ArcRwSignal<Vec<MsgToast>> {
    thread_local! { static V: ArcRwSignal<Vec<MsgToast>> = ArcRwSignal::new(vec![]); }
    V.with(Clone::clone)
}

/// The overlay is unlocked (it has the mouse).
pub fn unlocked() -> ArcRwSignal<bool> {
    thread_local! { static V: ArcRwSignal<bool> = ArcRwSignal::new(false); }
    V.with(Clone::clone)
}

/// The shell can show an overlay here (not on Wayland).
pub fn supported() -> ArcRwSignal<bool> {
    thread_local! { static V: ArcRwSignal<bool> = ArcRwSignal::new(false); }
    V.with(Clone::clone)
}

/// The first non-blank line of a message, trimmed.
pub fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string()
}

/// A DM or @mention toast: newest last, at most 3, each for 5 s. None expires while the overlay is unlocked, so
/// "Open in Laklak" stays clickable.
pub fn push_toast(mut t: MsgToast) {
    let id = (js_sys::Math::random() * 1e9) as u32;
    t.id = id;
    toasts().update(|v| {
        v.push(t);
        let extra = v.len().saturating_sub(3);
        v.drain(..extra);
    });
    expire(id, 5000);
}

fn expire(id: u32, ms: u64) {
    set_timeout(
        move || {
            if unlocked().get_untracked() {
                expire(id, 1000);
            } else {
                toasts().update(|v| v.retain(|t| t.id != id));
            }
        },
        std::time::Duration::from_millis(ms),
    );
}

fn act(a: Action) {
    match a {
        Action::Keybind(k) => desktop::run_keybind(&k, true),
        Action::Open(c, m) => crate::store::jump_to(c, m),
        Action::Move { call, x, y } => store().update_settings(|st| {
            if call {
                st.overlay_call_at = Some((x, y));
            } else {
                st.overlay_msg_at = Some((x, y));
            }
        }),
    }
}

/// Main window, desktop app: follow the call, the toasts and the settings, and keep the shell up to date.
pub fn init() {
    // Born under the root owner (see `voice::tracks_version`).
    toasts();
    unlocked();
    supported();
    if !desktop::is_desktop() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async { supported().set(desktop::invoke("overlay_supported", "{}").await.as_bool().unwrap_or(false)) });
    let cb = Closure::<dyn FnMut(String)>::new(|p: String| unlocked().set(p == "true"));
    desktop::listen("overlay_unlocked", &cb);
    cb.forget();
    let cb = Closure::<dyn FnMut(String)>::new(|p: String| {
        if let Some(a) = parse_action(p.trim_matches('"')) {
            act(a);
        }
    });
    desktop::listen("overlay_action", &cb);
    cb.forget();
    let s = store();
    // Started into the tray, Laklak never got a blur and would count as in front, keeping the overlay hidden.
    if let Some(d) = util::window().document() {
        s.focused.set(d.has_focus().unwrap_or(true));
    }
    let state = Memo::new(move |_| {
        let call = s.call.with(|c| c.channel.map(|ch| (ch, c.muted, c.deafened, c.speaking.clone())));
        let call = call.map(|(ch, muted, deafened, speaking)| {
            let space = s.channel(ch).and_then(|c| c.space_id);
            let people = s
                .voice_in(ch)
                .into_iter()
                .map(|v| Person {
                    id: v.user_id,
                    name: s.name(v.user_id, space),
                    avatar: s.avatar(v.user_id, space).map(|a| api::url(&a)),
                    talking: speaking.contains(&v.user_id),
                    muted: v.muted || v.deafened || v.server_muted,
                })
                .collect();
            (people, muted, deafened)
        });
        let toasts = toasts().get();
        s.settings.with(|st| build(st, supported().get(), call, &toasts, s.focused.get(), &desktop::overlay_key(), i18n::current()))
    });
    Effect::new(move |_| send(state.get()));
}

thread_local! {
    static SENDING: Cell<bool> = const { Cell::new(false) };
    static NEXT: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
    static FAILED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// One `overlay_set` at a time, newest state last: concurrent calls could reach the shell out of order. A burst
/// (people talking) collapses into its newest state.
fn send(state: OverlayState) {
    NEXT.with(|n| *n.borrow_mut() = Some(state));
    if SENDING.with(|s| s.replace(true)) {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        while let Some(state) = NEXT.with(|n| n.borrow_mut().take()) {
            let r = desktop::invoke("overlay_set", &serde_json::json!({ "state": state }).to_string()).await;
            // Another app holds the unlock key: say so once per combo.
            if let Some(k) = r.as_string()
                && FAILED.with(|f| f.replace(k.clone())) != k
            {
                store().toast(i18n::text("desktop.keybind_conflict", &[("keys", &desktop::combo_label(&k))]), true);
            }
        }
        SENDING.with(|s| s.set(false));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Settings;
    use laklak_proto::Id;

    fn p(id: Id, talking: bool) -> Person {
        Person { id, name: format!("u{id}"), talking, ..Default::default() }
    }
    fn on() -> Settings {
        Settings { overlay: true, ..Default::default() }
    }

    #[test]
    fn build_visibility() {
        let call = || Some((vec![p(1, true), p(2, false)], false, false));
        let t = [MsgToast { id: 1, ..Default::default() }];
        assert!(!build(&Settings::default(), true, call(), &[], false, "k", "en").enabled);
        assert!(!build(&on(), false, call(), &[], false, "k", "en").enabled, "Wayland / web: no window");
        let s = build(&on(), true, call(), &[], false, "Shift+F1", "tr");
        assert!(s.enabled && s.visible && s.call.len() == 2 && s.key == "Shift+F1" && s.lang == "tr");
        assert!(!build(&on(), true, call(), &t, true, "k", "en").visible, "Laklak in front hides it");
        assert!(!build(&on(), true, None, &[], false, "k", "en").visible);
        assert!(build(&on(), true, None, &t, false, "k", "en").visible, "a toast alone shows it");
        let off = Settings { overlay_call: "off".into(), ..on() };
        let s = build(&off, true, call(), &[], false, "k", "en");
        assert!(!s.visible && s.call.is_empty());
        let quiet = Settings { overlay_messages: false, ..on() };
        assert!(build(&quiet, true, None, &t, false, "k", "en").toasts.is_empty());
        assert!(build(&Settings { overlay_call: "talking".into(), ..on() }, true, call(), &[], false, "k", "en").only_talking);
    }

    #[test]
    fn toast_text() {
        assert_eq!(first_line("one more round?
second line"), "one more round?");
        assert_eq!(first_line("

  hi  
x"), "hi");
        assert_eq!(first_line(""), "");
    }

    #[test]
    fn actions() {
        assert_eq!(parse_action("toggle_mute"), Some(Action::Keybind("toggle_mute".into())));
        assert_eq!(parse_action("open:12:34"), Some(Action::Open(12, 34)));
        assert_eq!(parse_action("move:msg:1.5:0.25"), Some(Action::Move { call: false, x: 1.0, y: 0.25 }));
        assert_eq!(parse_action("open:x:1"), None);
        assert_eq!(parse_action("rm -rf"), None);
    }
}
