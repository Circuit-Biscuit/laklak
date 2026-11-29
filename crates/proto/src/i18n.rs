//! Shared text lookup over the workspace `locales/*.json` files.
//! The app compiles the same files with leptos_i18n; the server uses `text`.

use std::sync::OnceLock;

use serde_json::Value;

/// Picker order.
pub const LANGS: [&str; 3] = ["tr", "en", "de"];

static TR: OnceLock<Value> = OnceLock::new();
static EN: OnceLock<Value> = OnceLock::new();
static DE: OnceLock<Value> = OnceLock::new();

fn locale(lang: &str) -> &'static Value {
    let (cell, src) = match lang {
        "tr" => (&TR, include_str!("../../../locales/tr.json")),
        "de" => (&DE, include_str!("../../../locales/de.json")),
        _ => (&EN, include_str!("../../../locales/en.json")),
    };
    cell.get_or_init(|| serde_json::from_str(src).expect("locale file is valid JSON"))
}

fn lookup(lang: &str, key: &str) -> Option<&'static str> {
    key.split('.')
        .try_fold(locale(lang), |v, part| v.get(part))?
        .as_str()
}

/// Replace each `{{ name }}` (spaces optional) with its value from `args`.
fn fill(pattern: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                match args.iter().find(|(n, _)| *n == name) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text for a dotted key. Unknown lang or missing key falls back to English;
/// `None` only when English lacks the key too.
/// `lang` must be a normalized code (`tr`/`en`/`de`); call `normalize` first.
pub fn text(lang: &str, key: &str, args: &[(&str, &str)]) -> Option<String> {
    let pattern = lookup(lang, key).or_else(|| lookup("en", key))?;
    Some(fill(pattern, args))
}

/// Resolve error args: one named `x_key` holds a locale key; it becomes `x` with that key's text in `lang`.
/// Other args pass through.
pub fn fill_keys(lang: &str, args: &[(&str, &str)]) -> Vec<(String, String)> {
    args.iter()
        .map(|(k, v)| match k.strip_suffix("_key") {
            Some(name) => (name.to_string(), text(lang, v, &[]).unwrap_or_else(|| v.to_string())),
            None => (k.to_string(), v.to_string()),
        })
        .collect()
}

/// Map a locale tag such as `tr-TR` to one of the supported languages.
pub fn normalize(lang: &str) -> &'static str {
    let l = lang.to_ascii_lowercase();
    if l.starts_with("tr") {
        "tr"
    } else if l.starts_with("de") {
        "de"
    } else {
        "en"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_keys_resolves_key_args() {
        let out = fill_keys("tr", &[("perm_key", "perm.manage_roles"), ("max", "5")]);
        assert_eq!(out, vec![("perm".to_string(), "Rolleri yönet".to_string()), ("max".to_string(), "5".to_string())]);
    }
    use std::collections::{BTreeMap, BTreeSet};

    fn flatten(prefix: &str, v: &Value, out: &mut BTreeMap<String, String>) {
        match v {
            Value::Object(m) => {
                for (k, v) in m {
                    let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                    flatten(&p, v, out);
                }
            }
            Value::String(s) => {
                out.insert(prefix.to_string(), s.clone());
            }
            _ => panic!("locale value at {prefix} is not a string or object"),
        }
    }

    fn flat(lang: &str) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        flatten("", locale(lang), &mut m);
        m
    }

    fn placeholders(s: &str) -> BTreeSet<String> {
        s.split("{{").skip(1).filter_map(|r| r.split("}}").next()).map(|n| n.trim().to_string()).collect()
    }

    #[test]
    fn text_basic() {
        assert_eq!(text("tr", "lang.in_tr", &[]), Some("Türkçe".to_string()));
    }

    #[test]
    fn text_args() {
        assert_eq!(fill("{{ n }} yeni mesaj", &[("n", "3")]), "3 yeni mesaj");
        assert_eq!(fill("{{n}} x", &[("n", "3")]), "3 x");
    }

    #[test]
    fn fill_does_not_rescan_values() {
        assert_eq!(fill("{{ a }} {{ b }}", &[("a", "{{ b }}"), ("b", "x")]), "{{ b }} x");
        assert_eq!(fill("{{ z }} {{ a", &[]), "{{ z }} {{ a");
    }

    #[test]
    fn text_fallbacks() {
        assert_eq!(text("fr", "lang.device", &[]), Some("Device language".to_string()));
        assert_eq!(text("tr", "no.such.key", &[]), None);
    }

    #[test]
    fn normalize_cases() {
        for (i, o) in [("tr-TR", "tr"), ("TR", "tr"), ("de-AT", "de"), ("fr", "en"), ("", "en")] {
            assert_eq!(normalize(i), o);
        }
    }

    #[test]
    fn locales_same_keys() {
        let all: Vec<_> = LANGS.iter().map(|l| (*l, flat(l))).collect();
        let union: BTreeSet<_> = all.iter().flat_map(|(_, m)| m.keys().cloned()).collect();
        for (l, m) in &all {
            let missing: Vec<_> = union.iter().filter(|k| !m.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{l}.json is missing keys: {missing:?}");
        }
    }

    #[test]
    fn locales_same_placeholders() {
        let en = flat("en");
        for l in ["tr", "de"] {
            for (k, v) in flat(l) {
                if let Some(e) = en.get(&k) {
                    assert_eq!(placeholders(e), placeholders(&v), "placeholders differ for {k} in {l}");
                }
            }
        }
    }
}
