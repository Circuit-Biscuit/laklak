//! Small helpers: time, formatting, storage, colors.

use laklak_proto::{Id, Millis};
use wasm_bindgen::JsCast;

pub fn now() -> Millis {
    js_sys::Date::now() as Millis
}

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

/// GET a JSON document from another site (it must allow CORS).
pub async fn fetch_json<T: serde::de::DeserializeOwned>(url: &str) -> Option<T> {
    let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(window().fetch_with_str(url)).await.ok()?.dyn_into().ok()?;
    if !resp.ok() {
        return None;
    }
    let text = wasm_bindgen_futures::JsFuture::from(resp.text().ok()?).await.ok()?.as_string()?;
    serde_json::from_str(&text).ok()
}

pub fn storage_get(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

pub fn storage_set(key: &str, value: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.set_item(key, value);
    }
}

pub fn storage_remove(key: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.remove_item(key);
    }
}

/// Unique enough for message nonces and element ids.
pub fn nonce() -> String {
    format!("{:x}{:08x}", now(), (js_sys::Math::random() * u32::MAX as f64) as u32)
}

fn date_parts(ms: Millis) -> js_sys::Date {
    js_sys::Date::new(&(ms as f64).into())
}

fn hm(d: &js_sys::Date) -> String {
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

fn day_key(d: &js_sys::Date) -> (u32, u32, u32) {
    (d.get_full_year(), d.get_month(), d.get_date())
}

fn tx(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    laklak_proto::i18n::text(lang, key, args).unwrap_or_default()
}

fn cur() -> &'static str {
    crate::i18n::current()
}

/// Text for `key_one` or `key_other` by `n`, with `{{ count }}` set (plus `extra`).
pub fn plural(lang: &str, key: &str, n: usize, extra: &[(&str, &str)]) -> String {
    let c = n.to_string();
    let mut args = vec![("count", c.as_str())];
    args.extend_from_slice(extra);
    tx(lang, &format!("{key}_{}", if n == 1 { "one" } else { "other" }), &args)
}

fn month(lang: &str, m0: u32) -> String {
    tx(lang, &format!("date.month.m{m0}"), &[])
}

/// "Today at 14:03", "Yesterday at 09:12", "03/11/2026 17:40".
pub fn timestamp(ms: Millis) -> String {
    let (d, lang) = (date_parts(ms), cur());
    let today = date_parts(now());
    let yesterday = date_parts(now() - 86_400_000);
    if day_key(&d) == day_key(&today) {
        tx(lang, "date.today_at", &[("time", &hm(&d))])
    } else if day_key(&d) == day_key(&yesterday) {
        tx(lang, "date.yesterday_at", &[("time", &hm(&d))])
    } else {
        fmt_short(lang, d.get_date(), d.get_month() + 1, d.get_full_year(), &hm(&d))
    }
}

/// `month` is 1-based (unlike `month0` in `fmt_long`/`fmt_day`).
pub fn fmt_short(lang: &str, day: u32, month: u32, year: u32, time: &str) -> String {
    tx(lang, "date.short", &[("dd", &format!("{day:02}")), ("mm", &format!("{month:02}")), ("yyyy", &year.to_string()), ("time", time)])
}

/// "14:03" for grouped messages.
pub fn short_time(ms: Millis) -> String {
    hm(&date_parts(ms))
}

/// "Friday, 20 November 2026 at 14:03" for tooltips.
pub fn long_time(ms: Millis) -> String {
    let d = date_parts(ms);
    fmt_long(cur(), d.get_day(), d.get_date(), d.get_month(), d.get_full_year(), &hm(&d))
}

/// `weekday`: 0 = Sunday. `month0`: 0 = January.
pub fn fmt_long(lang: &str, weekday: u32, day: u32, month0: u32, year: u32, time: &str) -> String {
    tx(lang, "date.long", &[
        ("weekday", &tx(lang, &format!("date.weekday.d{weekday}"), &[])),
        ("day", &day.to_string()),
        ("month", &month(lang, month0)),
        ("year", &year.to_string()),
        ("time", time),
    ])
}

/// "20 November 2026" for day dividers.
pub fn day_label(ms: Millis) -> String {
    let d = date_parts(ms);
    fmt_day(cur(), d.get_date(), d.get_month(), d.get_full_year())
}

pub fn fmt_day(lang: &str, day: u32, month0: u32, year: u32) -> String {
    tx(lang, "date.day", &[("day", &day.to_string()), ("month", &month(lang, month0)), ("year", &year.to_string())])
}

pub fn same_day(a: Millis, b: Millis) -> bool {
    day_key(&date_parts(a)) == day_key(&date_parts(b))
}

