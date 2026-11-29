//! The soundboard: who is playing what, the cooldown, and playing clips on this side of the call
//! (`glue.js` `soundPlay`). Nothing goes through the mic: every app in the call plays the clip itself.

use std::collections::HashMap;
use std::time::Duration;

use laklak_proto::{Id, MAX_SOUND_BYTES, MAX_SOUND_MS, PlaySound, SOUND_COOLDOWN_MS, SoundDef, perm};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::prelude::*;

use crate::store::{Settings, store};
use crate::{api, i18n, util};

#[wasm_bindgen(module = "/glue.js")]
extern "C" {
    #[wasm_bindgen(js_name = soundPlay)]
    fn js_play(url: &str, gain: f64, max_ms: u32);
    #[wasm_bindgen(js_name = soundDuration)]
    async fn js_duration(blob: &web_sys::Blob) -> JsValue;
}

/// A sound someone is playing now.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub sound: Id,
    pub name: String,
    pub ms: u32,
    pub started: f64,
}

// Arc signals belong to no owner: whichever component reads them first (a tile, a channel-list row) may be
// disposed long before the app is.

/// Who is playing which sound now (user → sound).
pub fn playing() -> ArcRwSignal<HashMap<Id, Playing>> {
    thread_local! { static P: ArcRwSignal<HashMap<Id, Playing>> = ArcRwSignal::new(HashMap::new()); }
    P.with(Clone::clone)
}

/// When I may play my next sound (`util::now()` ms).
pub fn ready_at() -> ArcRwSignal<f64> {
    thread_local! { static R: ArcRwSignal<f64> = ArcRwSignal::new(0.0); }
    R.with(Clone::clone)
}

/// The sound's name: its own, or an unrenamed starter's in `lang`.
pub fn name(s: &SoundDef, lang: &str) -> String {
    if !s.name.is_empty() {
        return s.name.clone();
    }
    s.starter
        .as_ref()
        .and_then(|k| laklak_proto::i18n::text(lang, &format!("sounds.starter.{k}"), &[]))
        .unwrap_or_else(|| "?".into())
}

/// "0:02": the length rounded to the nearest second, at least one.
pub fn len_label(ms: u32) -> String {
    let s = (ms.saturating_add(500) / 1000).max(1);
    format!("{}:{:02}", s / 60, s % 60)
}

/// Whole seconds left until `ready_at` (0 when ready).
pub fn wait_secs(ready_at: f64, now: f64) -> u32 {
    ((ready_at - now) / 1000.0).ceil().max(0.0) as u32
}

/// Soundboard volume × the sound's level × your overall volume, each 0-100.
fn level_gain(volume: u16, level: u8, master: u16) -> f64 {
    f64::from(volume.min(100)) / 100.0 * f64::from(level.min(100)) / 100.0 * f64::from(master.min(100)) / 100.0
}

/// How loud `player`'s sound plays for you: nothing when deafened, muted for you or with soundboard sounds off.
pub fn gain(st: &Settings, level: u8, player: Id, deafened: bool, master: u16) -> f64 {
    if !st.soundboard_on || deafened || st.local_mutes.contains(&player) {
        return 0.0;
    }
    level_gain(st.soundboard_volume, level, master)
}

/// (favorites, all) matching `query`, each sorted by name.
pub fn sections(sounds: &[SoundDef], favs: &[Id], query: &str, lang: &str) -> (Vec<SoundDef>, Vec<SoundDef>) {
    let q = i18n::fold(query.trim());
    let mut all: Vec<(String, SoundDef)> =
        sounds.iter().map(|s| (i18n::fold(&name(s, lang)), s.clone())).filter(|(n, _)| n.contains(&q)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let fav = all.iter().filter(|(_, s)| favs.contains(&s.id)).map(|(_, s)| s.clone()).collect();
    (fav, all.into_iter().map(|(_, s)| s).collect())
}

/// Before uploading: Ok = the `duration_ms` to send, Err = the locale key of why not (`ms` < 0: couldn't decode).
pub fn check_clip(filename: &str, size: u64, ms: f64) -> Result<u32, &'static str> {
    let ext = filename.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if !["mp3", "ogg", "wav"].contains(&ext.as_str()) {
        return Err("sounds.bad_type");
    }
    if size > MAX_SOUND_BYTES {
        return Err("sounds.too_big");
    }
    if ms < 0.0 {
        return Err("sounds.bad_type");
    }
    // 100 ms grace: a 5.0 s MP3 decodes a little longer (codec padding).
    if ms > f64::from(MAX_SOUND_MS + 100) {
        return Err("sounds.too_long");
    }
    Ok((ms.round() as u32).clamp(1, MAX_SOUND_MS))
}

