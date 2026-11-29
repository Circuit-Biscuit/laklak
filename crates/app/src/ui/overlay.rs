//! The in-game overlay window (desktop app, Settings › Overlay). The same app bundle runs in it; `main.rs` mounts
//! `OverlayApp` there instead of the app. It only shows what the main window sends (`crate::overlay`): your call
//! and your DM and @mention toasts, over a game. Unlocked (the unlock key), it takes the mouse: mute, deafen,
//! leave, drag the boxes, open a message. It has no store, no gateway and no media.

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use super::icons::Icon;
use crate::overlay::{OverlayState, Person};
use crate::{desktop, util};

/// Margin of a box in its corner, in px.
const EDGE: &str = "16px";

/// (right, bottom) for a corner name; anything unknown is top left.
fn sides(corner: &str) -> (bool, bool) {
    match corner {
        "tr" => (true, false),
        "bl" => (false, true),
        "br" => (true, true),
        _ => (false, false),
    }
}

/// CSS position of a box: in its corner, or at a dragged point (fractions of the screen). A box is anchored by its
/// own corner, so a bottom-right box grows up and to the left.
pub(crate) fn anchor_style(corner: &str, at: Option<(f64, f64)>) -> String {
    let (right, bottom) = sides(corner);
    let (h, v) = (if right { "right" } else { "left" }, if bottom { "bottom" } else { "top" });
    match at {
        None => format!("{h}:{EDGE};{v}:{EDGE}"),
        Some((x, y)) => {
            let x = if right { 1.0 - x } else { x };
            let y = if bottom { 1.0 - y } else { y };
            format!("{h}:{:.2}%;{v}:{:.2}%", x * 100.0, y * 100.0)
        }
    }
}

/// The point a box at `rect` (left, top, right, bottom in px) is anchored by, as fractions of `view` (width, height).
pub(crate) fn anchor_point(corner: &str, rect: (f64, f64, f64, f64), view: (f64, f64)) -> (f64, f64) {
    let (right, bottom) = sides(corner);
    let x = if right { rect.2 } else { rect.0 };
    let y = if bottom { rect.3 } else { rect.1 };
    ((x / view.0).clamp(0.0, 1.0), (y / view.1).clamp(0.0, 1.0))
}

/// A click for the main window (see `crate::overlay::parse_action`).
fn send(action: String) {
    wasm_bindgen_futures::spawn_local(async move {
        desktop::invoke("overlay_action", &serde_json::json!({ "action": action }).to_string()).await;
    });
}

fn unlock(on: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        desktop::invoke("overlay_unlock", &serde_json::json!({ "on": on }).to_string()).await;
    });
}

/// Dragging a box while unlocked: where it is now (before the main window has saved it).
#[derive(Clone, Copy)]
struct Drag {
    /// Pointer and box rect at the start.
    from: (f64, f64),
    rect: (f64, f64, f64, f64),
}

