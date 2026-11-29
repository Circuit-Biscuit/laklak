//! The lit screen button: while you share, it opens a popover with share presets, the sound switch and the full
//! settings (Go Live). Built like the voice card's `PresetMenu`.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::call::PRESETS;
use super::icons::Icon;
use crate::i18n::{self, text, upper, t, use_i18n};
use crate::store::{MenuItem, Modal, StreamPrefs, store};
use crate::voice;

/// "1080p · 15 fps"
pub fn preset_line(height: u32, fps: u32) -> String {
    let fps = fps.to_string();
    if height == 0 { text("share.source_line", &[("fps", &fps)]) } else { text("share.height_line", &[("height", &height.to_string()), ("fps", &fps)]) }
}

/// The name of a saved preset: "My 1440p".
fn custom_name(p: &StreamPrefs) -> String {
    if p.height == 0 { text("share.my_source", &[]) } else { text("share.my_height", &[("height", &p.height.to_string())]) }
}

/// The built-in presets' names (from `call::PRESETS`, English) in the language shown now.
fn preset_name(name: &str) -> String {
    match name {
        "Text & detail" => text("share.preset_text", &[]),
        "Smooth gaming" => text("share.preset_game", &[]),
        "Low bandwidth" => text("share.preset_low", &[]),
        other => other.to_string(),
    }
}

/// The same look and feel, whatever the sound switch says.
fn same(a: &StreamPrefs, b: &StreamPrefs) -> bool {
    (a.height, a.fps, a.kbps, a.motion) == (b.height, b.fps, b.kbps, b.motion)
}

/// The Screen button: not sharing = choose how to share (Go Live); sharing = the share popover.
#[component]
pub fn ShareButton(class: &'static str, size: u32) -> impl IntoView {
    let s = store();
    let screen = move || s.call.with(|c| c.screen);
    let open = RwSignal::new(None::<String>);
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
        open.set(Some(crate::util::pop_at(&b, 300.0)));
    };
    view! {
        <button class=class class:on=screen class:open=move || open.get().is_some()
            title=move || text(if screen() { "share.title_live" } else { "share.title_start" }, &[]) on:click=click>
            <Icon name="screen" size=size/>
        </button>
        {move || open.get().map(|style| view! { <ShareMenu style open/> })}
    }
}

#[component]
fn ShareMenu(style: String, open: RwSignal<Option<String>>) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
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
    let row = move |name: Box<dyn Fn() -> String + Send + Sync>, p: StreamPrefs| {
        let q = p.clone();
        let on = Memo::new(move |_| same(&q, &cur()));
        let (height, fps) = (p.height, p.fps);
        view! {
            <button class="pm-item" class:active=on on:click=move |_| pick(p.clone())>
                <span class="pm-text"><b class="ellipsis">{move || name()}</b><span class="ellipsis">{move || preset_line(height, fps)}</span></span>
                {move || on.get().then(|| view! { <span class="pm-check"><Icon name="check" size=16/></span> })}
            </button>
        }
    };
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu share-menu" node_ref=root tabindex="-1" on:keydown=keys
            style=style>
            <div class="pm-head share-head"><b>{t!(i18n, share.your_stream)}</b><span class="live">{move || upper(&text("share.live", &[]), i18n::current())}</span>
                <span class="grow"></span>{move || text("share.watching", &[("count", &watching().to_string())])}</div>
            {PRESETS.iter().map(|&(name, _, height, fps, motion)| {
                row(Box::new(move || preset_name(name)), StreamPrefs { height, fps, motion, kbps: 0, audio: true })
            }).collect_view()}
            {move || s.settings.with(|st| st.share_presets.clone()).into_iter().map(|p| {
                let gone = p.clone();
                view! {
                    <div on:contextmenu=move |e| {
                        let gone = gone.clone();
                        s.open_menu(&e, vec![Some(MenuItem::new(text("share.delete_preset", &[]), move || {
                            s.update_settings(|st| st.share_presets.retain(|q| !same(q, &gone)));
                        }).danger())]);
                    }>{row({ let p = p.clone(); Box::new(move || custom_name(&p)) }, p)}</div>
                }
            }).collect_view()}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| {
                let now = cur();
                s.update_settings(|st| if !st.share_presets.iter().any(|q| same(q, &now)) { st.share_presets.push(now) });
            }><Icon name="plus" size=14/>{t!(i18n, share.save_preset)}</button>
            <label class="pm-item">
                <span class="pm-text"><b>{t!(i18n, share.sound)}</b></span>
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
                    <p class="muted small pm-note">{t!(i18n, share.no_sound)}" "
                        <button class="btn link" on:click=move |_| { close(); voice::share_screen(true); }>{t!(i18n, share.again)}</button></p>
                })
            }}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| { close(); s.modal.set(Some(Modal::GoLive)); }>{t!(i18n, share.more)}</button>
            <button class="pm-link danger" on:click=move |_| { close(); voice::screen_button(); }>{t!(i18n, share.stop)}</button>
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
