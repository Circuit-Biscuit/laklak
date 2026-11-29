//! Device presets in the UI: the manager in Settings › Voice & video, and the preset line ("chip") at the bottom
//! of the voice card with its menu. The logic lives in `crate::presets`.

use std::cell::Cell;

use leptos::prelude::*;

use super::icons::Icon;
use crate::presets::{self, DevicePreset};
use crate::i18n::fold;
use crate::store::store;
use crate::{desktop, voice};

thread_local! {
    /// The preset whose editor opens with the settings (from the menu's pencil).
    static EDIT: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Open Settings › Voice & video, optionally with a preset's editor open.
pub fn manage(edit: Option<u32>) {
    EDIT.set(edit);
    super::settings::open_at("voice");
}

#[component]
fn Tile(#[prop(into)] icon: String, #[prop(into)] color: String, size: u32) -> impl IntoView {
    view! {
        <span class="preset-tile" style=format!("background:{color};width:{size}px;height:{size}px")>
            <Icon name=presets::icon(&icon) size=size * 4 / 7/>
        </span>
    }
}

/// The devices in use now: "Mic · Output" (one name when it's one headset), with the camera while it's on.
fn current_devices() -> String {
    let s = store();
    let saved = presets::active().unwrap_or_default();
    let v = s.prefs.get();
    let mut parts = vec![presets::label("audioinput", &v.input, &saved.input_label)];
    let out = presets::label("audiooutput", &v.output, &saved.output_label);
    if out != parts[0] {
        parts.push(out);
    }
    if s.call.with(|c| c.video) {
        parts.push(presets::label("videoinput", &v.camera, &saved.camera_label));
    }
    parts.join(" · ")
}

// ---------------------------------------------------------------- the chip in the voice card

/// The preset line at the bottom of the voice card: the preset in use and its devices; click for the menu.
#[component]
pub fn PresetChip() -> impl IntoView {
    let s = store();
    let open = RwSignal::new(None::<(f64, f64, f64)>);
    let has = move || s.prefs.with(|v| !v.presets.is_empty());
    let current = Memo::new(move |_| s.prefs.with(|v| v.preset));
    let missing = move || presets::active().map(|p| presets::missing(&p)).unwrap_or_default();
    let edited = move || s.prefs.with(|v| presets::active().is_some_and(|p| presets::edited(v, &p)));
    let el = NodeRef::<leptos::html::Button>::new();
    let toggle = move |_| {
        if open.get_untracked().is_some() {
            return open.set(None);
        }
        let Some(b) = el.get_untracked() else { return };
        let r = b.get_bounding_client_rect();
        presets::refresh_devices();
        open.set(Some((r.left(), r.bottom() + 6.0, r.width())));
    };
    let hint = move || {
        let next = s.prefs.with(|v| v.keybinds.iter().find(|b| b.action == "next_preset" && !b.keys.is_empty()).map(|b| desktop::combo_label(&b.keys)));
        match next {
            Some(k) => format!("Device presets · next preset: {k}"),
            None => "Device presets".into(),
        }
    };
    // The line slides in (and the chip rings in the preset's colour) when the preset changes, not on first show.
    let seen = StoredValue::new(None::<Option<u32>>);
    let line = move || {
        let id = current.get();
        let swap = seen.get_value().is_some_and(|was| was != id);
        seen.set_value(Some(id));
        match presets::get(id.unwrap_or(0)).filter(|_| id.is_some()) {
            Some(p) => view! {
                {swap.then(|| view! { <i class="pc-ring" style=format!("--pc:{}", p.color)></i> })}
                <span class="pc-line" class:swap=swap>
                    <Tile icon=p.icon.clone() color=p.color.clone() size=20/>
                    <b class="ellipsis">{move || presets::get(p.id).map(|p| p.name).unwrap_or_default()}</b>
                    {move || edited().then(|| view! { <span class="pc-edited">"edited"</span> })}
                    {move || {
                        let gone = missing();
                        if gone.is_empty() {
                            view! { <span class="pc-sub">{current_devices}</span> }.into_any()
                        } else {
                            view! { <span class="pc-sub warn"><Icon name="warn" size=11/>" "{format!("{} gone", gone.join(", "))}</span> }.into_any()
                        }
                    }}
                </span>
            }
            .into_any(),
            None => view! {
                <span class="pc-line">
                    <span class="preset-tile none"><Icon name="headphones" size=12/></span>
                    <b>"No preset"</b>
                    <span class="pc-sub">{current_devices}</span>
                </span>
            }
            .into_any(),
        }
    };
    view! {
        <Show when=move || s.prefs.with(|v| v.preset_chip)>
            {move || if has() {
                view! {
                    <button class="preset-chip" node_ref=el class:open=move || open.get().is_some() class:warn=move || !missing().is_empty()
                        title=hint on:click=toggle>
                        {line}
                        <span class="pc-caret"><Icon name="chevron" size=14/></span>
                    </button>
                }.into_any()
            } else {
                view! {
                    <button class="preset-chip empty" title="Save the devices you use now as a preset"
                        on:click=move |_| { let id = presets::save_current(); manage(Some(id)); }>
                        <span class="preset-tile none dashed"><Icon name="plus" size=12/></span>
                        <span class="pc-sub">"Save these devices as a preset"</span>
                    </button>
                }.into_any()
            }}
        </Show>
        {move || open.get().map(|(x, y, w)| view! { <PresetMenu x y w open/> })}
    }
}

/// What the hand-picked devices changed from the preset: "Output: DT 770 Pro → Speakers".
fn changes(p: &DevicePreset) -> Vec<String> {
    let v = store().prefs.get_untracked();
    let mut out = vec![];
    let mut diff = |what: &str, kind: &str, was: &str, was_label: &str, now: &str| {
        if was != now {
            out.push(format!("{what}: {} → {}", presets::label(kind, was, was_label), presets::label(kind, now, "")));
        }
    };
    diff("Mic", "audioinput", &p.input, &p.input_label, &v.input);
    diff("Output", "audiooutput", &p.output, &p.output_label, &v.output);
    if let Some(c) = &p.camera {
        diff("Camera", "videoinput", c, &p.camera_label, &v.camera);
    }
    if p.ptt.is_some_and(|t| t != v.push_to_talk) {
        out.push(if v.push_to_talk { "Push to talk on".into() } else { "Voice activity on".into() });
    }
    if p.noise.as_deref().is_some_and(|n| n != voice::noise_mode(&v)) {
        out.push(format!("Noise suppression: {}", voice::noise_mode(&v)));
    }
    out
}

#[component]
fn PresetMenu(x: f64, y: f64, w: f64, open: RwSignal<Option<(f64, f64, f64)>>) -> impl IntoView {
    let s = store();
    let q = RwSignal::new(String::new());
    let sel = RwSignal::new(0usize);
    let close = move || open.set(None);
    // From seven presets on, a filter leads the menu.
    let many = s.prefs.with_untracked(|v| v.presets.len() >= 7);
    let list = move || {
        let q = fold(&q.get());
        s.prefs.with(|v| v.presets.iter().filter(|p| q.is_empty() || fold(&p.name).contains(&q)).cloned().collect::<Vec<_>>())
    };
    let pick = move |id: u32| {
        close();
        presets::switch(id);
    };
    let root = NodeRef::<leptos::html::Div>::new();
    let filter = NodeRef::<leptos::html::Input>::new();
    request_animation_frame(move || {
        if let Some(f) = filter.get_untracked() {
            let _ = f.focus();
        } else if let Some(r) = root.get_untracked() {
            let _ = r.focus();
        }
    });
    let keys = move |e: leptos::ev::KeyboardEvent| {
        let n = list().len().max(1);
        match e.key().as_str() {
            "ArrowDown" => sel.update(|i| *i = (*i + 1) % n),
            "ArrowUp" => sel.update(|i| *i = (*i + n - 1) % n),
            "Enter" => {
                if let Some(p) = list().get(sel.get_untracked()) {
                    pick(p.id);
                }
            }
            "Escape" => close(),
            k if !many && k.len() == 1 && ("1"..="9").contains(&k) => {
                if let Some(p) = list().get(k.parse::<usize>().unwrap_or(1) - 1) {
                    pick(p.id);
                }
            }
            _ => return,
        }
        e.prevent_default();
        e.stop_propagation();
    };
    let edited = move || presets::active().filter(|p| s.prefs.with(|v| presets::edited(v, p)));
    let bottom = move || crate::util::window().inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(800.0);
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu" node_ref=root tabindex="-1" on:keydown=keys
            style=move || format!("left:{x}px;top:{y}px;width:{}px;max-height:{}px", w.max(272.0), (bottom() - y - 12.0).max(160.0))>
            {move || edited().map(|p| {
                let name = p.name.clone();
                view! {
                    <div class="pm-edited">
                        <div class="pm-edited-title"><b>{p.name.clone()}</b><span class="pc-edited">"edited"</span></div>
                        {changes(&p).into_iter().map(|c| view! { <div class="muted small">{c}</div> }).collect_view()}
                        <div class="pm-edited-btns">
                            <button class="btn small primary" on:click=move |_| { close(); presets::update_active(); }>
                                <Icon name="check" size=13/>{format!("Update {name}")}</button>
                            <button class="btn small" on:click=move |_| { close(); let id = presets::save_current(); manage(Some(id)); }>
                                <Icon name="plus" size=13/>"Save as new"</button>
                            <button class="btn small" on:click=move |_| { close(); presets::switch(p.id); }>
                                <Icon name="undo" size=13/>"Revert"</button>
                        </div>
                    </div>
                    <div class="pm-sep"></div>
                }
            })}
            {many.then(|| view! {
                <div class="pm-filter"><Icon name="search" size=14/>
                    <input node_ref=filter placeholder="Filter presets" prop:value=move || q.get()
                        on:input=move |e| { q.set(event_target_value(&e)); sel.set(0); }/>
                </div>
            })}
            <div class="pm-head">{move || {
                let total = s.prefs.with(|v| v.presets.len());
                if q.with(|q| q.is_empty()) { "Audio presets".to_string() } else { format!("{} of {total} presets", list().len()) }
            }}</div>
            {move || list().into_iter().enumerate().map(|(i, p)| {
                let id = p.id;
                let active = s.prefs.with(|v| v.preset) == Some(id);
                let gone = presets::missing(&p);
                let sub = if gone.is_empty() { presets::summary(&p) } else { format!("{} missing", gone.join(", ")) };
                let key = presets::keybind(id);
                view! {
                    <div class="pm-item" class:active=active class:sel=move || sel.get() == i class:dis=!gone.is_empty()
                        on:mouseenter=move |_| sel.set(i) on:click=move |_| pick(id)>
                        <Tile icon=p.icon.clone() color=p.color.clone() size=26/>
                        <span class="pm-text"><b class="ellipsis">{p.name.clone()}</b>
                            <span class="ellipsis" class:warn=!gone.is_empty()>{sub}</span></span>
                        {move || if active {
                            view! { <span class="pm-check"><Icon name="check" size=16/></span> }.into_any()
                        } else if sel.get() == i {
                            view! { <button class="icon-btn pm-pen" title="Edit preset"
                                on:click=move |e| { e.stop_propagation(); close(); manage(Some(id)); }><Icon name="edit" size=14/></button> }.into_any()
                        } else {
                            key.clone().map(|k| view! { <span class="kbd">{k}</span> }).into_any()
                        }}
                    </div>
                }
            }).collect_view()}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=move |_| { close(); let id = presets::save_current(); manage(Some(id)); }>
                <Icon name="plus" size=16/>"Save current setup…"</button>
            <button class="pm-link" on:click=move |_| { close(); manage(None); }><Icon name="gear" size=16/>"Manage presets"</button>
        </div>
    }
}

