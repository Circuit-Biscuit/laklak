//! Interface language: leptos_i18n over the workspace `locales/*.json`, plus language choice and Turkish-aware casing.

use laklak_proto::i18n::normalize;

leptos_i18n::load_locales!();

use leptos::prelude::{GetUntracked, WithUntracked};
use leptos_i18n::I18nContext;

#[allow(unused_imports)]
pub use i18n::{I18nContextProvider, Locale, t, t_string, use_i18n};

use crate::{store, util};

/// Key in local storage for the language this device shows.
const KEY: &str = "laklak.lang";
/// Set only by a signed-out pick, so the next sign-in can hand that pick to an account that has no language yet.
const PICKED: &str = "laklak.lang.picked";

/// The signed-out pick to give the account at sign-in: only when the account has no language of its own.
pub fn login_pick(settings_lang: &str, picked: bool, stored: Option<&str>) -> Option<&'static str> {
    let code = ["tr", "de", "en"].into_iter().find(|c| Some(*c) == stored)?;
    (settings_lang.is_empty() && picked).then_some(code)
}

/// The stored choice if it is a known language, else the first browser language we have, else English.
pub fn resolve_lang(stored: Option<&str>, navigator: &[String]) -> &'static str {
    let known = |l: &str| ["tr", "de", "en"].iter().copied().find(|k| l.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(k)));
    stored.filter(|l| !l.is_empty()).and_then(known).or_else(|| navigator.iter().find_map(|l| known(l))).unwrap_or("en")
}

/// The synced choice wins; empty means this device decides.
pub fn effective_lang(settings_lang: &str, local: &str) -> &'static str {
    normalize(if settings_lang.is_empty() { local } else { settings_lang })
}

thread_local! {
    /// The locale handle, kept here because gateway callbacks run outside any component and can't `use_i18n`.
    static CTX: std::cell::Cell<Option<I18nContext<Locale>>> = const { std::cell::Cell::new(None) };
}

fn ctx() -> I18nContext<Locale> {
    CTX.get().expect("i18n::init runs at startup")
}

/// The language this device asks for (browser languages), whatever was picked.
pub fn device_lang() -> &'static str {
    let nav: Vec<String> = util::window().navigator().languages().iter().filter_map(|l| l.as_string()).collect();
    resolve_lang(None, &nav)
}

/// The picker's choice: "tr", "en", "de", or "" for "follow this device".
/// Signed in, the choice is saved to the synced settings (one save, with `ui_lang`); signed out it only lives on this device
/// (where "" forgets the stored language so the browser's keeps deciding, and a later sign-in lets the account's choice win).
pub fn pick(choice: &str) {
    let code = if choice.is_empty() { device_lang() } else { normalize(choice) };
    show(code);
    if choice.is_empty() {
        util::storage_remove(KEY);
    } else {
        util::storage_set(KEY, code);
    }
    let s = store::store();
    if s.me.get_untracked().is_none() {
        if choice.is_empty() { util::storage_remove(PICKED) } else { util::storage_set(PICKED, "1") }
    }
    if s.me.get_untracked().is_some() && s.settings.with_untracked(|st| st.lang != choice || st.ui_lang != code) {
        s.update_settings(|st| {
            st.lang = choice.into();
            st.ui_lang = code.into();
        });
    }
}

/// Show `code`.
fn show(code: &'static str) {
    ctx().set_locale(match code {
        "tr" => Locale::tr,
        "de" => Locale::de,
        _ => Locale::en,
    });
    crate::desktop::set_tray_labels(code);
}

/// Another device's, or the account's, choice: show it, and keep a real choice (not "follow device") on this device.
fn adopt(settings_lang: &str) -> &'static str {
    let code = effective_lang(settings_lang, peek());
    show(code);
    if !settings_lang.is_empty() {
        util::storage_set(KEY, code);
    }
    code
}

/// The language shown now; reactive, so views that use it follow a change.
pub fn current() -> &'static str {
    lang_of(CTX.get().map(|c| c.get_locale()))
}