/// A quick, mostly sideways stroke on a touch screen: at least 60 px across, under half that up or down, under 800 ms.
pub fn is_swipe(dx: i32, dy: i32, ms: i64) -> bool {
    dx.abs() >= 60 && dy.abs() * 2 < dx.abs() && ms < 800
}

/// Save a file: the browser downloads it; the desktop and Android apps open it in the system browser.
pub fn save_url(url: &str) {
    use wasm_bindgen::JsCast;
    if crate::desktop::is_tauri() {
        crate::desktop::open_url(url);
        return;
    }
    let Some(a) = window().document().and_then(|d| d.create_element("a").ok()) else { return };
    let _ = a.set_attribute("href", url);
    let _ = a.set_attribute("download", "");
    if let Ok(a) = a.dyn_into::<web_sys::HtmlElement>() {
        a.click();
    }
}

pub fn file_size(bytes: u64) -> String {
    fmt_size(cur(), bytes)
}

pub fn fmt_size(lang: &str, bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{bytes} B") } else { format!("{} {}", format!("{v:.1}").replace('.', &tx(lang, "num.decimal", &[])), UNITS[u]) }
}

/// Stable colour per user for avatars without a picture: one of the `--av-N` tokens in style.css,
/// so the theme picks the palette (Splash uses its four accents).
pub fn avatar_color(id: Id) -> &'static str {
    const COLORS: [&str; 8] =
        ["var(--av-0)", "var(--av-1)", "var(--av-2)", "var(--av-3)", "var(--av-4)", "var(--av-5)", "var(--av-6)", "var(--av-7)"];
    COLORS[(id.unsigned_abs() as usize / 7) % COLORS.len()]
}

pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let a = words.next().and_then(|w| w.chars().next());
    let b = words.next().and_then(|w| w.chars().next());
    crate::i18n::upper(&a.into_iter().chain(b).collect::<String>(), crate::i18n::current())
}

/// Sort key for people's names: A–Z ignoring case, with Turkish letters in Turkish order (c < ç < d, h < ı < i,
/// o < ö < p, …) instead of after z. `I` is taken as Turkish dotless (Irmak, Işıl), so English names like Isaac
/// sort just before the i-names; â/î/û (Kâmil) count as a/i/u. ponytail: full locale collation (ICU) if needed.
pub fn name_key(name: &str) -> Vec<(char, bool)> {
    let turkish = |c| match c {
        'ç' => ('c', true),
        'ğ' => ('g', true),
        'ı' => ('h', true),
        'ö' => ('o', true),
        'ş' => ('s', true),
        'ü' => ('u', true),
        'â' => ('a', false),
        'î' => ('i', false),
        'û' => ('u', false),
        c => (c, false),
    };
    // İ lowercases to i + combining dot; drop the dot.
    name.chars().map(|c| if c == 'I' { 'ı' } else { c }).flat_map(char::to_lowercase).filter(|&c| c != '\u{307}').map(turkish).collect()
}

pub fn copy_text(text: &str) {
    let _ = window().navigator().clipboard().write_text(text);
}

pub fn element_by_id<T: JsCast>(id: &str) -> Option<T> {
    window().document()?.get_element_by_id(id)?.dyn_into().ok()
}

pub fn focus(id: &str) {
    if let Some(el) = element_by_id::<web_sys::HtmlElement>(id) {
        let _ = el.focus();
    }
}

/// Is this text nothing but a few emoji? (Shown jumbo, like Discord.)
pub fn only_emoji(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 30 {
        return false;
    }
    t.chars().all(|c| {
        c.is_whitespace()
            || matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0x2190..=0x21FF | 0x2300..=0x23FF | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x00A9 | 0x00AE | 0x2122)
    })
}

