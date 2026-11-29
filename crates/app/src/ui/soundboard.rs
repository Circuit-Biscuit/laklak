//! The soundboard in the voice card (button, popover, who-played-it chip). Logic and playback: `crate::soundboard`.

use std::time::Duration;

use laklak_proto::{Id, SoundDef, perm};
use leptos::prelude::*;

use super::icons::Icon;
use crate::i18n::{self, text};
use crate::soundboard as sb;
use crate::store::{MenuItem, store};
use crate::util;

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
    move || {
        sb::available().map(|_| {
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
    request_animation_frame(move || {
        if let Some(f) = filter.get_untracked() {
            let _ = f.focus();
        }
    });
    let space = move || sb::available().map(|(_, sp)| sp);
    let data = move || {
        let sp = space()?;
        s.spaces.with(|v| v.iter().find(|x| x.id == sp).map(|x| (x.name.clone(), x.sounds.clone())))
    };
    let wait = move || sb::wait_secs(sb::ready_at().get(), now.get());
    let mine = move || sb::playing().with(|m| m.get(&me).map(|p| (p.sound, p.ms)));
    let volume = move || s.settings.with(|x| x.soundboard_volume);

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
        let favs = s.settings.with(|x| x.soundboard_favorites.clone());
        let (fav, all) = sb::sections(&sounds, &favs, &q.get(), i18n::current());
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
            {move || space().filter(|&sp| s.can(Some(sp), perm::MANAGE_SOUNDS)).map(|sp| view! {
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