// ---------------------------------------------------------------- the manager in Settings › Voice & video

#[component]
pub fn PresetsSection() -> impl IntoView {
    let s = store();
    let editing = RwSignal::new(EDIT.take());
    let dragging = RwSignal::new(None::<u32>);
    let ids = Memo::new(move |_| s.prefs.with(|v| v.presets.iter().map(|p| p.id).collect::<Vec<_>>()));
    view! {
        <div class="row gap presets-head">
            <h3>"Presets"</h3>
            <span class="spacer"></span>
            <button class="btn small" on:click=move |_| editing.set(Some(presets::save_current()))><Icon name="plus" size=15/>"Save current setup"</button>
        </div>
        <p class="muted small">"Devices you use together. Switch from your voice card, with a keybind, Ctrl+K, or here. A preset only changes what it holds: "<b>"Keep"</b>" leaves that setting as it is."</p>
        <div class="preset-list">
            {move || ids.get().into_iter().map(|id| if editing.get() == Some(id) {
                view! { <PresetEditor id editing/> }.into_any()
            } else {
                view! { <PresetRow id editing dragging/> }.into_any()
            }).collect_view()}
            {move || ids.with(|i| i.is_empty()).then(|| view! {
                <p class="muted small preset-empty">"No presets yet. Pick your devices below, then save them as a preset."</p>
            })}
        </div>
        <label class="switch-row">
            <div class="grow"><div class="switch-label">"Show presets in my voice card"</div></div>
            <input type="checkbox" class="switch" prop:checked=move || s.prefs.with(|v| v.preset_chip)
                on:change=move |e| { let on = event_target_checked(&e); s.prefs.update(|v| v.preset_chip = on); s.save_prefs(); }/>
        </label>
    }
}