#[component]
pub fn OverlayApp() -> impl IntoView {
    if let Some(html) = util::window().document().and_then(|d| d.document_element()) {
        let _ = html.class_list().add_1("overlay");
    }
    let state = RwSignal::new(OverlayState::default());
    let unlocked = RwSignal::new(false);
    // A dragged box's point until the main window's state has it (call box, message box).
    let moved: [RwSignal<Option<(f64, f64)>>; 2] = [RwSignal::new(None), RwSignal::new(None)];
    let set_state = move |st: OverlayState| {
        for (m, at) in moved.iter().zip([st.call_at, st.msg_at]) {
            if m.get_untracked().is_some() && m.get_untracked() == at {
                m.set(None);
            }
        }
        state.set(st);
    };
    let cb = Closure::<dyn FnMut(String)>::new(move |p: String| {
        if let Ok(st) = serde_json::from_str(&p) {
            set_state(st);
        }
    });
    desktop::listen("overlay_state", &cb);
    cb.forget();
    let cb = Closure::<dyn FnMut(String)>::new(move |p: String| {
        let on = p == "true";
        unlocked.set(on);
        if !on {
            moved.iter().for_each(|m| m.set(None));
        }
    });
    desktop::listen("overlay_unlocked", &cb);
    cb.forget();
    wasm_bindgen_futures::spawn_local(async move {
        let r = desktop::invoke("overlay_ready", "{}").await;
        let json = js_sys::JSON::stringify(&r).ok().and_then(|s| s.as_string()).unwrap_or_default();
        if let Ok(st) = serde_json::from_str(&json) {
            set_state(st);
        }
    });
    let _ = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" && unlocked.get_untracked() {
            unlock(false);
        }
    });

    // The overlay has no i18n context: its text comes in the language the main window sends.
    let t = move |key: &str, args: &[(&str, &str)]| state.with(|s| laklak_proto::i18n::text(&s.lang, key, args).unwrap_or_default());
    let style = move || {
        state.with(|s| {
            let scale = match s.size.as_str() {
                "s" => 0.85,
                "l" => 1.25,
                _ => 1.0,
            };
            format!("--ov-alpha:{};--ov-scale:{scale}", 1.0 - f64::from(s.see_through.min(80)) / 100.0)
        })
    };
    let pill = move || t("overlay.unlocked", &[("key", &desktop::combo_label(&state.with(|s| s.key.clone())))]);

    let call_box = move || {
        let people = move || {
            state.with(|s| {
                let only = s.only_talking && !unlocked.get();
                s.call.iter().filter(|p| !only || p.talking).map(|p| p.id).collect::<Vec<_>>()
            })
        };
        let person = move |id| state.with(|s| s.call.iter().find(|p| p.id == id).cloned().unwrap_or_default());
        let muted = move || state.with(|s| s.muted);
        let deafened = move || state.with(|s| s.deafened);
        view! {
            <DragBox state unlocked moved=moved[0] call=true>
                <For each=people key=|id| *id let:id>
                    <div class="ov-row">
                        <Avatar person=Signal::derive(move || person(id))/>
                        <span class="grow">{move || person(id).name}</span>
                        {move || person(id).muted.then(|| view! {
                            <span class="ov-mic" title=t("overlay.muted", &[]) aria-label=t("overlay.muted", &[])><Icon name="mic-off" size=16/></span>
                        })}
                    </div>
                </For>
                <Show when=move || unlocked.get()>
                    <div class="ov-btns">
                        {move || {
                            let (icon, class, key) = if muted() { ("mic-off", "ov-btn off", "overlay.unmute") } else { ("mic", "ov-btn on", "overlay.mute") };
                            view! { <button class=class title=t(key, &[]) aria-label=t(key, &[]) on:click=|_| send("toggle_mute".into())><Icon name=icon size=18/></button> }
                        }}
                        {move || {
                            let (icon, class, key) = if deafened() { ("headphones-off", "ov-btn off", "overlay.undeafen") } else { ("headphones", "ov-btn on", "overlay.deafen") };
                            view! { <button class=class title=t(key, &[]) aria-label=t(key, &[]) on:click=|_| send("toggle_deafen".into())><Icon name=icon size=18/></button> }
                        }}
                        <button class="ov-btn leave" title=move || t("call.leave", &[]) aria-label=move || t("call.leave", &[]) on:click=|_| send("leave_call".into())>
                            <Icon name="hangup" size=18/>
                        </button>
                    </div>
                </Show>
            </DragBox>
        }
    };

    let toast_box = move || {
        let ids = move || state.with(|s| s.toasts.iter().map(|t| t.id).collect::<Vec<_>>());
        let toast = move |id| state.with(|s| s.toasts.iter().find(|t| t.id == id).cloned().unwrap_or_default());
        view! {
            <DragBox state unlocked moved=moved[1] call=false>
                <For each=ids key=|id| *id let:id>
                    <div class="ov-toast">
                        <Avatar person=Signal::derive(move || {
                            let t = toast(id);
                            Person { id: t.author, name: t.name, avatar: t.avatar, ..Default::default() }
                        })/>
                        <div class="grow">
                            <div><b>{move || toast(id).name}</b>" "<span class="ov-place">{move || toast(id).place}</span></div>
                            <div class="ov-line">{move || toast(id).line}</div>
                            <Show when=move || unlocked.get()>
                                <button class="ov-open" on:click=move |_| {
                                    let x = toast(id);
                                    send(format!("open:{}:{}", x.channel, x.message));
                                }>{move || t("overlay.open", &[])}</button>
                            </Show>
                        </div>
                    </div>
                </For>
            </DragBox>
        }
    };

    view! {
        <div class="app dark grad grad-splash ov-root" class:unlocked=move || unlocked.get() style=style>
            <Show when=move || unlocked.get()>
                <div class="ov-dim"></div>
                <div class="ov-pill"><Icon name="lock" size=16/><span>{pill}</span></div>
            </Show>
            <Show when=move || state.with(|s| !s.call.is_empty())>{call_box}</Show>
            <Show when=move || state.with(|s| !s.toasts.is_empty())>{toast_box}</Show>
        </div>
    }
}

