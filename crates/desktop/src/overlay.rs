//! The in-game overlay (Settings › Overlay): a second window, see-through and click-through, always on top, that
//! shows your call and your DMs and @mentions over a borderless or windowed game. It never touches the game.
//!
//! The main window owns everything the overlay shows and sends it here (`overlay_set`). This side reads only
//! `enabled`, `visible` and `key` from it and passes the rest on to the overlay page (`overlay_state`). The unlock
//! key is a global hotkey, registered only while the overlay shows, so other apps get the key the rest of the time.
//!
//! Threads: every command here is async and the hotkey handler hands off to the async runtime, so the lock below is
//! never taken on the main thread. Window calls made under it wait for the main thread, which never waits for us.

use std::str::FromStr;
use std::sync::Mutex;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

const LABEL: &str = "overlay";

#[derive(Default)]
struct State {
    /// The last state from the main window.
    last: Option<Value>,
    /// The overlay page has loaded.
    ready: bool,
    shown: bool,
    unlocked: bool,
    /// The unlock combo registered now, and one another app holds (not tried again until the overlay hides).
    key: Option<String>,
    failed: Option<String>,
}

#[derive(Default)]
pub struct Overlay(Mutex<State>);

/// Linux only lets an app keep a window above a game under X11. `GDK_BACKEND` is a list ("x11,wayland"); its first
/// entry wins.
pub fn is_wayland(session: Option<&str>, wayland_display: bool, gdk_backend: Option<&str>) -> bool {
    let gdk = gdk_backend.and_then(|b| b.split(',').next()).map(str::trim);
    gdk != Some("x11") && (session == Some("wayland") || wayland_display)
}

#[tauri::command]
pub async fn overlay_supported() -> bool {
    let var = |k| std::env::var(k).ok();
    !cfg!(target_os = "linux") || !is_wayland(var("XDG_SESSION_TYPE").as_deref(), var("WAYLAND_DISPLAY").is_some(), var("GDK_BACKEND").as_deref())
}

/// The main window's overlay state. The window exists while the setting is on (built hidden, so the first toast
/// isn't held up by a page load). Returns the unlock combo while another app holds it.
#[tauri::command]
pub async fn overlay_set(app: AppHandle, state: Value) -> Option<String> {
    let o = app.state::<Overlay>();
    let mut st = o.0.lock().ok()?;
    let enabled = state.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    st.last = Some(state.clone());
    match window(&app) {
        None if enabled => {
            let conf = app.config().app.windows.iter().find(|w| w.label == LABEL)?.clone();
            let w = WebviewWindowBuilder::from_config(&app, &conf).ok()?.build().ok()?;
            let _ = w.set_ignore_cursor_events(true);
        }
        Some(w) if !enabled => {
            st.shown = false;
            set_unlocked(&app, &mut st, false);
            unregister(&app, &mut st);
            let _ = w.destroy();
            *st = State { last: st.last.take(), ..Default::default() };
            return None;
        }
        _ => {}
    }
    let _ = app.emit_to(LABEL, "overlay_state", &state);
    apply(&app, &mut st)
}

/// The overlay page has mounted and listens: it gets the last state as an event, under the lock, so a newer
/// `overlay_set` can't arrive before it.
#[tauri::command]
pub async fn overlay_ready(app: AppHandle) {
    let o = app.state::<Overlay>();
    let Ok(mut st) = o.0.lock() else { return };
    st.ready = true;
    if let Some(last) = &st.last {
        let _ = app.emit_to(LABEL, "overlay_state", last);
    }
    apply(&app, &mut st);
}

#[tauri::command]
pub async fn overlay_unlock(app: AppHandle, on: bool) {
    let o = app.state::<Overlay>();
    if let Ok(mut st) = o.0.lock()
        && (st.shown || !on)
    {
        set_unlocked(&app, &mut st, on);
    }
}

/// A click in the overlay, for the main window ("toggle_mute", "open:<channel>:<message>", …). Opening a message
/// locks the overlay and brings Laklak forward.
#[tauri::command]
pub async fn overlay_action(app: AppHandle, action: String) {
    if action.starts_with("open:") {
        if let Ok(mut st) = app.state::<Overlay>().0.lock() {
            set_unlocked(&app, &mut st, false);
        }
        crate::show(&app);
    }
    let _ = app.emit_to("main", "overlay_action", action);
}

