//! The soundboard in the voice card (button, popover, who-played-it chip) and Space settings › Sounds.
//! Logic and playback: `crate::soundboard`.

use std::time::Duration;

use laklak_proto::{CreateSound, Id, MAX_SOUND_NAME, MAX_SOUNDS, SoundDef, UpdateSound, perm};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::icons::Icon;
use crate::i18n::{self, text};
use crate::soundboard as sb;
use crate::store::{MenuItem, store};
use crate::{api, util};

/// The voice card's soundboard button (only in a Space call where you may use it).
#[component]
pub fn SoundboardButton() -> impl IntoView {
    let open = RwSignal::new(None::<String>);
    let btn = NodeRef::<leptos::html::Button>::new();
    let click = move |e: leptos::ev::MouseEvent| {
        e.stop_propagation();
        if open.get_untracked().is_some() {
            return open.set(None);
        }
        let Some(b) = btn.get_untracked() else { return };
        open.set(Some(util::pop_at(&b, 320.0)));
    };
    // Memos: `s.call` changes whenever someone starts or stops talking, which mustn't rebuild the popover.
    let available = Memo::new(move |_| sb::available().is_some());
    move || {
        available.get().then(|| {
            view! {
                <button class="mc-btn soft" class:lit=move || open.with(Option::is_some) node_ref=btn
                    title=move || text("sounds.title", &[]) on:click=click>
                    <Icon name="waveform" size=18/>
                </button>
                {move || open.get().map(|style| view! { <SoundboardPopover style open/> })}
            }
        })
    }
}

#[component]
fn SoundboardPopover(style: String, open: RwSignal<Option<String>>) -> impl IntoView {
    let s = store();
    let me = s.me_id();
    let close = move || open.set(None);
    let q = RwSignal::new(String::new());
    let vol_open = RwSignal::new(false);
    // Drives the "wait n s" countdown.
    let now = RwSignal::new(util::now() as f64);
    if let Ok(h) = set_interval_with_handle(move || now.set(util::now() as f64), Duration::from_millis(250)) {
        on_cleanup(move || h.clear());
    }
    let filter = NodeRef::<leptos::html::Input>::new();
    // `try_`: the popover may already be closed by the next frame.
    request_animation_frame(move || {
        if let Some(f) = filter.try_get_untracked().flatten() {
            let _ = f.focus();
        }
    });
    let space = Memo::new(move |_| sb::available().map(|(_, sp)| sp));
    let data = move || {
        let sp = space.get()?;
        s.spaces.with(|v| v.iter().find(|x| x.id == sp).map(|x| (x.name.clone(), x.sounds.clone())))
    };
    let wait = move || sb::wait_secs(sb::ready_at().get(), now.get());
    let mine = move || sb::playing().with(|m| m.get(&me).map(|p| (p.sound, p.ms)));
    let volume = move || s.settings.with(|x| x.soundboard_volume);
    // Only the favorites redraw the grid (dragging the volume slider mustn't).
    let favs = Memo::new(move |_| s.settings.with(|x| x.soundboard_favorites.clone()));

    let tile = move |snd: SoundDef| {
        let id = snd.id;
        let label = sb::name(&snd, i18n::current());
        let len = sb::len_label(snd.duration_ms);
        let (for_menu, for_ear) = (snd.clone(), snd);
        let playing = move || mine().filter(|(sid, _)| *sid == id).map(|(_, ms)| ms);
        let cool = move || wait() > 0 && playing().is_none();
        let menu = move |e: leptos::ev::MouseEvent| {
            let fav = s.settings.with_untracked(|x| x.soundboard_favorites.contains(&id));
            let snd = for_menu.clone();
            s.open_menu(&e, vec![
                Some(MenuItem::new(text(if fav { "menu.fav_remove" } else { "menu.fav_add" }, &[]), move || sb::toggle_favorite(id))),
                Some(MenuItem::new(text("sounds.preview", &[]), move || sb::preview(&snd))),
            ]);
        };
        let aria = text("sounds.play", &[("name", &label)]);
        view! {
            <div class="sb-cell" class:cool=cool on:contextmenu=menu>
                <button class="sb-tile" class:play=move || playing().is_some() aria-disabled=move || cool().to_string()
                    title=label.clone() aria-label=aria on:click=move |_| sb::play(id)>
                    <span class="sb-name">{label.clone()}</span>
                    <span class="sb-len">{move || match (playing(), wait()) {
                        (Some(_), _) => text("sounds.playing", &[("len", &len)]),
                        (None, n) if n > 0 => text("sounds.wait", &[("n", &n.to_string())]),
                        _ => len.clone(),
                    }}</span>
                    {move || playing().map(|ms| view! { <i class="sb-progress" style=format!("animation-duration:{ms}ms")></i> })}
                </button>
                <button class="sb-ear" title=move || text("sounds.preview_tip", &[]) aria-label=move || text("sounds.preview_tip", &[])
                    on:click=move |e| { e.stop_propagation(); sb::preview(&for_ear); }><Icon name="ear" size=13/></button>
            </div>
        }
    };
    let body = move || {
        let Some((space_name, sounds)) = data() else { return ().into_any() };
        if sounds.is_empty() {
            return view! { <div class="sb-empty">{text("sounds.empty", &[])}</div> }.into_any();
        }
        let (fav, all) = favs.with(|f| sb::sections(&sounds, f, &q.get(), i18n::current()));
        if all.is_empty() {
            return view! { <div class="sb-empty">{text("sounds.none", &[])}</div> }.into_any();
        }
        let n = all.len();
        view! {
            {(!fav.is_empty()).then(|| view! {
                <div class="pm-head">{text("sidebar.favorites", &[])}</div>
                <div class="sb-grid">{fav.into_iter().map(tile).collect_view()}</div>
            })}
            <div class="pm-head">{format!("{space_name} · {n}")}</div>
            <div class="sb-grid">{all.into_iter().map(tile).collect_view()}</div>
        }
        .into_any()
    };
    let keys = move |e: leptos::ev::KeyboardEvent| {
        if e.key() == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            close();
        }
    };
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu sb-pop" style=style tabindex="-1" on:keydown=keys>
            <div class="pm-head sb-head">{move || text("sounds.title", &[])}
                <span class="ellipsis">{move || data().map(|d| d.0).unwrap_or_default()}</span></div>
            <div class="pm-filter"><Icon name="search" size=14/>
                <input node_ref=filter placeholder=move || text("sounds.search", &[]) prop:value=move || q.get()
                    on:input=move |e| q.set(event_target_value(&e))/>
            </div>
            {body}
            <div class="pm-sep"></div>
            {move || space.get().filter(|&sp| s.can(Some(sp), perm::MANAGE_SOUNDS)).map(|sp| view! {
                <button class="pm-link" on:click=move |_| { close(); super::settings::open_space_at(sp, "sounds"); }>
                    <Icon name="plus" size=14/>{move || text("sounds.add", &[])}</button>
            })}
            <button class="pm-link" on:click=move |_| vol_open.update(|v| *v = !*v)>
                <Icon name="speaker" size=14/>{move || format!("{} {}%", text("sounds.volume", &[]), volume())}</button>
            <Show when=move || vol_open.get()>
                <div class="slider-row sb-vol">
                    <input type="range" min="0" max="100" step="1" aria-label=move || text("sounds.volume", &[]) prop:value=move || volume().to_string()
                        on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(0); s.settings.update(|x| x.soundboard_volume = v); }
                        on:change=move |_| s.save_settings()/>
                </div>
            </Show>
        </div>
    }
}

