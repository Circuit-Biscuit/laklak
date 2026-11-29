//! Device presets: a microphone and output (and optionally a camera, input mode and noise suppression) saved
//! together under a name, switched in one go from the voice card, a keybind, Ctrl+K or Settings › Voice & video.
//! Stored with the other per-device prefs (`VoicePrefs::presets`); a preset's keybind is an ordinary custom
//! keybind with the action "preset:<id>".

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::i18n::text;
use crate::sound::{self, Sound};
use crate::store::{store, VoicePrefs};
use crate::{desktop, voice};

/// Icons and colours a preset can have.
pub const ICONS: [&str; 6] = ["monitor", "radio", "sofa", "laptop", "gamepad", "headphones"];
pub const COLORS: [&str; 4] = ["#30d5c8", "#f0609e", "#f6c344", "#7ee8a2"];

/// A preset's icon as an `Icon` name.
pub fn icon(name: &str) -> &'static str {
    ICONS.into_iter().find(|i| *i == name).unwrap_or("headphones")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DevicePreset {
    pub id: u32,
    pub name: String,
    pub icon: String,
    pub color: String,
    /// Device ids ("" = the system default) with the names they had when saved, for when they're unplugged.
    pub input: String,
    pub input_label: String,
    pub output: String,
    pub output_label: String,
    /// `None`: switching leaves the camera alone.
    pub camera: Option<String>,
    pub camera_label: String,
    /// `None`: keep. `Some(true)`: push to talk, `Some(false)`: voice activity.
    pub ptt: Option<bool>,
    /// `None`: keep. Else "off", "standard" or "strong" (`voice::noise_mode`).
    pub noise: Option<String>,
}

/// The devices this computer has now, refreshed when one is plugged in or out.
pub fn devices() -> ArcRwSignal<Vec<voice::Device>> {
    thread_local! { static D: ArcRwSignal<Vec<voice::Device>> = ArcRwSignal::new(vec![]); }
    D.with(Clone::clone)
}

pub fn refresh_devices() {
    spawn_local(async move { devices().set(voice::devices().await) });
}