#[component]
fn PresetRow(id: u32, editing: RwSignal<Option<u32>>, dragging: RwSignal<Option<u32>>) -> impl IntoView {
    let s = store();
    let p = move || presets::get(id).unwrap_or_default();
    let active = move || s.prefs.with(|v| v.preset) == Some(id);
    let gone = move || presets::missing(&p());
    let dev = |kind: &'static str, ic: &'static str, get: fn(&DevicePreset) -> (String, String)| {
        move || {
            let (id, saved) = get(&p());
            view! { <span><Icon name=ic size=13/>{presets::label(kind, &id, &saved)}</span> }
        }
    };
    view! {
        <div class="preset-row" class:active=active draggable="true"
            on:dragstart=move |e| {
                if let Some(dt) = e.data_transfer() { let _ = dt.set_data("text/plain", &id.to_string()); }
                dragging.set(Some(id));
            }
            on:dragend=move |_| dragging.set(None)
            on:dragover=move |e| if dragging.get_untracked().is_some() { e.prevent_default() }
            on:drop=move |e| {
                e.prevent_default();
                if let Some(d) = dragging.get_untracked().filter(|&d| d != id) { presets::move_to(d, id); }
                dragging.set(None);
            }>
            <span class="preset-grip" title="Drag to reorder"><Icon name="grip" size=16/></span>
            {move || { let p = p(); view! { <Tile icon=p.icon color=p.color size=36/> } }}
            <div class="preset-text">
                <div class="preset-name">
                    <b class="ellipsis">{move || p().name}</b>
                    <Show when=active><span class="preset-badge">"IN USE"</span></Show>
                    {move || { let g = gone(); (!g.is_empty()).then(|| view! {
                        <span class="preset-gone"><Icon name="warn" size=12/>{format!("{} not connected", g.join(", "))}</span>
                    }) }}
                </div>
                <div class="preset-devs">
                    {dev("audioinput", "mic", |p| (p.input.clone(), p.input_label.clone()))}
                    {dev("audiooutput", "headphones", |p| (p.output.clone(), p.output_label.clone()))}
                    {move || match p().camera {
                        Some(c) => view! { <span><Icon name="video" size=13/>{presets::label("videoinput", &c, &p().camera_label)}</span> }.into_any(),
                        None => view! { <span><Icon name="video" size=13/>"Camera unchanged"</span> }.into_any(),
                    }}
                </div>
            </div>
            {move || presets::keybind(id).map(|k| view! { <span class="kbd">{k}</span> })}
            <Show when=move || !active()>
                <button class="btn small" on:click=move |_| presets::switch(id)>"Use"</button>
            </Show>
            <button class="icon-btn" title="Edit preset" on:click=move |_| editing.set(Some(id))><Icon name="edit" size=16/></button>
        </div>
    }
}

