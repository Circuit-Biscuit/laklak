//! The search box's filters: `from:` / `in:` / `has:` … words, the chips they become, and the
//! `/api/search` parameters the chips add.

use laklak_proto::Millis;

/// The "Filter by" rows, in board order: what to type, and the locale key of its hint.
pub const FILTERS: [(&str, &str); 6] = [
    ("from:", "search.hint.person"),
    ("in:", "search.hint.channel"),
    ("has:", "search.hint.has"),
    ("mentions:", "search.hint.person"),
    ("before: / after: / on:", "search.hint.date"),
    ("pinned:", "search.hint.yes"),
];
pub const HAS: [&str; 4] = ["image", "file", "link", "video"];
const KEYS: [&str; 8] = ["from", "in", "has", "mentions", "before", "after", "on", "pinned"];

/// `key` is one of `KEYS`; `value` is a user / channel id, a `HAS` kind, `YYYY-MM-DD`, or `true`.
#[derive(Debug, Clone, PartialEq)]
pub struct Chip {
    pub key: &'static str,
    pub label: String,
    pub value: String,
}

/// `"from:gr"` → `("from", "gr")`.
pub fn split_filter(word: &str) -> Option<(&'static str, &str)> {
    let (k, v) = word.split_once(':')?;
    KEYS.into_iter().find(|x| x.eq_ignore_ascii_case(k)).map(|k| (k, v))
}

/// `YYYY-MM-DD` only.
pub fn parse_day(s: &str) -> Option<(i32, u32, u32)> {
    let digits = s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let (y, m, d) = (s.get(..4)?.parse().ok()?, s.get(5..7)?.parse().ok()?, s.get(8..)?.parse().ok()?);
    // Years below 1000: a date input fires mid-typing, and JS `Date` reads 0–99 as 19xx.
    (digits && y >= 1000 && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

/// A filter typed out in full that needs no lookup: `has:image`, `pinned:yes`, `on:2026-11-28`.
pub fn typed_chip(word: &str) -> Option<Chip> {
    let (key, v) = split_filter(word)?;
    let v = v.to_lowercase();
    let ok = match key {
        "has" => HAS.contains(&v.as_str()),
        "pinned" => v == "yes",
        "before" | "after" | "on" => parse_day(&v).is_some(),
        _ => false,
    };
    ok.then(|| Chip { key, value: if key == "pinned" { "true".into() } else { v.clone() }, label: v })
}

/// `&`-prefixed query pairs. `midnight(y, m, d)` is local midnight starting that day; `d` may be 32
/// (JS `Date` rolls it into the next month, and gets DST right where +24 h would not).
pub fn params(chips: &[Chip], midnight: impl Fn(i32, u32, u32) -> Millis) -> String {
    let mut out = String::new();
    for c in chips {
        let day = |plus| parse_day(&c.value).map(|(y, m, d)| midnight(y, m, d + plus));
        let pair = match c.key {
            "from" => format!("&author_id={}", c.value),
            "in" => format!("&channel_id={}", c.value),
            "has" => format!("&has={}", c.value),
            "mentions" => format!("&mentions={}", c.value),
            "pinned" => "&pinned=true".into(),
            "before" => day(0).map(|t| format!("&until={t}")).unwrap_or_default(),
            "after" => day(1).map(|t| format!("&since={t}")).unwrap_or_default(),
            "on" => day(0).zip(day(1)).map(|(a, b)| format!("&since={a}&until={b}")).unwrap_or_default(),
            _ => String::new(),
        };
        out.push_str(&pair);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_params() {
        assert_eq!(split_filter("From:gr"), Some(("from", "gr")));
        assert_eq!(split_filter("map"), None);
        assert_eq!(parse_day("2026-11-28"), Some((2026, 11, 28)));
        assert_eq!(parse_day("2026-13-01"), None);
        assert_eq!(parse_day("2026-1-031"), None);
        assert_eq!(parse_day("0020-11-28"), None);
        assert_eq!(typed_chip("Has:Image"), Some(Chip { key: "has", label: "image".into(), value: "image".into() }));
        assert_eq!(typed_chip("pinned:yes"), Some(Chip { key: "pinned", label: "yes".into(), value: "true".into() }));
        assert_eq!(typed_chip("on:2026-11-28").map(|c| c.value), Some("2026-11-28".into()));
        assert_eq!(typed_chip("has:gif"), None);
        assert_eq!(typed_chip("from:grace"), None);
        let chip = |key, value: &str| Chip { key, label: value.into(), value: value.into() };
        let mid = |y: i32, m: u32, d: u32| (y as i64) * 10_000 + (m as i64) * 100 + d as i64; // fake, readable
        assert_eq!(params(&[chip("from", "7"), chip("has", "image"), chip("pinned", "true")], mid), "&author_id=7&has=image&pinned=true");
        assert_eq!(params(&[chip("on", "2026-01-31")], mid), "&since=20260131&until=20260132");
        assert_eq!(params(&[chip("before", "2026-01-31"), chip("after", "2026-01-01")], mid), "&until=20260131&since=20260102");
    }
}