/// The teal chip with the name of the sound `user` is playing (nothing otherwise).
#[component]
pub fn SoundChip(user: Id) -> impl IntoView {
    move || {
        sb::playing().with(|m| m.get(&user).map(|p| p.name.clone())).map(|name| {
            let title = name.clone();
            view! { <span class="sb-chip" title=title><Icon name="waveform" size=11/><span>{name}</span></span> }
        })
    }
}

/// Space settings › Sounds (Manage sounds): upload, rename, set each one's level, delete.
#[component]
pub fn SpaceSounds(space: Id) -> impl IntoView {
    let s = store();
    let busy = RwSignal::new(false);
    let sounds = move || s.spaces.with(|v| v.iter().find(|x| x.id == space).map(|x| x.sounds.clone()).unwrap_or_default());
    let full = move || sounds().len() >= MAX_SOUNDS;
    let pick = move |e: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let Some(f) = input.files().and_then(|l| l.get(0)) else { return };
        // So picking the same file again fires `change`.
        input.set_value("");
        busy.set(true);
        spawn_local(async move {
            upload(space, f).await;
            busy.set(false);
        });
    };
    view! {
        <h2>{move || text("settings.space.sounds", &[])}" "
            <span class="muted small">{move || text("sounds.count", &[("n", &sounds().len().to_string()), ("max", &MAX_SOUNDS.to_string())])}</span></h2>
        <div class="row gap"><label class="btn primary" class:disabled=move || busy.get() || full()>
            {move || text(if busy.get() { "sounds.uploading" } else { "sounds.upload" }, &[])}
            <input type="file" class="hidden" accept=".mp3,.ogg,.wav,audio/mpeg,audio/ogg,audio/wav"
                disabled=move || busy.get() || full() on:change=pick/>
        </label></div>
        <p class="muted small">{move || text("sounds.rules", &[])}</p>
        <Show when=move || !sounds().is_empty() fallback=|| view! { <p class="muted">{move || text("sounds.empty", &[])}</p> }>
            <div class="sb-list">
                <For each=sounds key=|x: &SoundDef| (x.id, x.name.clone(), x.volume) let:snd>
                    <SoundRow space snd/>
                </For>
            </div>
        </Show>
    }
}

