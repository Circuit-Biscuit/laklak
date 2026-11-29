//! The menus on the voice card's mic, headset and camera buttons: devices, a live mic level, noise suppression, camera quality.

use leptos::prelude::*;

use super::icons::Icon;
use crate::store::store;
use crate::voice;

#[component]
pub fn DeviceMenu(kind: &'static str, x: f64, y: f64, open: RwSignal<Option<(&'static str, f64, f64)>>) -> impl IntoView {
    let s = store();
    let close = move || open.set(None);
    let devices = crate::presets::devices();
    crate::presets::refresh_devices();
    let level = RwSignal::new(0.0f64);
    if kind == "mic" {
        if let Ok(h) = set_interval_with_handle(move || level.set((voice::mic_level() / 0.1).min(1.0)), std::time::Duration::from_millis(80)) {
            on_cleanup(move || h.clear());
        }
    }
    let (title, dev_kind, link) = match kind {
        "mic" => ("Microphone", "audioinput", "Voice settings"),
        "head" => ("Output", "audiooutput", "Voice settings"),
        _ => ("Camera", "videoinput", "Camera settings"),
    };
    let current = move || s.prefs.with(|p| match kind { "mic" => p.input.clone(), "head" => p.output.clone(), _ => p.camera.clone() });
    let pick = move |id: String| voice::update_prefs(move |p| match kind { "mic" => p.input = id, "head" => p.output = id, _ => p.camera = id });
    let rows = move || {
        let mut rows = vec![(String::new(), "Default".to_string())];
        rows.extend(devices.with(|d| d.iter().filter(|d| d.kind == dev_kind && d.id != "default" && !d.id.is_empty()).map(|d| (d.id.clone(), d.label.clone())).collect::<Vec<_>>()));
        rows.into_iter().map(|(id, label)| {
            let on = current() == id;
            view! {
                <div class="pm-item" class:active=on on:click=move |_| pick(id.clone())>
                    <span class="pm-text"><b class="ellipsis">{label}</b>
                        {(on && kind == "mic").then(|| view! { <span class="dm-level"><i style=move || format!("width:{}%", level.get() * 100.0)></i></span> })}
                    </span>
                    {on.then(|| view! { <span class="pm-check"><Icon name="check" size=16/></span> })}
                </div>
            }
        }).collect_view()
    };
    let noise = (kind == "mic").then(|| view! {
        <div class="pm-sep"></div>
        <div class="pm-head">"Noise suppression"</div>
        <div class="seg dm-seg">
            {[("off", "Off", false, false), ("standard", "Standard", true, false), ("strong", "Strong", true, true)].into_iter()
                .map(|(mode, label, on, ai)| view! {
                    <button class:active=move || s.prefs.with(|p| voice::noise_mode(p) == mode)
                        on:click=move |_| voice::update_prefs(move |p| { p.noise_suppression = on; p.noise_ai = ai; })>{label}</button>
                }).collect_view()}
        </div>
    });
    let volume = (kind == "head").then(|| view! {
        <div class="pm-sep"></div>
        <div class="pm-head">"Volume"</div>
        <div class="slider-row dm-seg">
            <input type="range" aria-label="Volume" min="0" max="100" prop:value=move || s.prefs.with(|p| p.output_volume).to_string()
                on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(100); s.prefs.update(|p| p.output_volume = v); voice::apply_volumes(); }
                on:change=move |_| s.save_prefs()/>
            <span class="slider-value">{move || format!("{}%", s.prefs.with(|p| p.output_volume))}</span>
        </div>
    });
    let quality = (kind == "cam").then(|| view! {
        <div class="pm-sep"></div>
        <div class="pm-head">"Quality"</div>
        <div class="seg dm-seg">
            {[(480, "480p"), (720, "720p"), (1080, "1080p")].into_iter().map(|(h, label)| view! {
                <button class:active=move || s.prefs.with(|p| p.cam.height == h)
                    on:click=move |_| { s.prefs.update(|p| p.cam.height = h); s.save_prefs(); voice::apply_camera_quality(); }>{label}</button>
            }).collect_view()}
        </div>
    });
    let root = NodeRef::<leptos::html::Div>::new();
    request_animation_frame(move || {
        if let Some(r) = root.get_untracked() {
            let _ = r.focus();
        }
    });
    let h = crate::util::window().inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(800.0);
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu device-menu" node_ref=root tabindex="-1" on:keydown=move |e| if e.key() == "Escape" { close() }
            style=format!("left:{x}px;bottom:{}px;width:272px;max-height:{}px", h - y + 6.0, (y - 12.0).max(160.0))>
            <div class="pm-head">{title}</div>
            {rows}
            {noise}
            {volume}
            {quality}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| { close(); super::settings::open_at("voice"); }><Icon name="gear" size=16/>{link}</button>
        </div>
    }
}