/// (call channel, its space) when I'm in a Space call where I may use the soundboard.
pub fn available() -> Option<(Id, Id)> {
    let s = store();
    let (ch, connecting) = s.call.with(|c| (c.channel, c.connecting));
    let ch = ch.filter(|_| !connecting)?;
    let space = s.channel(ch)?.space_id?;
    (on_server() && s.can_in(ch, perm::USE_SOUNDBOARD)).then_some((ch, space))
}

/// The server I'm connected to has a soundboard (reactive).
pub fn on_server() -> bool {
    store().info.with(|i| i.as_ref().is_some_and(|i| server_has(&i.version)))
}

/// The server has a soundboard (0.15 and later). An older one has no sound routes, yet an admin there holds every
/// permission bit, Use soundboard included.
pub fn server_has(version: &str) -> bool {
    !crate::changelog::newer("0.15.0", version)
}

/// Ask the server to play a sound in my call.
pub fn play(sound: Id) {
    if wait_secs(ready_at().get_untracked(), util::now() as f64) > 0 {
        return;
    }
    spawn_local(async move {
        if let Err(e) = api::call::<_, ()>("POST", "/api/voice/sound", &PlaySound { sound_id: sound }).await {
            // `api::Error` doesn't carry `retry_after_ms`; one cooldown is a fair guess.
            if e.status == 429 {
                ready_at().set(util::now() as f64 + f64::from(SOUND_COOLDOWN_MS));
            }
            store().error(e);
        }
    });
}

/// Play a sound only for me (deafen and "Hear soundboard sounds" don't apply: I asked for it).
pub fn preview(sound: &SoundDef) {
    let s = store();
    let g = level_gain(s.settings.with_untracked(|x| x.soundboard_volume), sound.volume, s.prefs.with_untracked(|p| p.output_volume));
    js_play(&api::url(&sound.url), g, sound.duration_ms.min(MAX_SOUND_MS));
}

pub fn toggle_favorite(sound: Id) {
    store().update_settings(|x| match x.soundboard_favorites.iter().position(|&i| i == sound) {
        Some(i) => {
            x.soundboard_favorites.remove(i);
        }
        None => x.soundboard_favorites.push(sound),
    });
}

/// Someone played a sound (`Event::SoundPlay`): show it, and play it when I'm in that call.
pub fn on_play(channel: Id, user: Id, sound: SoundDef) {
    let s = store();
    let now = util::now() as f64;
    let ms = sound.duration_ms.min(MAX_SOUND_MS);
    playing().update(|m| {
        m.insert(user, Playing { sound: sound.id, name: name(&sound, i18n::current()), ms, started: now });
    });
    set_timeout(
        move || {
            playing().update(|m| {
                if m.get(&user).is_some_and(|p| p.started == now) {
                    m.remove(&user);
                }
            })
        },
        Duration::from_millis(u64::from(ms)),
    );
    if user == s.me_id() {
        ready_at().set(now + f64::from(ms + SOUND_COOLDOWN_MS));
    }
    let call = s.call.get_untracked();
    if call.channel == Some(channel) {
        let master = s.prefs.with_untracked(|p| p.output_volume);
        let g = s.settings.with_untracked(|st| gain(st, sound.volume, user, call.deafened, master));
        if g > 0.0 {
            js_play(&api::url(&sound.url), g, ms);
        }
    }
}