/// Checked here first (length, size, type), so a clip that would be refused is never uploaded.
async fn upload(space: Id, f: web_sys::File) {
    let s = store();
    let file = f.name();
    // Type and size first: decoding a big file to measure it would be wasted (and heavy on phones).
    if let Err(key) = sb::check_clip(&file, f.size() as u64, 0.0) {
        return s.toast(text(key, &[("name", &file)]), true);
    }
    let ms = sb::clip_ms(&f).await;
    let duration_ms = match sb::check_clip(&file, f.size() as u64, ms) {
        Ok(ms) => ms,
        Err(key) => {
            let secs = format!("{:.1}", ms / 1000.0).replace('.', &text("num.decimal", &[]));
            return s.toast(text(key, &[("name", &file), ("secs", &secs)]), true);
        }
    };
    let stem = file.rsplit_once('.').map_or(file.as_str(), |(a, _)| a).trim();
    let name: String = (if stem.is_empty() { file.as_str() } else { stem }).chars().take(MAX_SOUND_NAME).collect();
    let up = match api::upload(&f, &file, None).await {
        Ok(a) => a,
        Err(e) => return s.error(e),
    };
    // The list refreshes from `SoundsUpdate`.
    if let Err(e) = api::call::<_, SoundDef>("POST", &format!("/api/spaces/{space}/sounds"), &CreateSound { upload_id: up.id, name, duration_ms }).await {
        s.error(e);
    }
}

#[component]
fn SoundRow(space: Id, snd: SoundDef) -> impl IntoView {
    let s = store();
    let id = snd.id;
    let path = format!("/api/spaces/{space}/sounds/{id}");
    let shown = sb::name(&snd, i18n::current());
    let level = RwSignal::new(snd.volume);
    let patch = {
        let path = path.clone();
        move |body: UpdateSound| {
            let path = path.clone();
            spawn_local(async move {
                if let Err(e) = api::call::<_, ()>("PATCH", &path, &body).await {
                    store().error(e);
                }
            })
        }
    };
    let (patch_name, patch_level) = (patch.clone(), patch);
    let was = shown.clone();
    let rename = move |e: leptos::ev::FocusEvent| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let v = input.value().trim().to_string();
        if v.is_empty() {
            input.set_value(&was);
        } else if v != was {
            patch_name(UpdateSound { name: Some(v), ..Default::default() });
        }
    };
    let who = match snd.added_by {
        Some(u) => s.name(u, Some(space)),
        None => text("sounds.starter_by", &[]),
    };
    let delete = {
        let name = shown.clone();
        move |_| {
            let path = path.clone();
            s.confirm(&text("menu.delete_title", &[("name", &name)]), &text("sounds.delete_body", &[]), &text("menu.delete_ok", &[]), move || {
                let path = path.clone();
                spawn_local(async move {
                    if let Err(e) = api::act("DELETE", &path).await {
                        store().error(e);
                    }
                });
            });
        }
    };
    let play_label = text("sounds.play", &[("name", &shown)]);
    let line = format!("{} · {who}", sb::len_label(snd.duration_ms));
    let delete_label = text("sounds.delete", &[("name", &shown)]);
    view! {
        <div class="sb-row">
            <button class="sb-play" title=play_label.clone() aria-label=play_label on:click=move |_| sb::preview(&snd)><Icon name="play" size=14/></button>
            <div class="grow sb-row-text">
                <input class="sb-rename" maxlength=MAX_SOUND_NAME.to_string() value=shown aria-label=move || text("field.sound_name", &[])
                    on:keydown=|e| if e.key() == "Enter" {
                        let input: web_sys::HtmlInputElement = event_target(&e);
                        let _ = input.blur();
                    }
                    on:blur=rename/>
                <div class="muted small ellipsis">{line}</div>
            </div>
            <div class="slider-row sb-level">
                <input type="range" min="0" max="100" step="1" aria-label=move || text("sounds.level", &[]) prop:value=move || level.get().to_string()
                    on:input=move |e| level.set(event_target_value(&e).parse().unwrap_or(0))
                    on:change=move |_| patch_level(UpdateSound { volume: Some(level.get_untracked()), ..Default::default() })/>
                <span class="slider-value">{move || format!("{}%", level.get())}</span>
            </div>
            <button class="icon-btn danger" title=delete_label.clone() aria-label=delete_label on:click=delete><Icon name="trash" size=16/></button>
        </div>
    }
}