pub fn init() {
    refresh_devices();
    if let Ok(md) = crate::util::window().navigator().media_devices() {
        let cb = Closure::<dyn FnMut()>::new(refresh_devices);
        let _ = md.add_event_listener_with_callback("devicechange", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

/// A device's name now, else the one saved with the preset.
pub fn label(kind: &str, id: &str, saved: &str) -> String {
    if id.is_empty() {
        return text("devices.default", &[]);
    }
    devices()
        .with(|d| d.iter().find(|d| d.kind == kind && d.id == id).map(|d| d.label.clone()))
        .unwrap_or_else(|| if saved.is_empty() { text("presets.unknown_device", &[]) } else { saved.into() })
}

/// The device is known to be unplugged. Without microphone permission the browser lists no ids, so then
/// nothing counts as missing.
fn gone(kind: &str, id: &str) -> bool {
    !id.is_empty() && devices().with(|d| d.iter().any(|d| d.kind == kind && !d.id.is_empty()) && !d.iter().any(|d| d.kind == kind && d.id == id))
}

/// Names of the preset's devices that aren't connected.
pub fn missing(p: &DevicePreset) -> Vec<String> {
    let mut out = vec![];
    if gone("audioinput", &p.input) {
        out.push(p.input_label.clone());
    }
    if gone("audiooutput", &p.output) && !(p.output_label == p.input_label && !out.is_empty()) {
        out.push(p.output_label.clone());
    }
    if let Some(c) = &p.camera {
        if gone("videoinput", c) {
            out.push(p.camera_label.clone());
        }
    }
    out
}

pub fn get(id: u32) -> Option<DevicePreset> {
    store().prefs.with(|p| p.presets.iter().find(|x| x.id == id).cloned())
}

/// The preset in use.
pub fn active() -> Option<DevicePreset> {
    store().prefs.with(|p| p.preset).and_then(get)
}

fn noise_flags(mode: &str) -> (bool, bool) {
    match mode {
        "off" => (false, false),
        "standard" => (true, false),
        _ => (true, true),
    }
}

/// The settings differ from the preset in use (a device picked by hand).
pub fn edited(v: &VoicePrefs, p: &DevicePreset) -> bool {
    v.input != p.input
        || v.output != p.output
        || p.camera.as_ref().is_some_and(|c| *c != v.camera)
        || p.ptt.is_some_and(|t| t != v.push_to_talk)
        || p.noise.as_deref().is_some_and(|n| n != voice::noise_mode(v))
}

/// The keybind that switches to a preset.
pub fn keybind(id: u32) -> Option<String> {
    let action = format!("preset:{id}");
    store().prefs.with(|p| p.keybinds.iter().find(|b| b.action == action && !b.keys.is_empty()).map(|b| desktop::combo_label(&b.keys)))
}

/// Save, and hand the new devices to a call and the keybinds to the desktop app.
fn commit() {
    let s = store();
    s.save_prefs();
    voice::apply_devices();
    voice::set_ptt_mode(s.prefs.with_untracked(|p| p.push_to_talk));
    desktop::sync_keybinds();
}

/// "Mic X · Output Y" for a preset (camera only when it sets one).
pub fn summary(p: &DevicePreset) -> String {
    let mut parts = vec![label("audioinput", &p.input, &p.input_label), label("audiooutput", &p.output, &p.output_label)];
    if let Some(c) = &p.camera {
        parts.push(label("videoinput", c, &p.camera_label));
    }
    // One headset is one name; all defaults is one "Default".
    parts.dedup();
    parts.join(" · ")
}

/// Put a preset's settings in place and make it the one in use. A device that isn't connected is skipped (the
/// current one stays). Returns the settings from before.
fn apply(p: &DevicePreset) -> VoicePrefs {
    let s = store();
    let id = p.id;
    let before = s.prefs.get_untracked();
    let skip_in = gone("audioinput", &p.input);
    let skip_out = gone("audiooutput", &p.output);
    let skip_cam = p.camera.as_ref().is_some_and(|c| gone("videoinput", c));
    s.prefs.update(|v| {
        if !skip_in {
            v.input = p.input.clone();
        }
        if !skip_out {
            v.output = p.output.clone();
        }
        if let (Some(c), false) = (&p.camera, skip_cam) {
            v.camera = c.clone();
        }
        if let Some(t) = p.ptt {
            v.push_to_talk = t;
        }
        if let Some(n) = &p.noise {
            (v.noise_suppression, v.noise_ai) = noise_flags(n);
        }
        v.preset = Some(id);
    });
    commit();
    before
}

/// Switch to a preset, with a sound and a toast that says what changed (or what's missing) and can undo it.
pub fn switch(id: u32) {
    let s = store();
    let Some(p) = get(id) else { return };
    let before = apply(&p);
    sound::play(Sound::Preset, s.settings.get_untracked().sounds);
    let missing = missing(&p);
    let msg = if missing.is_empty() {
        text("presets.switched", &[("name", &p.name), ("summary", &summary(&p))])
    } else {
        text("presets.switched_partly", &[("name", &p.name), ("missing", &missing.join(text("presets.and", &[]).as_str()))])
    };
    let back = before.preset.filter(|&b| b != id).and_then(get).map(|b| text("presets.back", &[("name", &b.name)])).unwrap_or_else(|| text("presets.undo", &[]));
    s.toast_with(msg, !missing.is_empty(), back, move || {
        let b = before.clone();
        store().prefs.update(|v| {
            v.input = b.input;
            v.output = b.output;
            v.camera = b.camera;
            v.push_to_talk = b.push_to_talk;
            v.noise_suppression = b.noise_suppression;
            v.noise_ai = b.noise_ai;
            v.preset = b.preset;
        });
        commit();
    });
}

/// The next preset in order, skipping ones with an unplugged device.
pub fn next() {
    let (list, cur) = store().prefs.with_untracked(|p| (p.presets.clone(), p.preset));
    let start = cur.and_then(|c| list.iter().position(|x| x.id == c)).map_or(0, |i| i + 1);
    let pick = (0..list.len()).map(|k| &list[(start + k) % list.len()]).find(|p| Some(p.id) != cur && missing(p).is_empty());
    match pick {
        Some(p) => switch(p.id),
        None => store().toast(text(if list.len() < 2 { "presets.save_another" } else { "presets.none_other" }, &[]), false),
    }
}

/// Save the devices in use now as a new preset (camera included; input mode and noise left alone) and use it.
pub fn save_current() -> u32 {
    let s = store();
    let v = s.prefs.get_untracked();
    let id = v.presets.iter().map(|p| p.id).max().unwrap_or(0) + 1;
    let n = v.presets.len();
    let mut name = text("presets.new_name", &[("n", &(n + 1).to_string())]);
    for k in n + 2.. {
        if !v.presets.iter().any(|p| p.name == name) {
            break;
        }
        name = text("presets.new_name", &[("n", &k.to_string())]);
    }
    let p = DevicePreset {
        id,
        name,
        icon: ICONS[n % ICONS.len()].into(),
        color: COLORS[n % COLORS.len()].into(),
        input_label: label("audioinput", &v.input, ""),
        input: v.input.clone(),
        output_label: label("audiooutput", &v.output, ""),
        output: v.output.clone(),
        camera_label: label("videoinput", &v.camera, ""),
        camera: Some(v.camera.clone()),
        ptt: None,
        noise: None,
    };
    s.prefs.update(|v| {
        v.presets.push(p);
        v.preset = Some(id);
    });
    s.save_prefs();
    id
}

/// Change a preset (the editor in Settings). The preset in use applies the change right away.
pub fn edit(id: u32, f: impl FnOnce(&mut DevicePreset)) {
    let s = store();
    s.prefs.update(|v| {
        if let Some(p) = v.presets.iter_mut().find(|p| p.id == id) {
            f(p);
        }
    });
    s.save_prefs();
    if s.prefs.with_untracked(|v| v.preset) == Some(id) {
        if let Some(p) = get(id) {
            apply(&p);
        }
    }
}

/// Put the devices in use now into the active preset (after picking one by hand).
pub fn update_active() {
    let s = store();
    let Some(id) = s.prefs.with_untracked(|p| p.preset) else { return };
    let v = s.prefs.get_untracked();
    edit(id, |p| {
        p.input_label = label("audioinput", &v.input, &p.input_label);
        p.input = v.input.clone();
        p.output_label = label("audiooutput", &v.output, &p.output_label);
        p.output = v.output.clone();
        if p.camera.is_some() {
            p.camera_label = label("videoinput", &v.camera, &p.camera_label);
            p.camera = Some(v.camera.clone());
        }
        if p.ptt.is_some() {
            p.ptt = Some(v.push_to_talk);
        }
        if p.noise.is_some() {
            p.noise = Some(voice::noise_mode(&v).into());
        }
    });
    s.toast(text("presets.updated", &[]), false);
}

pub fn delete(id: u32) {
    let s = store();
    let action = format!("preset:{id}");
    s.prefs.update(|v| {
        v.presets.retain(|p| p.id != id);
        v.keybinds.retain(|b| b.action != action);
        if v.preset == Some(id) {
            v.preset = None;
        }
    });
    s.save_prefs();
    desktop::sync_keybinds();
}

/// Move a preset to where another one is (dragged onto it in Settings).
pub fn move_to(id: u32, onto: u32) {
    let s = store();
    s.prefs.update(|v| {
        if let (Some(i), Some(j)) = (v.presets.iter().position(|p| p.id == id), v.presets.iter().position(|p| p.id == onto)) {
            let p = v.presets.remove(i);
            v.presets.insert(j, p);
        }
    });
    s.save_prefs();
}

/// Set (or with "" clear) a preset's keybind.
pub fn set_keybind(id: u32, keys: String) {
    let s = store();
    let action = format!("preset:{id}");
    s.prefs.update(|v| {
        v.keybinds.retain(|b| b.action != action);
        if !keys.is_empty() {
            v.keybinds.push(crate::store::Keybind { action, keys });
        }
    });
    s.save_prefs();
    desktop::sync_keybinds();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_ignores_kept_settings() {
        let v = VoicePrefs { input: "a".into(), output: "b".into(), camera: "c".into(), ..Default::default() };
        let mut p = DevicePreset { input: "a".into(), output: "b".into(), ..Default::default() };
        assert!(!edited(&v, &p));
        p.camera = Some("other".into());
        assert!(edited(&v, &p));
        p.camera = None;
        p.noise = Some(voice::noise_mode(&v).into());
        assert!(!edited(&v, &p));
        p.ptt = Some(!v.push_to_talk);
        assert!(edited(&v, &p));
    }
}
