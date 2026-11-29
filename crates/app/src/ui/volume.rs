//! The person menu in a call: their volume, a stream volume, Mute for you, and the moderator rows.

use leptos::prelude::*;
use laklak_proto::*;

use super::icons::Icon;
use crate::i18n::{t, text, use_i18n};
use crate::store::store;
use crate::voice;

/// Right-click on a person: the usual menu, with the call controls above it when they're in your call.
pub fn open_user_menu(ev: &web_sys::MouseEvent, user: Id, space: Option<Id>) {
    let s = store();
    s.open_menu(ev, super::menu::user_menu(user, space));
    s.menu.update(|m| if let Some(m) = m { m.head = Some(user) });
}

/// The channel of your call they're in (not you).
pub fn call_of(user: Id) -> Option<Id> {
    let s = store();
    let ch = s.call.with_untracked(|c| c.channel)?;
    (user != s.me_id() && s.voice.with_untracked(|v| v.get(&user).is_some_and(|v| v.channel_id == ch))).then_some(ch)
}

/// Where the moderator rows apply: the call's space, and what I may do to `user` there.
fn mod_rights(user: Id) -> (Option<Id>, bool, bool) {
    let s = store();
    let Some(ch) = call_of(user) else { return (None, false, false) };
    let Some(sp) = s.channel(ch).and_then(|c| c.space_id) else { return (None, false, false) };
    let ok = s.outranks(sp, user);
    (Some(sp), ok && s.can_in(ch, perm::MUTE_MEMBERS), ok && s.can_in(ch, perm::MOVE_MEMBERS))
}

/// Pixel height of `CallControls`, for the off-screen check.
pub fn height(user: Id) -> i32 {
    let (_, mute, mv) = mod_rights(user);
    let sharing = store().voice.with_untracked(|v| v.get(&user).is_some_and(|v| v.screen));
    26 + 50 + if sharing { 76 } else { 0 } + 36 + 9 + if mute || mv { 28 + 34 * (mute as i32 + mv as i32) + 9 } else { 0 }
}

/// `label` is an i18n key.
#[component]
fn VolumeSlider(label: &'static str, user: Id, stream: bool) -> impl IntoView {
    let s = store();
    let get = move || s.settings.with(|st| *(if stream { &st.stream_volumes } else { &st.user_volumes }).get(&user).unwrap_or(&100));
    view! {
        <div class="pm-head">{move || text(label, &[])}</div>
        <div class="slider-row">
            <input type="range" aria-label=move || text(label, &[]) min="0" max="200" step="5" list="vol-ticks" prop:value=move || get().to_string()
                on:input=move |e| {
                    let v = event_target_value(&e).parse().unwrap_or(100);
                    s.settings.update(|st| { (if stream { &mut st.stream_volumes } else { &mut st.user_volumes }).insert(user, v); });
                }
                on:change=move |_| s.save_settings()/>
            <span class="slider-value">{move || format!("{}%", get())}</span>
        </div>
        <div class="vol-scale"><span>"0"</span><span>"100%"</span><span>"200%"</span></div>
    }
}

#[component]
pub fn CallControls(user: Id) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let (space, can_mute, can_move) = mod_rights(user);
    let muted = move || s.settings.with(|st| st.local_mutes.contains(&user));
    let sharing = move || s.voice.with(|v| v.get(&user).is_some_and(|v| v.screen));
    let server_muted = move || s.voice.with(|v| v.get(&user).is_some_and(|v| v.server_muted));
    view! {
        <datalist id="vol-ticks"><option value="100"></option></datalist>
        <div class="pm-head">{t!(i18n, volume.in_call)}</div>
        <VolumeSlider label="volume.user" user=user stream=false/>
        <Show when=sharing><VolumeSlider label="volume.stream" user=user stream=true/></Show>
        <button class="menu-item" aria-pressed=move || muted().to_string() on:click=move |_| s.update_settings(|st| {
            if st.local_mutes.contains(&user) { st.local_mutes.retain(|&x| x != user) } else { st.local_mutes.push(user) }
        })>
            <Icon name="speaker-off" size=16/>{t!(i18n, volume.mute)}
            {move || muted().then(|| view! { <span class="pm-check"><Icon name="check" size=16/></span> })}
        </button>
        {space.filter(|_| can_mute || can_move).map(|sp| view! {
            <div class="menu-sep"></div>
            <div class="pm-head">{t!(i18n, volume.moderator)}</div>
            {can_mute.then(|| view! {
                <button class="menu-item" on:click=move |_| {
                    s.menu.set(None);
                    voice::server_mute(sp, user, !server_muted());
                }>{move || text(if server_muted() { "volume.unmute_all" } else { "volume.mute_all" }, &[])}</button>
            })}
            {can_move.then(|| view! {
                <button class="menu-item danger" on:click=move |_| {
                    s.menu.set(None);
                    voice::disconnect_user(sp, user);
                }>{t!(i18n, volume.disconnect)}</button>
            })}
        })}
        <div class="menu-sep"></div>
    }
}