/// A clip's length in ms as this browser decodes it, -1 if it can't.
pub async fn clip_ms(file: &web_sys::Blob) -> f64 {
    js_duration(file).await.as_f64().unwrap_or(-1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_servers_with_a_soundboard() {
        // On a 0.14 server an admin's "every permission" includes Use soundboard, but the routes don't exist.
        assert!(server_has("0.15.0") && server_has("0.15.1") && server_has("0.16.0"));
        assert!(!server_has("0.14.0") && !server_has("0.13.3"));
    }

    fn snd(id: Id, name: &str, starter: Option<&str>) -> SoundDef {
        SoundDef { id, name: name.into(), starter: starter.map(Into::into), url: String::new(), duration_ms: 1000, volume: 100, added_by: None }
    }

    #[test]
    fn shared_state_outlives_whoever_reads_it_first() {
        // A tile or a channel-list row is often the first to read these; disposing it mustn't take them along.
        let owner = Owner::new();
        owner.with(|| (playing().get_untracked().len(), ready_at().get_untracked()));
        owner.cleanup();
        assert!(playing().with_untracked(|m| m.is_empty()));
        assert_eq!(ready_at().get_untracked(), 0.0);
    }

    #[test]
    fn sound_names_and_lengths() {
        assert_eq!(name(&snd(1, "", Some("crickets")), "tr"), "Cırcır böcekleri");
        assert_eq!(name(&snd(1, "Böcükler", Some("crickets")), "tr"), "Böcükler", "renamed starters keep their name");
        assert_eq!([200, 1400, 1500, 5000].map(len_label), ["0:01", "0:01", "0:02", "0:05"]);
        assert_eq!(wait_secs(10_000.0, 7_900.0), 3);
        assert_eq!(wait_secs(10_000.0, 10_000.0), 0);
        assert_eq!(wait_secs(10_000.0, 12_000.0), 0);
    }

    #[test]
    fn sound_gain() {
        let mut st = crate::store::Settings::default(); // soundboard on, 60%
        assert!((gain(&st, 50, 7, false, 100) - 0.3).abs() < 1e-9);
        assert!((gain(&st, 100, 7, false, 50) - 0.3).abs() < 1e-9, "your overall volume applies");
        assert_eq!(gain(&st, 100, 7, true, 100), 0.0, "deafened");
        st.local_mutes.push(7);
        assert_eq!(gain(&st, 100, 7, false, 100), 0.0, "muted for you");
        st.local_mutes.clear();
        st.soundboard_on = false;
        assert_eq!(gain(&st, 100, 7, false, 100), 0.0, "Hear soundboard sounds off");
    }

    #[test]
    fn search_and_favorites() {
        let all = [snd(1, "Kahkaha", None), snd(2, "", Some("applause")), snd(3, "İyi oyun", None)];
        let (fav, rest) = sections(&all, &[3, 99], "", "en");
        assert_eq!(fav.iter().map(|s| s.id).collect::<Vec<_>>(), [3], "a deleted favorite (99) is skipped");
        assert_eq!(rest.iter().map(|s| s.id).collect::<Vec<_>>(), [2, 3, 1], "Applause, İyi oyun, Kahkaha");
        let (_, hits) = sections(&all, &[], "iyi", "tr");
        assert_eq!(hits.iter().map(|s| s.id).collect::<Vec<_>>(), [3], "Turkish İ folds");
    }

    #[test]
    fn clips_are_checked_before_upload() {
        assert_eq!(check_clip("airhorn.MP3", 200_000, 2040.0), Ok(2040));
        assert_eq!(check_clip("long.ogg", 200_000, 5080.0), Ok(5000), "100 ms grace for codec padding");
        assert_eq!(check_clip("long.wav", 200_000, 5200.0), Err("sounds.too_long"));
        assert_eq!(check_clip("big.wav", 2_000_000, 1000.0), Err("sounds.too_big"));
        assert_eq!(check_clip("song.flac", 1000, 1000.0), Err("sounds.bad_type"));
        assert_eq!(check_clip("broken.mp3", 1000, -1.0), Err("sounds.bad_type"));
    }
}
