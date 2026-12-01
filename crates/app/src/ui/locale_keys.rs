//! Every locale key the app looks up at runtime exists. `t!(i18n, a.b)` is checked by the compiler; the string
//! lookups (`tx`, `tt`, `text`, `rich`, "i18n:…" errors, keys in tables) are not, so this scans the sources.

use std::collections::BTreeSet;
use std::path::Path;

use laklak_proto::i18n::text;

fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Every plain string literal in `src` (no comments, no char literals).
fn literals(src: &str, out: &mut Vec<String>) {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            '/' if b.get(i + 1) == Some(&'/') => {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
            '\'' if b.get(i + 2) == Some(&'\'') || (b.get(i + 1) == Some(&'\\') && b.get(i + 3) == Some(&'\'')) => {
                i += if b[i + 1] == '\\' { 4 } else { 3 };
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < b.len() && b[i] != '"' {
                    if b[i] == '\\' {
                        i += 1;
                    }
                    s.push(b[i]);
                    i += 1;
                }
                out.push(s);
                i += 1;
            }
            _ => i += 1,
        }
    }
}

/// Present as is, or as a plural (`util::plural` looks up `<key>_one` / `<key>_other`).
fn en_has(key: &str) -> bool {
    text("en", key, &[]).is_some() || text("en", &format!("{key}_other"), &[]).is_some()
}

#[test]
fn every_runtime_key_exists() {
    let top: BTreeSet<String> = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(include_str!("../../../../locales/en.json"))
        .unwrap()
        .keys().cloned()
        .collect();
    let mut files = vec![];
    rs_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    files.retain(|f| !f.ends_with("locale_keys.rs"));
    let mut all = vec![];
    for f in &files {
        literals(&std::fs::read_to_string(f).unwrap(), &mut all);
    }
    let shaped = |s: &str| {
        s.contains('.') && s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'{' || b == b'}'))
    };
    let mut keys = BTreeSet::new();
    let mut families = BTreeSet::new();
    for l in &all {
        let l = l.strip_prefix("i18n:").unwrap_or(l);
        if shaped(l) && top.contains(l.split('.').next().unwrap()) {
            if l.contains('{') {
                families.insert(l.to_string());
            } else {
                keys.insert(l.to_string());
            }
        }
    }
    assert!(keys.len() >= 400, "scanner found only {} keys", keys.len());
    let missing: Vec<_> = keys.iter().filter(|k| !en_has(k)).collect();
    assert!(missing.is_empty(), "keys missing from en.json: {missing:?}");

    // Keys built at runtime: every one of their values, from the code lists that drive them.
    let mut built: Vec<String> = vec![];
    let mut add = |prefix: &str, ids: &[&str], suffix: &str| built.extend(ids.iter().map(|i| format!("{prefix}{i}{suffix}")));
    add("settings.keys.", &crate::desktop::KEYBIND_ACTIONS, "");
    add("settings.sound.", &crate::sound::MESSAGE_SOUNDS, "");
    add("sounds.starter.", &laklak_proto::STARTER_SOUNDS, "");
    add("settings.base.", &super::settings::BASE_THEMES, "");
    add("settings.grad.", &super::settings::GRADIENTS.iter().map(|g| g.id).collect::<Vec<_>>(), "");
    add("settings.accent.", &super::settings::ACCENTS.map(|a| a.1), "");
    add("settings.icon.", &super::settings::APP_ICONS, "");
    add("emoji.group.", &super::emoji::GROUPS.map(|g| g.2), "");
    add("call.preset.", &super::call::PRESET_KEYS, ".name");
    add("call.preset.", &super::call::PRESET_KEYS, ".what");
    add("glue.", &["no_mic", "reneg", "join_failed"], "");
    add("devices.noise_", &["off", "standard", "strong"], "");
    add("word.tab.", &["play", "stats", "board"], "");
    add("word.period.", &["week", "month", "all"], "");
    add("word.praise.p", &["1", "2", "3", "4", "5", "6"], "");
    add("search.head.", &["from", "in_ch", "has", "mentions", "before", "after", "on_date", "pinned"], "");
    add("settings.reports.res_", &["dismissed", "deleted", "suspended"], "");
    use laklak_proto::profile as pf;
    add("profile.bg.", &pf::GRADIENTS, "");
    add("profile.img.", &pf::IMAGES, "");
    add("profile.frame.", &pf::FRAMES, "");
    add("profile.block.", &pf::BLOCKS, "");
    add("badges.rarity.", &[pf::Rarity::Common, pf::Rarity::Uncommon, pf::Rarity::Rare, pf::Rarity::Epic, pf::Rarity::Legendary].map(|r| r.key()), "");
    let auto: Vec<String> = pf::AUTO_BADGES.iter().map(|(k, g, _)| format!("{k}_{g}")).chain(["since".to_string()]).collect();
    built.extend(auto.iter().flat_map(|k| [format!("badges.{k}.name"), format!("badges.{k}.what")]));
    for (flag, _, _, group) in laklak_proto::perm::LIST {
        let k = laklak_proto::perm::key(flag);
        built.extend([format!("settings.group.{}", group.to_lowercase()), format!("perm.{k}"), format!("settings.perm.{k}_hint")]);
    }
    built.extend((1..=18).flat_map(|n| [format!("modals.sc.k{n}"), format!("modals.sc.d{n}")]));
    built.extend((0..12).map(|m| format!("date.month.m{m}")));
    built.extend((0..7).map(|d| format!("date.weekday.d{d}")));
    let missing: Vec<_> = built.iter().filter(|k| !en_has(k)).collect();
    assert!(missing.is_empty(), "built keys missing from en.json: {missing:?}");

    // Every family in the code has a list above (else a new one slipped in unchecked).
    for f in &families {
        let prefix = &f[..f.find('{').unwrap()];
        assert!(built.iter().any(|k| k.starts_with(prefix)) || *f == "error.{c}", "no coverage for dynamic key {f}");
    }
}