fn peek() -> &'static str {
    lang_of(CTX.get().map(|c| c.get_locale_untracked()))
}

fn lang_of(l: Option<Locale>) -> &'static str {
    match l {
        Some(Locale::tr) => "tr",
        Some(Locale::de) => "de",
        _ => "en",
    }
}

/// Settings loaded at sign-in: follow their language choice, and record it as `ui_lang`.
pub fn follow(settings_lang: &str) {
    let picked = util::storage_get(PICKED).is_some();
    util::storage_remove(PICKED);
    if let Some(code) = login_pick(settings_lang, picked, util::storage_get(KEY).as_deref()) {
        pick(code);
        return;
    }
    let code = adopt(settings_lang);
    let s = store::store();
    // Before the synced settings arrived there is nothing to save yet.
    if s.me.get_untracked().is_some() && s.settings.with_untracked(|st| st.ui_lang != code) {
        s.update_settings(|st| st.ui_lang = code.into());
    }
}

/// Another device changed the settings: follow its choice. Doesn't write `ui_lang` back, or two devices would echo each other forever.
pub fn follow_remote(settings_lang: &str) {
    if settings_lang.is_empty() {
        // Back to "follow this device": forget the stored choice and use the browser's language.
        util::storage_remove(KEY);
        show(device_lang());
    } else {
        adopt(settings_lang);
    }
}

/// Text with `{{ name }}` values filled in, in the language shown now (reactive). For strings leptos_i18n can't interpolate into plain text.
pub fn text(key: &str, args: &[(&str, &str)]) -> String {
    laklak_proto::i18n::text(current(), key, args).unwrap_or_default()
}

/// First start, inside the provider: the stored language, else the browser's.
pub fn init() {
    CTX.set(Some(use_i18n()));
    let nav: Vec<String> = util::window().navigator().languages().iter().filter_map(|l| l.as_string()).collect();
    // Not stored: a device with no choice keeps following the browser.
    show(resolve_lang(util::storage_get(KEY).as_deref(), &nav));
}

/// Upper-case for display. Turkish keeps the dot: i → İ, ı → I.
pub fn upper(s: &str, lang: &str) -> String {
    if lang == "tr" { s.replace('i', "İ").replace('ı', "I").to_uppercase() } else { s.to_uppercase() }
}

/// Case-insensitive comparison key for filters: İ, I and ı all fold to `i`, so Turkish and English typing both match.
pub fn fold(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).map(|c| if c == 'ı' { 'i' } else { c }).filter(|&c| c != '\u{307}').collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nav(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn resolve_lang_cases() {
        assert_eq!(resolve_lang(None, &nav(&["tr-TR"])), "tr");
        assert_eq!(resolve_lang(None, &nav(&["fr-FR", "de-AT"])), "de");
        assert_eq!(resolve_lang(None, &[]), "en");
        assert_eq!(resolve_lang(Some("de"), &nav(&["tr"])), "de");
        assert_eq!(resolve_lang(Some(""), &nav(&["tr"])), "tr");
    }

    #[test]
    fn login_pick_cases() {
        assert_eq!(login_pick("", true, Some("tr")), Some("tr"));
        assert_eq!(login_pick("de", true, Some("tr")), None);
        assert_eq!(login_pick("", false, Some("tr")), None);
        assert_eq!(login_pick("", true, None), None);
        assert_eq!(resolve_lang(Some("é"), &[]), "en");
    }

    #[test]
    fn effective_lang_cases() {
        assert_eq!(effective_lang("de", "tr"), "de");
        assert_eq!(effective_lang("", "tr"), "tr");
    }

    #[test]
    fn upper_turkish() {
        assert_eq!(upper("istanbul ılık", "tr"), "İSTANBUL ILIK");
        assert_eq!(upper("istanbul", "en"), "ISTANBUL");
    }

    #[test]
    fn fold_turkish() {
        assert_eq!(fold("KIRMIZI"), fold("kırmızı"));
        assert_eq!(fold("İstanbul"), "istanbul");
        assert_eq!(fold("ISTANBUL"), "istanbul");
    }
}