/// Alt+F4 on the unlocked overlay: it stays (the main window owns it) and locks, giving the game its mouse back.
pub fn close_requested(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(mut st) = app.state::<Overlay>().0.lock() {
            set_unlocked(&app, &mut st, false);
        }
    });
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Show or hide the window as the state says, and hold the unlock key only while it shows.
fn apply(app: &AppHandle, st: &mut State) -> Option<String> {
    let Some(w) = window(app) else {
        // The window went away without us (it can't, but then nothing may stay held).
        st.shown = false;
        st.unlocked = false;
        unregister(app, st);
        return None;
    };
    let last = st.last.as_ref();
    let visible = last.and_then(|v| v.get("visible")).and_then(Value::as_bool).unwrap_or(false);
    let key = last.and_then(|v| v.get("key")).and_then(Value::as_str).unwrap_or_default().to_string();
    if !(st.ready && visible) {
        // Hiding always locks first: no invisible window keeps the mouse.
        if st.shown {
            st.shown = false;
            set_unlocked(app, st, false);
            let _ = w.hide();
        }
        unregister(app, st);
        return None;
    }
    // Cover the game's monitor: the one the window in front is on. While Laklak itself is in front the overlay stays
    // where it is (on first show: the main window's monitor).
    let mut target = game_monitor();
    if target.is_none() && !st.shown {
        let main = crate::main_window(app).and_then(|m| m.current_monitor().ok().flatten());
        target = main.or_else(|| w.primary_monitor().ok().flatten()).map(|m| (*m.position(), *m.size()));
    }
    if let Some((pos, size)) = target
        && (w.outer_position().ok() != Some(pos) || w.outer_size().ok() != Some(size))
    {
        let _ = w.set_position(pos);
        let _ = w.set_size(size);
    }
    if !st.shown {
        // Spike decision S: show() leaves the game focused, so the window really hides and shows.
        let _ = w.show();
        st.shown = true;
    }
    if st.key.as_deref() != Some(&key) && st.failed.as_deref() != Some(&key) {
        unregister(app, st);
        let handler = |app: &AppHandle, _: &Shortcut, ev: ShortcutEvent| {
            if ev.state() == ShortcutState::Pressed {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { toggle_unlock(&app) });
            }
        };
        if Shortcut::from_str(&key).is_ok_and(|s| app.global_shortcut().on_shortcut(s, handler).is_ok()) {
            st.key = Some(key);
        } else {
            st.failed = Some(key);
        }
    }
    st.failed.clone()
}

/// The position and size of the monitor the window in front is on, unless that window is Laklak's (Windows only).
#[cfg(windows)]
fn game_monitor() -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if fg.is_invalid() || pid == 0 || pid == std::process::id() {
            return None;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONULL), &mut info).as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        let size = tauri::PhysicalSize::new((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        Some((tauri::PhysicalPosition::new(r.left, r.top), size))
    }
}

#[cfg(not(windows))]
fn game_monitor() -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    None
}

fn unregister(app: &AppHandle, st: &mut State) {
    if let Some(s) = st.key.take().and_then(|k| Shortcut::from_str(&k).ok()) {
        let _ = app.global_shortcut().unregister(s);
    }
    st.failed = None;
}

fn toggle_unlock(app: &AppHandle) {
    if let Ok(mut st) = app.state::<Overlay>().0.lock()
        && st.shown
    {
        let on = !st.unlocked;
        set_unlocked(app, &mut st, on);
    }
}

/// Unlocked, the overlay takes the mouse and the keyboard (Esc); locked, clicks and keys go to the game again.
fn set_unlocked(app: &AppHandle, st: &mut State, on: bool) {
    let Some(w) = window(app) else { return };
    if st.unlocked == on {
        return;
    }
    st.unlocked = on;
    let _ = w.set_ignore_cursor_events(!on);
    let _ = w.set_focusable(on);
    if on {
        let _ = w.set_focus();
    } else if st.shown {
        // Spike decision L: the game only gets the keyboard back when the window hides and shows again.
        let _ = w.hide();
        let _ = w.show();
    }
    let _ = app.emit("overlay_unlocked", on);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_detection() {
        assert!(is_wayland(Some("wayland"), false, None));
        assert!(is_wayland(None, true, None));
        assert!(!is_wayland(Some("wayland"), true, Some("x11")));
        assert!(!is_wayland(Some("x11"), false, None));
        assert!(!is_wayland(None, false, None));
        assert!(!is_wayland(Some("wayland"), true, Some("x11,wayland")), "GDK_BACKEND is a list, the first wins");
        assert!(is_wayland(Some("wayland"), true, Some("wayland,x11")));
    }
}
