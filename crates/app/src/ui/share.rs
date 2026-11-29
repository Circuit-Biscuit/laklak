//! The lit screen button: while you share, it opens a popover with share presets, the sound switch and the full
//! settings (Go Live). Built like the voice card's `PresetMenu`.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::call::PRESETS;
use super::icons::Icon;
use crate::store::{MenuItem, Modal, StreamPrefs, store};
use crate::voice;

/// "1080p · 15 fps"
pub fn preset_line(height: u32, fps: u32) -> String {
    if height == 0 { format!("Source · {fps} fps") } else { format!("{height}p · {fps} fps") }
}

/// The name of a saved preset: "My 1440p".
fn custom_name(p: &StreamPrefs) -> String {
    if p.height == 0 { "My Source".into() } else { format!("My {}p", p.height) }
}

/// The same look and feel, whatever the sound switch says.
fn same(a: &StreamPrefs, b: &StreamPrefs) -> bool {
    (a.height, a.fps, a.kbps, a.motion) == (b.height, b.fps, b.kbps, b.motion)
}

fn window_size() -> (f64, f64) {
    let w = crate::util::window();
    (
        w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(800.0),
        w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0),
    )
}

/// The Screen button: not sharing = choose how to share (Go Live); sharing = the share popover.
#[component]
pub fn ShareButton(class: &'static str, size: u32) -> impl IntoView {
    let s = store();
    let screen = move || s.call.with(|c| c.screen);
    let open = RwSignal::new(None::<(f64, f64)>);
    Effect::new(move |_| {
        if !screen() {
            open.set(None);
        }
    });
    let click = move |e: leptos::ev::MouseEvent| {
        if !screen() {
            return voice::screen_button();
        }
        if open.get_untracked().is_some() {
            return open.set(None);
        }
        let Some(b) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let r = b.get_bounding_client_rect();
        let (w, h) = window_size();
        // Opens upward: the button sits at the bottom of the screen.
        open.set(Some((r.left().min(w - 312.0).max(8.0), h - r.top() + 8.0)));
    };
    view! {
        <button class=class class:on=screen class:open=move || open.get().is_some()
            title=move || if screen() { "Your stream: quality, sound, stop" } else { "Share your screen" } on:click=click>
            <Icon name="screen" size=size/>
        </button>
        {move || open.get().map(|(x, bottom)| view! { <ShareMenu x bottom open/> })}
    }
}

#[component]
fn ShareMenu(x: f64, bottom: f64, open: RwSignal<Option<(f64, f64)>>) -> impl IntoView {
    let s = store();
    let close = move || open.set(None);
    let cur = move || s.prefs.with(|p| p.stream.clone());
    let pick = move |p: StreamPrefs| {
        s.prefs.update(|v| v.stream = StreamPrefs { audio: v.stream.audio, ..p });
        s.save_prefs();
        voice::apply_stream();
    };
    let root = NodeRef::<leptos::html::Div>::new();
    request_animation_frame(move || {
        if let Some(r) = root.get_untracked() {
            let _ = r.focus();
        }
    });
    let keys = move |e: leptos::ev::KeyboardEvent| {
        if e.key() == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            close();
        }
    };
    let watching = move || s.call.with(|c| c.channel).map(|ch| voice::watchers(ch, s.me_id())).unwrap_or(0);
    let row = move |name: String, p: StreamPrefs| {
        let q = p.clone();
        let on = Memo::new(move |_| same(&q, &cur()));
        let line = preset_line(p.height, p.fps);
        view! {
            <button class="pm-item" class:active=on on:click=move |_| pick(p.clone())>
                <span class="pm-text"><b class="ellipsis">{name}</b><span class="ellipsis">{line}</span></span>
                {move || on.get().then(|| view! { <span class="pm-check"><Icon name="check" size=16/></span> })}
            </button>
        }
    };
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu share-menu" node_ref=root tabindex="-1" on:keydown=keys
            style=format!("left:{x}px;bottom:{bottom}px;width:300px;max-height:{}px", (window_size().1 - bottom - 12.0).max(160.0))>
            <div class="pm-head share-head"><b>"Your stream"</b><span class="live">"LIVE"</span>
                <span class="grow"></span>{move || format!("{} watching", watching())}</div>
            {PRESETS.iter().map(|&(name, _, height, fps, motion)| {
                row(name.into(), StreamPrefs { height, fps, motion, kbps: 0, audio: true })
            }).collect_view()}
            {move || s.settings.with(|st| st.share_presets.clone()).into_iter().map(|p| {
                let gone = p.clone();
                view! {
                    <div on:contextmenu=move |e| {
                        let gone = gone.clone();
                        s.open_menu(&e, vec![Some(MenuItem::new("Delete preset", move || {
                            s.update_settings(|st| st.share_presets.retain(|q| !same(q, &gone)));
                        }).danger())]);
                    }>{row(custom_name(&p), p)}</div>
                }
            }).collect_view()}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| {
                let now = cur();
                s.update_settings(|st| if !st.share_presets.iter().any(|q| same(q, &now)) { st.share_presets.push(now) });
            }><Icon name="plus" size=14/>"Save current as preset"</button>
            <label class="pm-item">
                <span class="pm-text"><b>"Share sound"</b></span>
                <input type="checkbox" class="switch" prop:checked=move || cur().audio
                    on:change=move |e| {
                        let on = event_target_checked(&e);
                        s.prefs.update(|p| p.stream.audio = on);
                        s.save_prefs();
                        voice::apply_stream();
                    }/>
            </label>
            {move || {
                voice::tracks_version().get();
                (cur().audio && !voice::has("local:screen_audio")).then(|| view! {
                    <p class="muted small pm-note">"This share started without sound. "
                        <button class="btn link" on:click=move |_| { close(); voice::share_screen(true); }>"Share again with sound"</button></p>
                })
            }}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| { close(); s.modal.set(Some(Modal::GoLive)); }>"Resolution, frame rate, bitrate…"</button>
            <button class="pm-link danger" on:click=move |_| { close(); voice::screen_button(); }>"Stop sharing"</button>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_labels() {
        assert_eq!(preset_line(1080, 15), "1080p · 15 fps");
        assert_eq!(preset_line(0, 60), "Source · 60 fps");
        let p = StreamPrefs { height: 1440, fps: 60, ..Default::default() };
        assert_eq!(custom_name(&p), "My 1440p");
    }
}
