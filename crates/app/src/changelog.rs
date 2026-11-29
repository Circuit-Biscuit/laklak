//! CHANGELOG.md, compiled in and parsed for What's new (popup after an update, Settings › What's new).

pub const TEXT: &str = include_str!("../../../CHANGELOG.md");
pub const TEXT_TR: &str = include_str!("../../../CHANGELOG.tr.md");
pub const TEXT_DE: &str = include_str!("../../../CHANGELOG.de.md");
/// localStorage key: the version whose notes this device has seen.
pub const SEEN_KEY: &str = "laklak.whats_new_seen";
/// The last version without What's new.
pub const BEFORE_WHATS_NEW: &str = "0.13.3";

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub heading: String,
    pub entries: Vec<String>,
}

/// Headings (start of) of the operator sections, per language: en, tr, de. The app hides them.
const OPERATOR_HEADINGS: [&str; 3] = ["For people who", "Laklak'ı kuranlar", "Für alle, die Laklak"];

/// Released versions, newest first. Skips `## Unreleased` and sections for operators ("For people who …").
pub fn parse(md: &str) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    let (mut in_release, mut in_entry, mut blank) = (false, false, false);
    for line in md.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            in_release = false;
            in_entry = false;
            if let Some((v, rest)) = h.strip_prefix('[').and_then(|h| h.split_once(']')) {
                let date = rest.trim_matches(|c| c == ' ' || c == '—').into();
                out.push(Release { version: v.into(), date, sections: Vec::new() });
                in_release = true;
            }
            continue;
        }
        let Some(r) = out.last_mut().filter(|_| in_release) else { continue };
        if let Some(h) = line.strip_prefix("### ") {
            r.sections.push(Section { heading: h.trim().into(), entries: Vec::new() });
            in_entry = false;
        } else if let Some(e) = line.strip_prefix("- ") {
            if r.sections.is_empty() {
                r.sections.push(Section { heading: String::new(), entries: Vec::new() });
            }
            r.sections.last_mut().unwrap().entries.push(e.trim().into());
            (in_entry, blank) = (true, false);
        } else if line.trim().is_empty() {
            blank = true;
        } else if in_entry && line.starts_with(' ') {
            let entry = r.sections.last_mut().unwrap().entries.last_mut().unwrap();
            let t = line.trim();
            entry.push_str(if blank { "\n\n" } else if t.starts_with("- ") { "\n" } else { " " });
            entry.push_str(t);
            blank = false;
        } else {
            in_entry = false;
        }
    }
    for r in &mut out {
        r.sections.retain(|s| !OPERATOR_HEADINGS.iter().any(|p| s.heading.starts_with(p)));
    }
    out
}

/// The releases in `lang`'s changelog; versions it lacks (older ones aren't translated) come from English,
/// in English file order. Unknown languages are English.
pub fn releases(lang: &str) -> Vec<Release> {
    let text = match lang { "tr" => TEXT_TR, "de" => TEXT_DE, _ => return parse(TEXT) };
    releases_of(&parse(TEXT), parse(text))
}

fn releases_of(en: &[Release], local: Vec<Release>) -> Vec<Release> {
    en.iter().map(|e| local.iter().find(|l| l.version == e.version).unwrap_or(e).clone()).collect()
}

/// An entry's bold lead phrase, or its first sentence.
pub fn lead(entry: &str) -> &str {
    if let Some(b) = entry.strip_prefix("**").and_then(|r| r.find("**").map(|i| &r[..i])) {
        return b.strip_suffix([':', '.']).unwrap_or(b);
    }
    let s = entry.split_once(". ").map_or(entry, |(a, _)| a);
    s.strip_suffix('.').unwrap_or(s)
}

fn version(s: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = s.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    v.try_into().ok()
}

/// `a > b` as versions; false if either isn't `x.y.z`.
pub fn newer(a: &str, b: &str) -> bool {
    matches!((version(a), version(b)), (Some(a), Some(b)) if a > b)
}