/// `<option>`s for a device select: (keep,) Default, the connected devices, and the saved one if it's unplugged.
fn options(kind: &'static str, current: String, saved: String, keep: bool) -> Vec<AnyView> {
    let list: Vec<voice::Device> = presets::devices().with(|d| d.iter().filter(|d| d.kind == kind && !d.id.is_empty() && d.id != "default").cloned().collect());
    let mut out = vec![];
    if keep {
        out.push(view! { <option value="__keep" selected=current == "__keep">"Leave as it is"</option> }.into_any());
    }
    out.push(view! { <option value="" selected=current.is_empty()>"Default"</option> }.into_any());
    let known = current.is_empty() || current == "__keep" || list.iter().any(|d| d.id == current);
    for d in list {
        let sel = d.id == current;
        out.push(view! { <option value=d.id.clone() selected=sel>{d.label.clone()}</option> }.into_any());
    }
    if !known {
        let label = if saved.is_empty() { "Unknown device".to_string() } else { saved };
        out.push(view! { <option value=current selected=true>{format!("{label} (not connected)")}</option> }.into_any());
    }
    out
}

#[component]
fn PresetEditor(id: u32, editing: RwSignal<Option<u32>>) -> impl IntoView {
    let s = store();
    let p = move || presets::get(id).unwrap_or_default();
    let recording = RwSignal::new(false);
    let pick = move |kind: &'static str, v: String| {
        let label = presets::label(kind, &v, "");
        presets::edit(id, move |p| match kind {
            "audioinput" => (p.input, p.input_label) = (v, label),
            "audiooutput" => (p.output, p.output_label) = (v, label),
            _ if v == "__keep" => p.camera = None,
            _ => (p.camera, p.camera_label) = (Some(v), label),
        });
    };
    let delete = move |_| {
        let name = p().name;
        s.confirm(&format!("Delete {name}?"), "The preset and its keybind go. Your devices stay as they are.", "Delete preset", move || {
            presets::delete(id);
        });
    };
    view! {
        <div class="preset-editor">
            <div class="pe-top">
                {move || { let p = p(); view! { <Tile icon=p.icon color=p.color size=36/> } }}
                <input class="pe-name" maxlength="32" aria-label="Preset name" prop:value=move || p().name
                    on:change=move |e| { let v = event_target_value(&e).trim().to_string(); if !v.is_empty() { presets::edit(id, move |p| p.name = v) } }/>
                <div class="pe-icons">
                    {presets::ICONS.into_iter().map(|ic| view! {
                        <button class:active=move || p().icon == ic style=move || if p().icon == ic { format!("background:{}", p().color) } else { String::new() }
                            title="Icon" on:click=move |_| presets::edit(id, move |p| p.icon = ic.into())><Icon name=ic size=16/></button>
                    }).collect_view()}
                </div>
                <div class="pe-colors">
                    {presets::COLORS.into_iter().map(|c| view! {
                        <button class="pe-color" class:active=move || p().color == c style=format!("background:{c}") title="Colour"
                            on:click=move |_| presets::edit(id, move |p| p.color = c.into())></button>
                    }).collect_view()}
                </div>
            </div>
            <div class="pe-devices">
                <label>"Microphone"
                    <select on:change=move |e| pick("audioinput", event_target_value(&e))>{move || { let p = p(); options("audioinput", p.input, p.input_label, false) }}</select>
                </label>
                <label>"Output"
                    <select on:change=move |e| pick("audiooutput", event_target_value(&e))>{move || { let p = p(); options("audiooutput", p.output, p.output_label, false) }}</select>
                </label>
                <label>"Camera"
                    <select on:change=move |e| pick("videoinput", event_target_value(&e))>
                        {move || { let p = p(); options("videoinput", p.camera.unwrap_or_else(|| "__keep".into()), p.camera_label, true) }}
                    </select>
                </label>
            </div>
            <div class="pe-opts">
                <div>
                    <div class="pe-label">"Input mode"</div>
                    <div class="seg">
                        {[(None, "Keep"), (Some(false), "Voice activity"), (Some(true), "Push to talk")].into_iter().map(|(v, l)| view! {
                            <button class:active=move || p().ptt == v on:click=move |_| presets::edit(id, move |p| p.ptt = v)>{l}</button>
                        }).collect_view()}
                    </div>
                </div>
                <div>
                    <div class="pe-label">"Noise suppression"</div>
                    <div class="seg">
                        {[(None, "Keep"), (Some("off"), "Off"), (Some("standard"), "Standard"), (Some("strong"), "Strong")].into_iter().map(|(v, l)| view! {
                            <button class:active=move || p().noise.as_deref() == v on:click=move |_| presets::edit(id, move |p| p.noise = v.map(String::from))>{l}</button>
                        }).collect_view()}
                    </div>
                </div>
                <div>
                    <div class="pe-label">"Keybind"</div>
                    <button class="btn keybind small" class:recording=move || recording.get()
                        title="Click, then press the keys. Backspace clears it."
                        on:click=move |_| recording.set(true)
                        on:blur=move |_| if recording.try_get_untracked() == Some(true) { recording.set(false) }
                        on:keydown=move |e| {
                            if !recording.get_untracked() { return; }
                            e.prevent_default();
                            e.stop_propagation();
                            match e.key().as_str() {
                                "Escape" => recording.set(false),
                                "Backspace" | "Delete" => { recording.set(false); presets::set_keybind(id, String::new()); }
                                _ => if let Some(c) = desktop::combo(&e) { recording.set(false); presets::set_keybind(id, c); },
                            }
                        }>
                        {move || if recording.get() { "Press the keys…".to_string() } else { presets::keybind(id).unwrap_or_else(|| "Record keybind".into()) }}
                    </button>
                </div>
                <span class="spacer"></span>
                <button class="btn small danger-link" on:click=delete><Icon name="trash" size=15/>"Delete"</button>
                <button class="btn small primary" on:click=move |_| editing.set(None)>"Done"</button>
            </div>
        </div>
    }
}