#[component]
fn Avatar(person: Signal<Person>) -> impl IntoView {
    move || {
        let p = person.get();
        match p.avatar {
            Some(src) => view! { <img class="ov-av" class:talk=p.talking src=src alt=""/> }.into_any(),
            None => view! {
                <span class="ov-av" class:talk=p.talking style=format!("background:{}", util::avatar_color(p.id))>{util::initials(&p.name)}</span>
            }
            .into_any(),
        }
    }
}

/// A box in its corner (or where it was dragged); unlocked, it can be dragged to a new place.
#[component]
fn DragBox(state: RwSignal<OverlayState>, unlocked: RwSignal<bool>, moved: RwSignal<Option<(f64, f64)>>, call: bool, children: Children) -> impl IntoView {
    let corner = move || state.with(|s| if call { s.call_corner.clone() } else { s.msg_corner.clone() });
    let at = move || moved.get().or_else(|| state.with(|s| if call { s.call_at } else { s.msg_at }));
    let drag: StoredValue<Option<Drag>> = StoredValue::new(None);
    let down = move |e: ev::PointerEvent| {
        let target = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        if !unlocked.get_untracked() || target.is_some_and(|t| t.closest("button").ok().flatten().is_some()) {
            return;
        }
        let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let _ = el.set_pointer_capture(e.pointer_id());
        let r = el.get_bounding_client_rect();
        drag.set_value(Some(Drag { from: (f64::from(e.client_x()), f64::from(e.client_y())), rect: (r.left(), r.top(), r.right(), r.bottom()) }));
    };
    let mv = move |e: ev::PointerEvent| {
        let Some(d) = drag.get_value() else { return };
        let (dx, dy) = (f64::from(e.client_x()) - d.from.0, f64::from(e.client_y()) - d.from.1);
        let w = util::window();
        let view = (w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1.0), w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(1.0));
        moved.set(Some(anchor_point(&corner(), (d.rect.0 + dx, d.rect.1 + dy, d.rect.2 + dx, d.rect.3 + dy), view)));
    };
    let up = move |_: ev::PointerEvent| {
        if drag.get_value().is_some()
            && let Some((x, y)) = moved.get_untracked()
        {
            send(format!("move:{}:{x}:{y}", if call { "call" } else { "msg" }));
        }
        drag.set_value(None);
    };
    view! {
        <div class="ov-box" style=move || anchor_style(&corner(), at()) on:pointerdown=down on:pointermove=mv on:pointerup=up on:pointercancel=up>
            <div class="ov-in">{children()}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors() {
        assert_eq!(anchor_style("tl", None), "left:16px;top:16px");
        assert_eq!(anchor_style("br", None), "right:16px;bottom:16px");
        assert_eq!(anchor_style("zz", None), "left:16px;top:16px");
        assert_eq!(anchor_style("br", Some((0.75, 0.5))), "right:25.00%;bottom:50.00%");
        assert_eq!(anchor_style("tr", Some((0.9, 0.1))), "right:10.00%;top:10.00%");
        assert_eq!(anchor_point("br", (100.0, 100.0, 300.0, 400.0), (1000.0, 800.0)), (0.3, 0.5));
        assert_eq!(anchor_point("tl", (-50.0, 10.0, 100.0, 60.0), (1000.0, 100.0)), (0.0, 0.1));
    }
}