/// Replace `:shortcode:` with the emoji, leaving code spans alone.
pub fn expand_shortcodes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_code = false;
    let mut rest = text;
    while let Some(i) = rest.find([':', '`']) {
        out.push_str(&rest[..i]);
        let c = rest.as_bytes()[i];
        rest = &rest[i..];
        if c == b'`' {
            in_code = !in_code;
            out.push('`');
            rest = &rest[1..];
            continue;
        }
        if !in_code {
            if let Some(end) = rest[1..].find(':') {
                let code = &rest[1..1 + end];
                if !code.is_empty() && !code.contains(char::is_whitespace) {
                    if let Some(e) = emojis::get_by_shortcode(code) {
                        out.push_str(e.as_str());
                        rest = &rest[end + 2..];
                        continue;
                    }
                }
            }
        }
        out.push(':');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Discord's emoticons. Only a whole word converts, so links (`https://`) and `a:b` stay as they are.
const EMOTICONS: &[(&str, &str)] = &[
    (":)", "🙂"), (":-)", "🙂"), ("=)", "🙂"),
    (":(", "🙁"), (":-(", "🙁"), ("=(", "🙁"),
    (":D", "😃"), (":-D", "😃"), ("=D", "😃"),
    (";)", "😉"), (";-)", "😉"),
    (":P", "😛"), (":-P", "😛"), (":p", "😛"), (":-p", "😛"),
    (":O", "😮"), (":-O", "😮"), (":o", "😮"),
    (":|", "😐"), (":-|", "😐"),
    (":/", "😕"), (":-/", "😕"), (":\\", "😕"),
    (":'(", "😢"), (":')", "🥲"), (">:(", "😠"), (":*", "😘"),
    ("<3", "❤️"), ("</3", "💔"),
];

/// `:)` → 🙂 and the rest of [`EMOTICONS`], outside code.
pub fn emoticons(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (n, part) in text.split('`').enumerate() {
        if n > 0 {
            out.push('`');
        }
        if n % 2 == 1 {
            out.push_str(part);
            continue;
        }
        for word in part.split_inclusive(char::is_whitespace) {
            let tok = word.trim_end_matches(char::is_whitespace);
            match EMOTICONS.iter().find(|(e, _)| *e == tok) {
                Some((_, emoji)) => {
                    out.push_str(emoji);
                    out.push_str(&word[tok.len()..]);
                }
                None => out.push_str(word),
            }
        }
    }
    out
}

/// Where this server's links start (invites, channel links).
pub fn link_base() -> String {
    let b = crate::api::server();
    if b.is_empty() { window().location().origin().unwrap_or_default() } else { b }
}

/// `<base>/channels/<space or @me>/<channel>[/<message>]` → (base, channel, message).
fn split_channel_link(url: &str) -> Option<(&str, Id, Option<Id>)> {
    let (base, ids) = url.split_once("/channels/")?;
    let mut it = ids.trim_end_matches('/').split('/');
    let space = it.next()?;
    if space != "@me" {
        space.parse::<Id>().ok()?;
    }
    let channel = it.next()?.parse().ok()?;
    let message = match it.next() { Some(m) => Some(m.parse().ok()?), None => None };
    it.next().is_none().then_some((base, channel, message))
}

fn ours(base: &str, ch: Id) -> bool {
    base == link_base() || crate::store::store().channel(ch).is_some()
}

/// The channel a "Copy Channel Link" link points to, if it's on this server (links to a message: no).
pub fn channel_link(url: &str) -> Option<Id> {
    let (base, ch, None) = split_channel_link(url)? else { return None };
    ours(base, ch).then_some(ch)
}

/// The (channel, message) a "Copy Message Link" link points to, if it's on this server.
pub fn message_link(url: &str) -> Option<(Id, Id)> {
    let (base, ch, Some(m)) = split_channel_link(url)? else { return None };
    ours(base, ch).then_some((ch, m))
}

/// The channels a message links to, once each.
pub fn channel_links(text: &str) -> Vec<Id> {
    let mut v: Vec<Id> = Vec::new();
    for ch in text.split(|c: char| c.is_whitespace() || "<>()".contains(c)).filter_map(channel_link) {
        if !v.contains(&ch) {
            v.push(ch);
        }
    }
    v
}

/// The channel an Invite to voice link opens: "…/invite/AbC123?channel=22" (or just "?channel=22") → 22.
pub fn invite_channel(link: &str) -> Option<Id> {
    link.split_once("channel=")?.1.split(['&', '#']).next()?.parse().ok()
}

/// Opened from a channel or message link (web: `/channels/<space>/<channel>[/<message>]`): that channel (and
/// message), and the address bar goes back to the app's own address.
pub fn take_channel_path() -> Option<(Id, Option<Id>)> {
    let path = window().location().pathname().ok()?;
    let (_, ch, m) = split_channel_link(&path)?;
    let base = format!("{}/", crate::api::default_server());
    let _ = window().history().map(|h| h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&base)));
    Some((ch, m))
}

/// Style for a popover `width` wide anchored to the element `el`: opens below it unless there's more room
/// above (the voice card's buttons sit at the top, the call view's at the bottom), kept inside the window.
pub fn pop_at(el: &web_sys::Element, width: f64) -> String {
    let r = el.get_bounding_client_rect();
    let w = window();
    let size = |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
    pop_style(r.left(), r.top(), r.bottom(), width, size(w.inner_width()), size(w.inner_height()))
}