/// Releases after `seen` up to `current`, newest first.
pub fn since(releases: Vec<Release>, seen: &str, current: &str) -> Vec<Release> {
    releases.into_iter().filter(|r| newer(&r.version, seen) && !newer(&r.version, current)).collect()
}

/// Show the popup? Never on a device's first run (`seen` is `None`).
pub fn should_show(seen: Option<&str>, current: &str, enabled: bool) -> bool {
    seen.is_some_and(|s| enabled && newer(current, s))
}

/// "2026-11-28" → "28 Nov 2026", as on the board; anything else as it is.
pub fn date(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut p = iso.splitn(3, '-');
    let (y, m, d) = (p.next(), p.next().and_then(|m| m.parse::<usize>().ok()), p.next());
    match (y, m.and_then(|m| MONTHS.get(m.wrapping_sub(1))), d) {
        (Some(y), Some(m), Some(d)) => format!("{} {m} {y}", d.trim_start_matches('0')),
        _ => iso.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Changelog\n\n## Unreleased\n\n### New\n\n- **Skip me** not released.\n\n\
## [0.2.0] — 2026-11-20\n\n### New\n\n- **Pin notes:** deletable,\n  and gone on unpin.\n- Plain entry. More text.\n- **Presets:**\n  - one,\n    still one.\n  - two\n\n  Later para.\n\n\
### For people who run or build Laklak\n\n- **Hidden** operator note.\n\n\
## [0.1.0] — 2026-11-19\n\nFirst version.\n\n- **Chat:** spaces.\n";

    #[test]
    fn versions_sections_entries() {
        let r = parse(SAMPLE);
        assert_eq!(r.iter().map(|x| (x.version.as_str(), x.date.as_str())).collect::<Vec<_>>(),
            [("0.2.0", "2026-11-20"), ("0.1.0", "2026-11-19")]);
        assert_eq!(r[0].sections, [Section { heading: "New".into(),
            entries: vec!["**Pin notes:** deletable, and gone on unpin.".into(), "Plain entry. More text.".into(),
                "**Presets:**\n- one, still one.\n- two\n\nLater para.".into()] }]);
        assert_eq!(r[1].sections, [Section { heading: "".into(), entries: vec!["**Chat:** spaces.".into()] }]);
    }

    #[test]
    fn releases_fall_back_per_version() {
        let en = parse("## [0.14.0] — 2026-12-01

### New

- **A.** en

## [0.13.3] — 2026-11-28

### Added

- **B.** en
");
        let tr = parse("## [0.14.0] — 2026-12-01

### Yeni

- **A.** tr

### Laklak'ı kuranlar için

- **Gizli.** x
");
        let r = releases_of(&en, tr);
        assert_eq!(r.iter().map(|x| (x.version.as_str(), x.sections[0].heading.as_str())).collect::<Vec<_>>(),
            [("0.14.0", "Yeni"), ("0.13.3", "Added")]);
        assert_eq!(r[0].sections.len(), 1, "translated operator section is hidden");
        assert_eq!(releases("xx"), parse(TEXT), "unknown language is English");
        assert!(["tr", "de"].iter().all(|l| releases(l).iter().map(|x| &x.version).eq(parse(TEXT).iter().map(|x| &x.version))));
    }

    /// `## Unreleased` isn't parsed, so compare its shape in the raw text: sections and entries line up.
    #[test]
    fn translated_unreleased_matches_english() {
        let shape = |t: &str| {
            let u = t.split("
## Unreleased
").nth(1).unwrap().split("
## [").next().unwrap();
            let l = |p: &str| u.lines().filter(|x| x.starts_with(p)).count();
            (l("### "), l("- **"), l("- "))
        };
        assert_eq!(shape(TEXT_TR), shape(TEXT));
        assert_eq!(shape(TEXT_DE), shape(TEXT));
        for (t, l) in [(TEXT_TR, "tr"), (TEXT_DE, "de")] {
            let h: Vec<_> = t.lines().filter(|x| x.starts_with("### ")).collect();
            assert!(h.iter().all(|x| !["### New", "### Changed", "### Fixed", "### Added", "### Security", "### Removed"].contains(x)), "{l}: untranslated heading in {h:?}");
        }
        assert!(TEXT_TR.contains("
### Laklak'ı kuranlar") && TEXT_DE.contains("
### Für alle, die Laklak"));
    }

    #[test]
    fn lead_phrases() {
        assert_eq!(lead("**Pin notes:** deletable"), "Pin notes");
        assert_eq!(lead("**Device presets** for people"), "Device presets");
        assert_eq!(lead("**Sign-in tokens stay out of URLs.** The app"), "Sign-in tokens stay out of URLs");
        assert_eq!(lead("Plain entry. More text."), "Plain entry");
        assert_eq!(lead("No full stop"), "No full stop");
        assert_eq!(date("2026-11-05"), "5 Nov 2026");
        assert_eq!(date("2026-13-05"), "2026-13-05");
    }

    #[test]
    fn version_order_and_since() {
        assert!(newer("0.14.0", "0.13.3"));
        assert!(newer("0.13.10", "0.13.9"));
        assert!(!newer("0.13.3", "0.13.3"));
        assert!(!newer("Unreleased", "0.1.0"));
        let v = |r: Vec<Release>| r.into_iter().map(|x| x.version).collect::<Vec<_>>();
        assert_eq!(v(since(parse(SAMPLE), "0.0.9", "0.2.0")), ["0.2.0", "0.1.0"]);
        assert_eq!(v(since(parse(SAMPLE), "0.1.0", "0.2.0")), ["0.2.0"]);
        assert_eq!(v(since(parse(SAMPLE), "0.0.9", "0.1.0")), ["0.1.0"]);
    }

    #[test]
    fn when_to_show() {
        assert!(!should_show(None, "0.14.0", true), "first run on a device: silent");
        assert!(should_show(Some("0.13.3"), "0.14.0", true));
        assert!(!should_show(Some("0.13.3"), "0.14.0", false), "switched off");
        assert!(!should_show(Some("0.14.0"), "0.14.0", true));
        assert!(!should_show(Some("0.15.0"), "0.14.0", true), "downgrade");
    }

    #[test]
    fn real_changelog() {
        let r = parse(TEXT);
        assert_eq!(r[0].version, env!("CARGO_PKG_VERSION"), "the top released section is this version");
        assert!(r.iter().all(|x| !x.sections.is_empty() && x.sections.iter().all(|s| !s.entries.is_empty())));
        assert!(r.iter().flat_map(|x| &x.sections).all(|s| !s.heading.starts_with("For people who")));
        let bad: Vec<_> = r.iter().flat_map(|x| &x.sections).flat_map(|s| &s.entries).map(|e| lead(e))
            .filter(|l| l.is_empty() || l.contains(['*', '`']) || l.ends_with("e.g")).collect();
        assert!(bad.is_empty(), "summaries must be plain text: {bad:#?}");
        let v0133 = r.iter().find(|x| x.version == "0.13.3").unwrap();
        assert_eq!(v0133.sections.iter().map(|s| (s.heading.as_str(), s.entries.iter().map(|e| lead(e)).collect::<Vec<_>>())).collect::<Vec<_>>(),
            [("Added", vec!["Device presets", "Switch from the voice card", "Switch without looking"]), ("Changed", vec!["Jost for all text"])]);
        assert_eq!(r.iter().find(|x| x.version == "0.1.0").unwrap().sections[0].entries.len(), 8);
        let v0100 = &r.iter().find(|x| x.version == "0.10.0").unwrap().sections[0];
        assert_eq!(v0100.entries.len(), 3, "blank lines inside an entry don't split it");
        assert!(v0100.entries[0].contains("\n- Whether to share the sound.\n\nWhile you're live"));
    }
}