fn pop_style(left: f64, top: f64, bottom: f64, width: f64, vw: f64, vh: f64) -> String {
    let left = left.min(vw - width - 8.0).max(8.0);
    if vh - bottom >= top {
        format!("left:{left}px;top:{}px;width:{width}px;max-height:{}px", bottom + 6.0, vh - bottom - 18.0)
    } else {
        format!("left:{left}px;bottom:{}px;width:{width}px;max-height:{}px", vh - top + 6.0, top - 18.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipes() {
        assert!(is_swipe(-80, 10, 300));
        assert!(!is_swipe(40, 0, 100), "too short");
        assert!(!is_swipe(80, 50, 300), "too steep");
        assert!(!is_swipe(80, 0, 900), "too slow");
    }

    #[test]
    fn dates_sizes_plurals_per_language() {
        assert_eq!(fmt_day("tr", 20, 10, 2026), "20 Kasım 2026");
        assert_eq!(fmt_day("de", 20, 10, 2026), "20. November 2026");
        assert_eq!(fmt_day("en", 20, 10, 2026), "20 November 2026");
        assert_eq!(fmt_size("tr", 1536), "1,5 KB");
        assert_eq!(fmt_size("en", 1536), "1.5 KB");
        assert_eq!(fmt_size("de", 500), "500 B");
        assert_eq!(fmt_long("en", 5, 20, 10, 2026, "14:03"), "Friday, 20 November 2026 at 14:03");
        assert_eq!(fmt_long("tr", 5, 20, 10, 2026, "14:03"), "20 Kasım 2026 Cuma, 14:03");
        assert_eq!(fmt_short("en", 3, 11, 2026, "17:40"), "03/11/2026 17:40");
        assert_eq!(fmt_short("de", 3, 11, 2026, "17:40"), "03.11.2026 17:40");
        assert_eq!(plural("en", "plural.minutes", 1, &[]), "1 minute");
        assert_eq!(plural("en", "plural.minutes", 5, &[]), "5 minutes");
        assert_eq!(plural("de", "plural.results", 2, &[("query", "x")]), "2 Ergebnisse für „x“");
        assert_eq!(plural("tr", "plural.new_messages", 3, &[]), "3 yeni mesaj");
    }

    #[test]
    fn emoticons_and_links() {
        assert_eq!(emoticons(":) hi :D\n<3"), "🙂 hi 😃\n❤️");
        assert_eq!(emoticons("https://x.org a:b (:) :)."), "https://x.org a:b (:) :).");
        assert_eq!(emoticons("`:)` ```\n:(\n``` ;)"), "`:)` ```\n:(\n``` 😉");
        assert_eq!(split_channel_link("https://a.b/laklak/channels/1/22"), Some(("https://a.b/laklak", 22, None)));
        assert_eq!(split_channel_link("/channels/1/22/"), Some(("", 22, None)));
        assert_eq!(split_channel_link("https://a.b/channels/1/22/333"), Some(("https://a.b", 22, Some(333))));
        assert_eq!(split_channel_link("https://a.b/channels/@me/22/333"), Some(("https://a.b", 22, Some(333))));
        assert_eq!(split_channel_link("https://a.b/channels/x/22"), None);
        assert_eq!(split_channel_link("https://a.b/channels/1/22/x"), None);
    }

    #[test]
    fn invite_channels() {
        assert_eq!(invite_channel("https://a.b/invite/AbC?channel=22"), Some(22));
        assert_eq!(invite_channel("?channel=22&x=1"), Some(22));
        assert_eq!(invite_channel("https://a.b/invite/AbC"), None);
    }

    #[test]
    fn popovers_open_toward_the_room() {
        // Voice card button near the top: opens below.
        assert_eq!(pop_style(20.0, 100.0, 130.0, 272.0, 1200.0, 800.0), "left:20px;top:136px;width:272px;max-height:652px");
        // Call view button near the bottom: opens above.
        assert_eq!(pop_style(600.0, 700.0, 740.0, 300.0, 1200.0, 800.0), "left:600px;bottom:106px;width:300px;max-height:682px");
        // Near the right edge: pulled back inside the window.
        assert_eq!(pop_style(1100.0, 100.0, 130.0, 272.0, 1200.0, 800.0), "left:920px;top:136px;width:272px;max-height:652px");
    }

    #[test]
    fn names_sort_a_to_z_turkish_aware() {
        let mut v = ["Zed", "Ömer", "alan", "ışık", "Mira", "Çağrı", "İsmail", "Işıl", "Ozan", "Cem", "Irmak", "Kâmil", "Deniz"];
        v.sort_by_cached_key(|n| name_key(n));
        assert_eq!(v, ["alan", "Cem", "Çağrı", "Deniz", "Irmak", "ışık", "Işıl", "İsmail", "Kâmil", "Mira", "Ozan", "Ömer", "Zed"]);
    }
}
