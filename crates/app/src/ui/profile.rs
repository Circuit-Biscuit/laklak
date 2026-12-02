//! Profiles (design B): the profile page in the main area, Edit profile with a live preview, the badge overview,
//! the game picker, the admin "Give a badge" sheet, and "Who plays…?" on the member list.

use laklak_proto::profile::*;
use laklak_proto::{Id, MAX_ABOUT_LEN, MAX_PHOTO_BYTES, UpdateMe, UpdateMember, perm};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::Avatar;
use super::icons::Icon;
use crate::i18n::{self, text};
use crate::store::{MenuItem, Modal, Pane, WhoPlays, store};
use crate::{api, util};

fn tx(key: &str) -> String {
    text(key, &[])
}

// ---------------------------------------------------------------- opening and loading

/// Show `user`'s profile in the main area (the member list stays).
pub fn open(user: Id) {
    let s = store();
    s.popout.set(None);
    s.menu.set(None);
    if s.mobile.get_untracked() && s.profile.get_untracked().is_none() {
        crate::store::push_layer();
        s.pane.set(Pane::Chat);
    }
    // Setting it again would rebuild an open page (and an open Edit profile with what you typed).
    if s.profile.get_untracked() != Some(user) {
        s.profile.set(Some(user));
    }
}

/// Open your own profile in Edit profile, on `tab` ("look", "about", "games", or "space" for `space`).
pub fn edit(tab: &'static str, space: Option<Id>) {
    let s = store();
    s.modal.set(None);
    // The page first, then the request: a page built by `open` must still find it.
    open(s.me_id());
    s.profile_edit.set(Some((tab, space)));
}

fn close() {
    let s = store();
    if s.mobile.get_untracked() { crate::store::go_back() } else { s.profile.set(None) }
}

async fn load(user: Id) -> Result<Profile, api::Error> {
    api::get(&format!("/api/users/{user}/profile")).await
}

/// `user`'s profile into `data`, for a card; left empty on an error (an older server has none).
pub fn fetch(user: Id, data: RwSignal<Option<Profile>>) {
    spawn_local(async move {
        if let Ok(p) = load(user).await {
            data.try_set(Some(p));
        }
    });
}

/// The CSS class and inline style that draw a profile's background.
fn look_bg(p: &Profile) -> (String, String) {
    match &p.look.background {
        Background::Gradient(id) => (format!("pf-bg-{id}"), String::new()),
        Background::Image(id) => (format!("pf-img-{id}"), String::new()),
        Background::Upload(_) => (
            "pf-upload".to_string(),
            p.background_url.as_ref().map(|u| format!("background-image:url(\"{}\")", api::url(u))).unwrap_or_default(),
        ),
    }
}

fn accent_style(p: &Profile) -> String {
    if p.look.accent.is_empty() { String::new() } else { format!("--pf-accent:{}", p.look.accent) }
}

/// The top of a profile card: their background as the banner and their picture in their frame.
#[component]
pub fn CardHead(user: Id, space: Option<Id>, data: RwSignal<Option<Profile>>) -> impl IntoView {
    let look = move || data.with(|d| d.as_ref().map(|p| (look_bg(p), accent_style(p), p.look.frame.clone())));
    view! {
        <div class="profile-head" style=move || look().map(|l| l.1).unwrap_or_default()>
            <div class=move || format!("profile-banner {}", look().map(|l| l.0.0).unwrap_or_default())
                style=move || look().map(|l| l.0.1).unwrap_or_default()></div>
            <div class="profile-avatar">
                <span class=move || format!("pf-frame frame-{}", look().map_or("none".into(), |l| l.2))>
                    <span class="pf-frame-in"><Avatar user=user size=80 status=true space=space/></span>
                </span>
            </div>
        </div>
    }
}

/// What Save sends for `p`.
fn edit_of(p: &Profile) -> ProfileEdit {
    ProfileEdit {
        look: p.look.clone(),
        facts: p.facts.clone(),
        interests: p.interests.clone(),
        text_title: p.text_title.clone(),
        text: p.text.clone(),
        games: p.games.clone(),
        hidden_badges: p.badges.iter().filter(|b| b.hidden).map(|b| b.key.clone()).collect(),
    }
}

async fn save(p: &Profile) -> Result<Profile, api::Error> {
    api::call("PUT", "/api/me/profile", &edit_of(p)).await
}

/// Games and who's looking for a group in `space`, for the member list.
pub fn refresh_space_games(space: Id) {
    spawn_local(async move {
        if let Ok(g) = api::get::<SpaceGames>(&format!("/api/spaces/{space}/games")).await {
            store().space_games.update(|m| {
                m.insert(space, g);
            });
        }
    });
}

// ---------------------------------------------------------------- small pieces

/// 1240 → "1,240" (the language's grouping).
fn num(n: u64) -> String {
    let digits = n.to_string();
    let sep = tx("num.group");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out += &sep;
        }
        out.push(c);
    }
    out
}

fn month_year(ms: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    let month = tx(&format!("date.month.m{}", d.get_month()));
    text("profile.month_year", &[("month", &month), ("year", &d.get_full_year().to_string())])
}

/// Minutes this device is ahead of UTC.
fn local_offset() -> i32 {
    -(js_sys::Date::new_0().get_timezone_offset() as i32)
}

fn hh(h: u8) -> String {
    format!("{h:02}:00")
}

/// "Europe/Istanbul" → "Istanbul".
fn tz_city(tz: &str) -> Option<String> {
    tz.rsplit('/').next().filter(|c| !c.is_empty()).map(|c| c.replace('_', " "))
}

/// This device's time zone.
fn device_tz() -> String {
    let f = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
    js_sys::Reflect::get(&f.resolved_options(), &"timeZone".into()).ok().and_then(|v| v.as_string()).unwrap_or_default()
}

/// Every time zone the browser knows (for the picker's suggestions).
fn time_zones() -> Vec<String> {
    let list = || -> Option<Vec<String>> {
        let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
        let f: js_sys::Function = js_sys::Reflect::get(&intl, &"supportedValuesOf".into()).ok()?.dyn_into().ok()?;
        let arr = f.call1(&intl, &"timeZone".into()).ok()?;
        Some(js_sys::Array::from(&arr).iter().filter_map(|v| v.as_string()).collect())
    };
    list().unwrap_or_default()
}

fn usual(p: &Profile) -> Option<String> {
    usual_hours(&p.online_hours, local_offset())
        .map(|(a, b)| text("profile.usually", &[("from", &hh(a)), ("to", &hh(b))]))
}

/// A game's cover: Steam's library art (then its header), an uploaded picture, or the colour with the name.
#[component]
fn Cover(game: Game, w: u32, h: u32) -> impl IntoView {
    let size = format!("width:{w}px;height:{h}px;font-size:{}px", (w / 6).clamp(8, 14));
    let fallback = if game.color.is_empty() { "#5b2a86".to_string() } else { game.color.clone() };
    let name = game.name.clone();
    let title = name.clone();
    let failed = RwSignal::new(0u8);
    let src = move || match (game.appid, &game.cover_url) {
        (Some(a), _) => {
            let (tall, wide) = steam_cover(a);
            match failed.get() {
                0 => Some(tall),
                1 => Some(wide),
                _ => None,
            }
        }
        (None, Some(u)) if failed.get() == 0 => Some(api::url(u)),
        _ => None,
    };
    view! {
        <span class="pf-cov" style=format!("{size};--cov:{fallback}") title=title>
            {move || match src() {
                Some(src) => view! { <img src=src alt="" loading="lazy" draggable="false" on:error=move |_| failed.update(|n| *n += 1)/> }.into_any(),
                None => view! { <span class="pf-cov-name">{name.clone()}</span> }.into_any(),
            }}
        </span>
    }
}

fn badge_text_key(b: &Badge) -> String {
    if b.kind == "since" { "since".into() } else { b.key.clone() }
}

pub fn badge_name(b: &Badge) -> String {
    match &b.space {
        Some(sb) => sb.name.clone(),
        None => text(&format!("badges.{}.name", badge_text_key(b)), &[("n", &b.goal.to_string())]),
    }
}

fn badge_what(b: &Badge) -> String {
    match &b.space {
        Some(sb) => sb.description.clone(),
        None => text(&format!("badges.{}.what", badge_text_key(b)), &[("n", &b.goal.to_string())]),
    }
}

fn share_text(p: f32) -> String {
    if p < 1.0 { format!("{p:.1}%").replace('.', &tx("num.decimal")) } else { format!("{}%", p.round()) }
}

/// "Rare · 6%" (rarity in words, never colour alone), or "Circuit Biscuit badge".
fn rarity_line(b: &Badge) -> String {
    match (&b.space, b.share) {
        (Some(sb), _) => text("badges.space_badge", &[("space", &sb.space_name)]),
        (None, Some(p)) if p <= 0.0 => tx("badges.nobody"),
        (None, Some(p)) => format!("{} · {}", tx(&format!("badges.rarity.{}", Rarity::of(p).key())), share_text(p)),
        _ => String::new(),
    }
}

fn ring(b: &Badge) -> String {
    match (&b.space, b.share) {
        (Some(sb), _) => sb.color.clone(),
        (None, Some(p)) if p > 0.0 => format!("var(--r-{})", Rarity::of(p).key()),
        _ => "var(--muted)".into(),
    }
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "word_wins" => "trophy",
        "voice" => "headphones",
        "stream" => "screen",
        "stream_audience" => "eye",
        _ => "award",
    }
}

fn badge_icon(name: &str) -> &'static str {
    BADGE_ICONS.iter().find(|i| **i == name).copied().unwrap_or("star")
}

/// A badge's round medal: the rarity's (or space badge's) colour as the ring.
fn medal(b: &Badge, size: u32) -> AnyView {
    let inner = match (&b.space, b.kind.as_str()) {
        (Some(sb), _) => match &sb.image {
            Some(u) => view! { <img src=api::url(u) alt="" draggable="false"/> }.into_any(),
            None => view! { <Icon name=badge_icon(&sb.icon) size=size * 9 / 20/> }.into_any(),
        },
        (None, "word_streak") => view! { <span>{b.goal}</span> }.into_any(),
        (None, "since") => view! { <span>{format!("’{:02}", b.goal % 100)}</span> }.into_any(),
        (None, k) => view! { <Icon name=kind_icon(k) size=size * 9 / 20/> }.into_any(),
    };
    let locked = b.earned_at.is_none();
    view! {
        <span class="medal" class:locked=locked title=badge_name(b)
            style=format!("--md:{};width:{size}px;height:{size}px;font-size:{}px", ring(b), size * 2 / 5)>
            {inner}
            {locked.then(|| view! { <span class="medal-lock"><Icon name="lock" size=10/></span> })}
        </span>
    }
    .into_any()
}

pub fn lfg_chip() -> impl IntoView {
    view! { <span class="lfg"><Icon name="members" size=11/>{tx("profile.lfg")}</span> }
}

/// Is `user` looking for a group in any game (as the member list knows it)?
pub fn is_lfg(space: Option<Id>, user: Id) -> bool {
    let s = store();
    space.is_some_and(|sp| s.space_games.with(|m| m.get(&sp).is_some_and(|g| g.lfg.contains(&user))))
}

/// "Premier 18,450 · Entry", "No rank · Casual".
fn rank_role(g: &Game) -> String {
    let rank = if g.rank.is_empty() { tx("profile.no_rank") } else { g.rank.clone() };
    if g.role.is_empty() { rank } else { format!("{rank} · {}", g.role) }
}

/// "Entry · 1,240 h".
fn role_hours(g: &Game) -> String {
    let hours = (g.hours > 0).then(|| text("profile.hours", &[("n", &num(g.hours.into()))]));
    [Some(g.role.clone()).filter(|r| !r.is_empty()), hours].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn game_card(g: &Game, w: u32) -> impl IntoView + use<> {
    let ranked = !g.rank.is_empty();
    view! {
        <div class="pf-gc">
            <Cover game=g.clone() w=w h=w * 3 / 2/>
            <div class="pf-gc-text">
                <div class="t">{g.name.clone()}</div>
                <div class="rk" class:muted=!ranked>
                    {ranked.then(|| view! { <Icon name="star" size=14/> })}
                    {if ranked { g.rank.clone() } else { tx("profile.no_rank") }}
                </div>
                <div class="ro">{role_hours(g)}</div>
            </div>
            {g.lfg.then(lfg_chip)}
        </div>
    }
}

// ---------------------------------------------------------------- the page

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    View,
    Badges,
    Edit,
}

/// The profile in the main area.
#[component]
pub fn ProfilePage(user: Id) -> impl IntoView {
    let s = store();
    let data = RwSignal::new(None::<Profile>);
    let mode = RwSignal::new(Mode::View);
    let reload = move || {
        spawn_local(async move {
            // The page may be gone by the time the reply comes.
            match load(user).await {
                Ok(p) => {
                    data.try_set(Some(p));
                }
                Err(e) if data.try_get_untracked().is_some() => {
                    store().error(e);
                    store().profile.set(None);
                }
                Err(_) => {}
            }
        })
    };
    // Reload when something changed it here (a badge given); the first run is the first load.
    Effect::new(move |_| {
        s.profile_rev.track();
        reload();
    });
    // Leave when another channel opens.
    Effect::new(move |prev: Option<crate::store::Nav>| {
        let n = s.nav.get();
        if prev.is_some_and(|p| p != n) {
            s.profile.set(None);
        }
        n
    });
    // Only whether it's there: a save mustn't rebuild the editor (and lose its tab).
    let loaded = Memo::new(move |_| data.with(Option::is_some));
    // Which tab (and space) Edit profile opens on; "Edit profile" elsewhere in the app asks through the store.
    let start = RwSignal::new(("look", None::<Id>));
    if user == s.me_id() {
        Effect::new(move |_| {
            if let Some(req) = s.profile_edit.get() {
                s.profile_edit.set(None);
                start.set(req);
                // Already editing: only the tab changes (a rebuild would drop what you typed).
                if mode.get_untracked() != Mode::Edit {
                    mode.set(Mode::Edit);
                }
            }
        });
    }
    let on_badges = Callback::new(move |_| mode.set(Mode::Badges));
    let on_edit = Callback::new(move |_| {
        start.set(("look", None));
        mode.set(Mode::Edit);
    });
    view! {
        <div class="pf-host scroll" class:editing=move || mode.get() == Mode::Edit>
            {move || match (loaded.get(), mode.get()) {
                (false, _) => view! { <div class="pf-loading muted">{tx("profile.loading")}</div> }.into_any(),
                (true, Mode::View) => (move || {
                    let space = s.nav.get_untracked().space;
                    let ctx = Ctx { preview: false, narrow: s.mobile.get(), space, on_badges, on_edit };
                    data.get().map(|p| profile_view(p, user, ctx))
                }).into_any(),
                (true, Mode::Badges) => (move || data.get().map(|p| view! {
                    <BadgeOverview user profile=p on_back=Callback::new(move |_| mode.set(Mode::View))
                        on_saved=Callback::new(move |p: Profile| data.set(Some(p)))/>
                })).into_any(),
                (true, Mode::Edit) => view! {
                    <ProfileEditor user start saved=data.get_untracked().unwrap_or_default() on_close=Callback::new(move |_| mode.set(Mode::View))
                        on_saved=Callback::new(move |p: Profile| data.set(Some(p)))/>
                }.into_any(),
            }}
        </div>
    }
}

#[derive(Clone, Copy)]
struct Ctx {
    /// Inside Edit profile: buttons do nothing.
    preview: bool,
    /// One column (phones, and the phone preview).
    narrow: bool,
    /// The space it's seen in: nickname, picture, status and About from there.
    space: Option<Id>,
    on_badges: Callback<()>,
    on_edit: Callback<()>,
}

/// Start a call with someone: open the DM, then join its call.
fn call(user: Id) {
    crate::store::open_dm(user);
    set_timeout(
        move || {
            let s = store();
            if let Some(c) = s
                .nav
                .get_untracked()
                .channel
                .and_then(|c| s.channel(c))
                .filter(|c| c.kind.is_dm() && c.recipients.contains(&user))
            {
                crate::voice::join(c.id);
            }
        },
        std::time::Duration::from_millis(600),
    );
}

fn profile_view(p: Profile, user: Id, ctx: Ctx) -> AnyView {
    profile_view_with(p, user, ctx, None)
}

/// What Edit profile's preview shows in place of what's saved: the name shown (a nickname or your name), your
/// name, status and About.
#[derive(Clone)]
struct Draft {
    name: String,
    main: String,
    status: Option<String>,
    about: String,
}

/// The whole page for `p`: header, then the blocks in the owner's order.
fn profile_view_with(p: Profile, user: Id, ctx: Ctx, draft: Option<Draft>) -> AnyView {
    let s = store();
    let own = user == s.me_id();
    let space = ctx.space;
    let u = s.user(user);
    let username = u.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let draft = draft.unwrap_or_else(|| Draft {
        name: s.name(user, space),
        main: u.as_ref().map(|u| u.display_name.clone()).unwrap_or_default(),
        status: s.status_text(user, space),
        about: space
            .and_then(|sp| s.member(sp, user))
            .and_then(|m| m.about)
            .filter(|a| !a.is_empty())
            .or_else(|| u.as_ref().map(|u| u.about.clone()))
            .unwrap_or_default(),
    });
    let Draft { name, main, status, about } = draft;
    // With a nickname here, your own name goes next to the username.
    let handle = if main == name { format!("@{username}") } else { format!("{main} · @{username}") };
    let (bg_class, bg_style) = look_bg(&p);
    let bg_class = format!("pf-hero {bg_class}");
    let accent = accent_style(&p);
    let f = &p.facts;
    let mut facts: Vec<(&'static str, String)> = vec![];
    if !f.languages.is_empty() {
        facts.push(("globe", f.languages.join(", ")));
    }
    match (tz_city(&f.time_zone), usual(&p)) {
        (Some(c), Some(h)) => facts.push(("clock", format!("{c} · {h}"))),
        (Some(c), None) => facts.push(("clock", c)),
        (None, Some(h)) => facts.push(("clock", h)),
        _ => {}
    }
    if !f.country.is_empty() {
        facts.push(("map-pin", f.country.clone()));
    }
    if !f.pronouns.is_empty() {
        facts.push(("user", f.pronouns.clone()));
    }
    let featured =
        p.look.featured.as_ref().and_then(|k| p.badges.iter().find(|b| &b.key == k && b.earned_at.is_some())).cloned();
    let can_give = !own && space.is_some_and(|sp| s.can(Some(sp), perm::MANAGE_SPACE) && s.member(sp, user).is_some());
    let more = move |e: leptos::ev::MouseEvent| {
        let Some(sp) = space else { return };
        s.open_menu(
            &e,
            vec![Some(MenuItem::new(tx("profile.give_badge"), move || {
                store().modal.set(Some(Modal::GiveBadge { space: sp, badge: None, to: Some(user) }))
            }))],
        );
    };
    let frame = p.look.frame.clone();

    let hero = view! {
        <div class=bg_class style=bg_style>
            <div class="pf-hero-fade"></div>
            <div class="pf-top">
                <button class="gb" on:click=move |_| if !ctx.preview { close() }>
                    <Icon name="arrow-left" size=18/><span class="pf-wide-only">{tx("profile.back")}</span>
                </button>
                <span class="spacer"></span>
                {if own {
                    view! { <button class="gb pri" on:click=move |_| ctx.on_edit.run(())><Icon name="edit" size=16/>{tx("profile.edit")}</button> }.into_any()
                } else {
                    view! {
                        <button class="gb pri pf-wide-only" on:click=move |_| if !ctx.preview { crate::store::open_dm(user) }>
                            <Icon name="message" size=16/>{tx("profile.message")}
                        </button>
                        <button class="gb sq pf-wide-only" title=tx("profile.call") aria-label=tx("profile.call") on:click=move |_| if !ctx.preview { call(user) }>
                            <Icon name="phone" size=16/>
                        </button>
                    }.into_any()
                }}
                {can_give.then(|| view! {
                    <button class="gb sq" title=tx("profile.more") aria-label=tx("profile.more") on:click=more><Icon name="more" size=18/></button>
                })}
            </div>
            <div class="pf-who">
                <span class=format!("pf-frame frame-{frame}")><span class="pf-frame-in"><Avatar user=user size=if ctx.narrow { 84 } else { 112 } space=space/></span></span>
                <div class="pf-id">
                    <div class="pf-name-row"><span class="pf-name">{name.clone()}</span><span class="muted">{handle}</span></div>
                    {status.map(|st| view! { <div class="pf-status">{st}</div> })}
                    <div class="pf-facts">
                        {facts.into_iter().map(|(icon, t)| view! { <span class="chipf"><Icon name=icon size=14/>{t}</span> }).collect_view()}
                    </div>
                </div>
                {featured.map(|b| view! {
                    <div class="pf-featured">
                        {medal(&b, 60)}
                        <span class="tiny strong">{badge_name(&b)}</span>
                        <span class="tiny" style=format!("color:{}", ring(&b))>{rarity_line(&b)}</span>
                    </div>
                })}
            </div>
        </div>
        {(!own).then(|| view! {
            <div class="pf-narrow-actions">
                <button class="gb pri grow" on:click=move |_| if !ctx.preview { crate::store::open_dm(user) }><Icon name="message" size=16/>{tx("profile.message")}</button>
                <button class="gb sq" title=tx("profile.call") aria-label=tx("profile.call") on:click=move |_| if !ctx.preview { call(user) }><Icon name="phone" size=16/></button>
            </div>
        })}
    };

    let blocks: Vec<AnyView> =
        p.look.blocks.iter().filter(|b| b.on).filter_map(|b| block(&b.id, &p, user, own, &about, &name, ctx)).collect();
    view! {
        <div class="pf" class:narrow=ctx.narrow class:preview=ctx.preview style=accent>
            {hero}
            <div class="pf-blocks">{blocks}</div>
        </div>
    }
    .into_any()
}

fn block_head(icon: &'static str, title: String) -> impl IntoView {
    view! { <Icon name=icon size=16/><span>{title}</span> }
}

/// One showcase block, or nothing when there's nothing to show.
fn block(id: &str, p: &Profile, user: Id, own: bool, about: &str, name: &str, ctx: Ctx) -> Option<AnyView> {
    let s = store();
    let space = ctx.space;
    Some(match id {
        "about" => {
            let since = s
                .user(user)
                .map(|u| text("profile.since", &[("place", "Laklak"), ("when", &month_year(u.created_at))]));
            let here = space.and_then(|sp| Some((s.space(sp)?.name, s.member(sp, user)?.joined_at)));
            let here = here.map(|(n, at)| text("profile.since", &[("place", &n), ("when", &month_year(at))]));
            let line = [since, here].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let tags = p.interests.clone();
            view! {
                <section class="pf-blk pf-about">
                    <div class="pf-bh">{block_head("user", tx("profile.block.about"))}<span class="r">{line}</span></div>
                    {(!about.is_empty()).then(|| view! { <div class="pf-about-text">{crate::markdown::render(about, None)}</div> })}
                    {(about.is_empty() && own).then(|| view! { <div class="muted small">{tx("profile.about_empty")}</div> })}
                    <div class="pf-tags">
                        {tags.into_iter().enumerate().map(|(i, t)| view! { <span class="tag-pill" class:acc=i < 2>{t}</span> }).collect_view()}
                    </div>
                </section>
            }
            .into_any()
        }
        "common" => {
            let c = p.in_common.clone()?;
            let names: Vec<String> = c.spaces.iter().filter_map(|&sp| s.space(sp).map(|x| x.name)).collect();
            let mine: Vec<Game> = p.games.iter().filter(|g| c.games.contains(&g.name)).cloned().collect();
            view! {
                <section class="pf-blk pf-common">
                    <div class="pf-bh">{block_head("members", tx("profile.block.common"))}</div>
                    <div class="pf-common-rows">
                        {(!mine.is_empty()).then(|| view! {
                            <div class="row gap8">
                                {mine.iter().take(3).map(|g| view! { <Cover game=g.clone() w=22 h=32/> }).collect_view()}
                                <span><b>{util::plural(i18n::current(), "plural.games", c.games.len(), &[])}</b>" "<span class="muted">{c.games.join(", ")}</span></span>
                            </div>
                        })}
                        {(!names.is_empty()).then(|| view! {
                            <div class="row gap8">
                                <span class="pf-space-dot">{util::initials(&names[0])}</span>
                                <span><b>{util::plural(i18n::current(), "plural.spaces", names.len(), &[])}</b>" "<span class="muted">{names.join(", ")}</span></span>
                            </div>
                        })}
                        {(c.games.is_empty() && names.is_empty()).then(|| view! { <span class="muted small">{tx("profile.common_none")}</span> })}
                    </div>
                </section>
            }
            .into_any()
        }
        "games" => {
            if p.games.is_empty() && !own {
                return None;
            }
            let lfg = p.games.iter().filter(|g| g.lfg).count();
            view! {
                <section class="pf-blk pf-games">
                    <div class="pf-bh">
                        {block_head("gamepad", tx("profile.block.games"))}
                        {(lfg > 0).then(|| view! { <span class="lfg">{text("profile.lfg_in", &[("n", &lfg.to_string())])}</span> })}
                        <span class="r">{text("profile.self_reported", &[("name", name)])}</span>
                    </div>
                    {p.games.is_empty().then(|| view! { <div class="muted small">{tx("profile.games_empty")}</div> })}
                    <div class="pf-games-grid">{p.games.iter().map(|g| game_card(g, if ctx.narrow { 44 } else { 60 })).collect_view()}</div>
                </section>
            }
            .into_any()
        }
        "badges" => {
            let shown: Vec<Badge> = p.badges.iter().filter(|b| b.earned_at.is_some() && !b.hidden).cloned().collect();
            let n = shown.len();
            view! {
                <section class="pf-blk pf-small pf-badges">
                    <div class="pf-bh">
                        {block_head("award", tx("profile.block.badges"))}
                        <button class="r link" on:click=move |_| ctx.on_badges.run(())>{text("profile.see_all", &[("n", &n.to_string())])}</button>
                    </div>
                    <div class="pf-medals">{shown.iter().take(8).map(|b| medal(b, 40)).collect_view()}</div>
                </section>
            }
            .into_any()
        }
        "word" => {
            let w = &p.word;
            if !own && w.wins == 0 && w.points == 0 && !w.week.iter().any(|d| *d) {
                return None;
            }
            let today = js_sys::Date::new_0().get_day();
            let days: Vec<(String, bool)> = w
                .week
                .iter()
                .enumerate()
                .map(|(i, played)| {
                    let wd = (today + 7 - (6 - i as u32)) % 7;
                    (tx(&format!("date.weekday.d{wd}")).chars().next().unwrap_or(' ').to_string(), *played)
                })
                .collect();
            let tile = |label: &str, value: String, hot: bool| {
                view! {
                    <div class="pf-stat"><div class="tiny muted">{tx(label)}</div><b class:hot=hot>{value}</b></div>
                }
            };
            view! {
                <section class="pf-blk pf-small pf-word">
                    <div class="pf-bh">{block_head("grid", tx("profile.block.word"))}</div>
                    <div class="pf-stats">
                        {tile("profile.word.streak", text("profile.days", &[("n", &w.streak.to_string())]), true)}
                        {tile("profile.word.best", text("profile.days", &[("n", &w.best.to_string())]), false)}
                        {tile("profile.word.wins", num(w.wins.into()), false)}
                        {tile("profile.word.points", num(w.points.max(0) as u64), false)}
                    </div>
                    <div class="pf-week">{days.into_iter().map(|(d, on)| view! { <i class:on=on>{d}</i> }).collect_view()}</div>
                </section>
            }
            .into_any()
        }
        "photos" => {
            if p.photos.is_empty() {
                return None;
            }
            let photos = p.photos.clone();
            let n = photos.len();
            view! {
                <section class="pf-blk pf-small pf-photos">
                    <div class="pf-bh">{block_head("image", tx("profile.block.photos"))}<span class="r">{n}</span></div>
                    <div class="pf-photo-grid">
                        {photos.iter().enumerate().map(|(i, ph)| {
                            let all = photos.clone();
                            view! {
                                <button class="pf-photo" on:click=move |_| if !ctx.preview {
                                    store().modal.set(Some(Modal::Photos { user, photos: all.clone(), index: i }))
                                }><img src=api::url(&ph.url) alt="" loading="lazy" draggable="false"/></button>
                            }
                        }).collect_view()}
                    </div>
                </section>
            }
            .into_any()
        }
        "text" => {
            if p.text.is_empty() {
                return None;
            }
            let title = if p.text_title.is_empty() { tx("profile.text_default") } else { p.text_title.clone() };
            view! {
                <section class="pf-blk pf-small pf-text">
                    <div class="pf-bh">{block_head("text", title)}</div>
                    <div class="pf-text-body">{p.text.clone()}</div>
                </section>
            }
            .into_any()
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- badges overview

/// Which section an automatic badge goes in.
fn section_of(kind: &str) -> &'static str {
    match kind {
        "word_streak" | "word_wins" => "word",
        "voice" => "voice",
        _ => "laklak",
    }
}

#[component]
fn BadgeOverview(user: Id, profile: Profile, on_back: Callback<()>, on_saved: Callback<Profile>) -> impl IntoView {
    let s = store();
    let own = user == s.me_id();
    let show = RwSignal::new("all");
    let p = StoredValue::new(profile);
    let name = s.user(user).map(|u| u.display_name).unwrap_or_default();
    let space = s.nav.get_untracked().space;
    let admin_here = space.filter(|&sp| s.can(Some(sp), perm::MANAGE_SPACE) && s.member(sp, user).is_some());
    let earned = p.with_value(|p| p.badges.iter().filter(|b| b.earned_at.is_some()).count());
    let locked = p.with_value(|p| p.badges.len()) - earned;
    let toggle_hidden = move |key: String| {
        let mut next = p.get_value();
        if let Some(b) = next.badges.iter_mut().find(|b| b.key == key) {
            b.hidden = !b.hidden;
        }
        if next.look.featured.as_ref() == Some(&key) {
            next.look.featured = None;
        }
        spawn_local(async move {
            match save(&next).await {
                Ok(saved) => on_saved.run(saved),
                Err(e) => store().error(e),
            }
        });
    };
    let take_back = move |sp: Id, badge: Id| {
        spawn_local(async move {
            let list: Vec<SpaceBadge> = match api::get(&format!("/api/spaces/{sp}/badges")).await {
                Ok(l) => l,
                Err(e) => return store().error(e),
            };
            let Some(b) = list.into_iter().find(|b| b.id == badge) else { return };
            let body = SpaceBadgeEdit {
                name: b.name,
                description: b.description,
                color: b.color,
                icon: b.icon,
                image: b.image_id,
                recipients: b.recipients.iter().map(|r| r.0).filter(|&r| r != user).collect(),
            };
            match api::call::<_, SpaceBadge>("PATCH", &format!("/api/spaces/{sp}/badges/{badge}"), &body).await {
                Ok(_) => {
                    store().toast(tx("badges.taken_back"), false);
                    store().profile_rev.update(|n| *n += 1);
                }
                Err(e) => store().error(e),
            }
        });
    };
    let card = move |b: Badge| {
        let key = b.key.clone();
        let mut foot = rarity_line(&b);
        if let Some(at) = b.earned_at {
            let when = if b.space.is_some() {
                text("badges.given", &[("date", &util::day_label(at))])
            } else {
                util::day_label(at)
            };
            foot = format!("{foot} · {when}");
        }
        let progress = b.progress;
        let sb = b.space.clone();
        let can_take = sb.as_ref().is_some_and(|sb| Some(sb.space_id) == admin_here);
        view! {
            <div class="bdg-card" class:locked=b.earned_at.is_none() class:hidden-badge=b.hidden>
                {medal(&b, 56)}
                <div class="bdg-text">
                    <div class="bdg-name">{badge_name(&b)}</div>
                    <div class="small muted">{badge_what(&b)}</div>
                    <div class="tiny" style=format!("color:{}", ring(&b))>{foot}</div>
                    {progress.map(|(at, goal)| view! {
                        <div class="prog"><i style=format!("width:{}%", at * 100 / goal.max(1))></i></div>
                        <div class="tiny muted">{format!("{} / {}", num(at.into()), num(goal.into()))}</div>
                    })}
                </div>
                <div class="bdg-actions">
                    {(own && b.earned_at.is_some()).then(|| {
                        let k = key.clone();
                        let label = tx(if b.hidden { "badges.show" } else { "badges.hide" });
                        view! { <button class="icon-btn" title=label.clone() aria-label=label on:click=move |_| toggle_hidden(k.clone())>
                            <Icon name=if b.hidden { "eye-off" } else { "eye" } size=16/></button> }
                    })}
                    {can_take.then(|| {
                        let (sid, bid) = sb.as_ref().map(|sb| (sb.space_id, sb.id)).unwrap_or_default();
                        view! {
                            <button class="btn small" on:click=move |_| store().modal.set(Some(Modal::GiveBadge { space: sid, badge: Some(bid), to: None }))>{tx("badges.edit")}</button>
                            <button class="btn small danger-link" on:click=move |_| take_back(sid, bid)>{tx("badges.take_back")}</button>
                        }
                    })}
                </div>
            </div>
        }
    };
    let visible = move |b: &Badge| match show.get() {
        "earned" => b.earned_at.is_some(),
        "way" => b.earned_at.is_none(),
        _ => true,
    };
    let sections = move || {
        let all = p.get_value().badges;
        let mut out: Vec<(String, Vec<Badge>)> = vec![];
        for (sec, label) in
            [("word", "badges.sec.word"), ("voice", "badges.sec.voice"), ("laklak", "badges.sec.laklak")]
        {
            let v: Vec<Badge> =
                all.iter().filter(|b| b.space.is_none() && section_of(&b.kind) == sec && visible(b)).cloned().collect();
            if !v.is_empty() {
                out.push((tx(label), v));
            }
        }
        for b in all.iter().filter(|b| visible(b)) {
            let Some(sb) = &b.space else { continue };
            match out.iter_mut().find(|(l, _)| *l == sb.space_name) {
                Some((_, v)) => v.push(b.clone()),
                None => out.push((sb.space_name.clone(), vec![b.clone()])),
            }
        }
        out
    };
    view! {
        <div class="bdg">
            <div class="bdg-head">
                <button class="gb flat" on:click=move |_| on_back.run(())><Icon name="arrow-left" size=16/>{name.clone()}</button>
                <div class="grow">
                    <div class="bdg-title">{tx("badges.title")}</div>
                    <div class="small muted">{text("badges.counts", &[("earned", &earned.to_string()), ("way", &locked.to_string())])}</div>
                </div>
                {admin_here.map(|sp| view! {
                    <button class="btn primary small" on:click=move |_| store().modal.set(Some(Modal::GiveBadge { space: sp, badge: None, to: Some(user) }))>
                        <Icon name="award" size=16/>{tx("profile.give_badge")}
                    </button>
                })}
            </div>
            <div class="row gap8 wrap">
                <div class="seg">
                    {[("all", "badges.all"), ("earned", "badges.earned"), ("way", "badges.on_the_way")].into_iter().map(|(id, label)| view! {
                        <button class:on=move || show.get() == id on:click=move |_| show.set(id)>{tx(label)}</button>
                    }).collect_view()}
                </div>
                <div class="bdg-legend small muted">
                    {[Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Epic, Rarity::Legendary].into_iter().map(|r| view! {
                        <span class="row gap4"><i class="dot" style=format!("background:var(--r-{})", r.key())></i>{tx(&format!("badges.rarity.{}", r.key()))}</span>
                    }).collect_view()}
                    <span>{tx("badges.rarity_note")}</span>
                </div>
            </div>
            {move || sections().into_iter().map(|(label, v)| view! {
                <div class="bdg-sec">{label}</div>
                <div class="bdg-grid">{v.into_iter().map(card).collect_view()}</div>
            }).collect_view()}
        </div>
    }
}

// ---------------------------------------------------------------- Edit profile

/// Your main name, status and About (`PATCH /api/me`).
#[derive(Clone, Default, PartialEq)]
struct Mine {
    name: String,
    status: String,
    about: String,
}

fn mine() -> Mine {
    store().me.with_untracked(|m| {
        m.as_ref()
            .map(|u| Mine {
                name: u.display_name.clone(),
                status: u.custom_status.clone().unwrap_or_default(),
                about: u.about.clone(),
            })
            .unwrap_or_default()
    })
}

/// Your nickname, status and About in one space; empty uses your main one.
#[derive(Clone, Default, PartialEq)]
struct Here {
    nick: String,
    status: String,
    about: String,
}

fn here(space: Option<Id>) -> Here {
    let s = store();
    space
        .and_then(|sp| s.member(sp, s.me_id()))
        .map(|m| Here {
            nick: m.nickname.unwrap_or_default(),
            status: m.custom_status.unwrap_or_default(),
            about: m.about.unwrap_or_default(),
        })
        .unwrap_or_default()
}

/// `v`, or `main` when `v` is blank.
fn or_main(v: &str, main: &str) -> String {
    if v.trim().is_empty() { main.to_string() } else { v.to_string() }
}

/// Save your main picture now (it isn't part of Save): an upload's id, or 0 to remove it.
fn set_my_picture(id: Id) {
    spawn_local(async move {
        let body = UpdateMe { avatar: Some(id), ..Default::default() };
        match api::call::<_, laklak_proto::User>("PATCH", "/api/me", &body).await {
            Ok(u) => {
                store().me.set(Some(u.clone()));
                store().users.update(|m| {
                    m.insert(u.id, u);
                });
            }
            Err(e) => store().error(e),
        }
    });
}

/// Save your picture in `space` now: an upload's id, or 0 to use your main one.
fn set_space_picture(space: Id, id: Id) {
    let me = store().me_id();
    spawn_local(async move {
        let body = UpdateMember { avatar: Some(id), ..Default::default() };
        if let Err(e) = api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}/members/{me}"), &body).await {
            store().error(e);
        }
    });
}

#[component]
fn ProfileEditor(
    user: Id,
    start: RwSignal<(&'static str, Option<Id>)>,
    saved: Profile,
    on_close: Callback<()>,
    on_saved: Callback<Profile>,
) -> impl IntoView {
    let s = store();
    let base = RwSignal::new(saved.clone());
    let photos = RwSignal::new(saved.photos.clone());
    let draft = RwSignal::new(saved);
    let uploading = RwSignal::new(0u32);
    // The photo slots keep their own list; the preview and Save read it from the draft.
    Effect::new(move |_| {
        let v = photos.get();
        draft.update(|d| d.photos = v);
    });
    let base_mine = RwSignal::new(mine());
    let me_draft = RwSignal::new(base_mine.get_untracked());
    let spaces = s.spaces.with_untracked(|v| v.iter().map(|x| (x.id, x.name.clone())).collect::<Vec<_>>());
    let nav_space = s.nav.get_untracked().space;
    let (tab0, space0) = start.get_untracked();
    let sp = RwSignal::new(space0.or(nav_space).or(spaces.first().map(|x| x.0)));
    let base_here = RwSignal::new(here(sp.get_untracked()));
    let here_draft = RwSignal::new(base_here.get_untracked());
    let here_dirty = Memo::new(move |_| here_draft.with(|h| base_here.with(|b| h != b)));
    // Another space shows its own values; the picker waits while this one has unsaved changes.
    let pick_space = move |id: Option<Id>| {
        sp.set(id);
        base_here.set(here(id));
        here_draft.set(here(id));
    };
    let has_spaces = !spaces.is_empty();
    let tab_for = move |t: &'static str| if t == "space" && !has_spaces { "about" } else { t };
    let tab = RwSignal::new(tab_for(tab0));
    // "Edit profile" elsewhere while this is open: go to the tab it asked for.
    Effect::new(move |prev: Option<()>| {
        let (t, req) = start.get();
        if prev.is_some() {
            tab.set(tab_for(t));
            if let Some(id) = req.filter(|_| !here_dirty.get_untracked()) {
                pick_space(Some(id));
            }
        }
    });
    let phone = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let picking = RwSignal::new(false);
    let dirty = move || {
        draft.with(|d| base.with(|b| d != b)) || me_draft.with(|m| base_mine.with(|b| m != b)) || here_dirty.get()
    };
    let reset = move |_| {
        draft.set(base.get_untracked());
        photos.set(base.with_untracked(|b| b.photos.clone()));
        me_draft.set(base_mine.get_untracked());
        here_draft.set(base_here.get_untracked());
    };
    let save_all = move |_| {
        saving.set(true);
        let p = draft.get_untracked();
        let m = me_draft.get_untracked();
        let mine_changed = m != base_mine.get_untracked();
        let photo_ids =
            base.with_untracked(|b| super::photos::save_ids(super::photos::photos_on(), Some(&p.photos), &b.photos));
        let h = here_draft.get_untracked();
        let space = sp.get_untracked().filter(|_| here_dirty.get_untracked());
        let me = s.me_id();
        spawn_local(async move {
            let res = async {
                if mine_changed || photo_ids.is_some() {
                    let body = UpdateMe {
                        display_name: mine_changed.then(|| m.name.clone()),
                        custom_status: mine_changed.then(|| m.status.clone()),
                        about: mine_changed.then(|| m.about.clone()),
                        photos: photo_ids,
                        ..Default::default()
                    };
                    let u = api::call::<_, laklak_proto::User>("PATCH", "/api/me", &body).await?;
                    store().me.set(Some(u.clone()));
                    store().users.update(|x| {
                        x.insert(u.id, u);
                    });
                }
                if let Some(space) = space {
                    let body = UpdateMember {
                        nickname: Some(h.nick.clone()),
                        custom_status: Some(h.status.clone()),
                        about: Some(h.about.clone()),
                        ..Default::default()
                    };
                    api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}/members/{me}"), &body).await?;
                }
                save(&p).await
            }
            .await;
            // Closed while saving: the save happened, there's just nothing left to update.
            if saving.try_set(false).is_some() {
                return;
            }
            match res {
                Ok(p) => {
                    base.set(p.clone());
                    photos.set(p.photos.clone());
                    draft.set(p.clone());
                    base_mine.set(m);
                    base_here.set(h);
                    on_saved.run(p);
                    refresh_space_games_here();
                    store().toast(tx("settings.common.saved"), false);
                }
                Err(e) => store().error(e),
            }
        });
    };
    let tab_btn = move |id: &'static str, label: &'static str| {
        view! {
            <button class:on=move || tab.get() == id on:click=move |_| tab.set(id)>{tx(label)}</button>
        }
    };
    // The preview is seen from the space being edited, or from where you are.
    let preview_space = move || if tab.get() == "space" { sp.get() } else { nav_space };
    let shown = move || {
        let m = me_draft.get();
        let ps = preview_space();
        let h = if ps == sp.get() { here_draft.get() } else { here(ps) };
        Draft {
            name: or_main(&h.nick, &m.name),
            status: Some(or_main(&h.status, &m.status)).filter(|t| !t.trim().is_empty()),
            about: or_main(&h.about, &m.about),
            main: m.name,
        }
    };
    let noop = Callback::new(|_| ());
    let bad_name = move || me_draft.with(|m| m.name.trim().is_empty());
    let on_pick = Callback::new(move |id: Option<Id>| pick_space(id));
    let spaces = StoredValue::new(spaces);
    view! {
        <div class="pe">
            <div class="pe-panel">
                <div class="pe-head">
                    <div class="row">
                        <span class="pe-title grow">{tx("profile.edit")}</span>
                        <button class="icon-btn" title=tx("settings.close") aria-label=tx("settings.close") on:click=move |_| on_close.run(())><Icon name="x"/></button>
                    </div>
                    <div class="seg">
                        {tab_btn("look", "profile.tab.look")}
                        {tab_btn("about", "profile.tab.about")}
                        {tab_btn("games", "profile.tab.games")}
                        {has_spaces.then(|| tab_btn("space", "profile.tab.space"))}
                    </div>
                </div>
                <div class="pe-body scroll">
                    {move || match tab.get() {
                        "about" => view! { <AboutTab draft me_draft photos uploading user/> }.into_any(),
                        "games" => view! { <GamesTab draft picking/> }.into_any(),
                        "space" => view! {
                            <SpaceTab spaces=spaces.get_value() sp here_draft here_dirty me_draft user on_pick/>
                        }.into_any(),
                        _ => view! { <LookTab draft user/> }.into_any(),
                    }}
                </div>
                <div class="pe-foot">
                    <span class="small muted grow">{move || if dirty() { tx("profile.unsaved") } else { String::new() }}</span>
                    <button class="gb flat" disabled=move || !dirty() on:click=reset>{tx("profile.reset")}</button>
                    <button class="gb pri" disabled=move || !dirty() || saving.get() || uploading.get() != 0 || bad_name()
                        on:click=save_all>{tx("profile.save")}</button>
                </div>
            </div>
            <div class="pe-preview">
                <div class="row">
                    <span class="small muted grow">{tx("profile.preview")}</span>
                    <div class="seg">
                        <button class:on=move || !phone.get() on:click=move |_| phone.set(false)>{tx("profile.desktop")}</button>
                        <button class:on=move || phone.get() on:click=move |_| phone.set(true)>{tx("profile.phone")}</button>
                    </div>
                </div>
                <div class="pe-frame" class:phone=move || phone.get()>
                    {move || {
                        let space = preview_space();
                        let ctx = Ctx { preview: true, narrow: phone.get(), space, on_badges: noop, on_edit: noop };
                        profile_view_with(draft.get(), user, ctx, Some(shown()))
                    }}
                </div>
            </div>
            {move || picking.get().then(|| view! {
                <GamePicker games=draft.get_untracked().games on_done=Callback::new(move |g: Option<Vec<Game>>| {
                    if let Some(g) = g { draft.update(|d| d.games = g); }
                    picking.set(false);
                })/>
            })}
        </div>
    }
}

fn refresh_space_games_here() {
    if let Some(sp) = store().nav.get_untracked().space {
        refresh_space_games(sp);
    }
}

fn sec(label: &str) -> impl IntoView {
    view! { <div class="pe-sec">{tx(label)}</div> }
}

/// Upload a picture (checked like profile photos); `done` gets (upload id, url).
fn pick_image(e: leptos::ev::Event, done: impl Fn(Id, String) + 'static) {
    let input: web_sys::HtmlInputElement = event_target(&e);
    let Some(f) = input.files().and_then(|l| l.get(0)) else { return };
    input.set_value("");
    let max = store().info.with_untracked(|i| i.as_ref().map_or(MAX_PHOTO_BYTES, |i| i.max_upload_bytes));
    if let Err((key, mb)) = super::photos::check_file(&f.type_(), f.size() as u64, max) {
        return store().toast(text(key, &[("max", &mb.to_string())]), true);
    }
    spawn_local(async move {
        match api::upload(&f, &f.name(), None).await {
            Ok(a) => done(a.id, a.url),
            Err(e) => store().error(e),
        }
    });
}

#[component]
fn LookTab(draft: RwSignal<Profile>, user: Id) -> impl IntoView {
    let kind = RwSignal::new(match draft.with_untracked(|d| d.look.background.clone()) {
        Background::Gradient(_) => "gradient",
        Background::Image(_) => "image",
        Background::Upload(_) => "upload",
    });
    let bg_is = move |b: Background| draft.with(|d| d.look.background == b);
    let dragging = RwSignal::new(None::<usize>);
    let move_block =
        move |from: usize, to: usize| draft.update(|d| super::photos::move_item(&mut d.look.blocks, from, to));
    let frame_hint = |f: &str| {
        AUTO_BADGES
            .iter()
            .find(|(_, _, fr)| *fr == Some(f))
            .map(|(k, g, _)| text(&format!("badges.{k}_{g}.name"), &[("n", &g.to_string())]))
    };
    view! {
        {sec("profile.look.background")}
        <div class="seg">
            {[("gradient", "profile.look.gradient"), ("image", "profile.look.image"), ("upload", "profile.look.upload")].into_iter().map(|(id, label)| view! {
                <button class:on=move || kind.get() == id on:click=move |_| kind.set(id)>{tx(label)}</button>
            }).collect_view()}
        </div>
        {move || match kind.get() {
            "gradient" => view! {
                <div class="pe-swatches">
                    {GRADIENTS.iter().map(|&g| view! {
                        <button class=format!("pe-bg pf-bg-{g}") class:on=move || bg_is(Background::Gradient(g.into())) title=tx(&format!("profile.bg.{g}"))
                            aria-label=tx(&format!("profile.bg.{g}")) on:click=move |_| draft.update(|d| d.look.background = Background::Gradient(g.into()))></button>
                    }).collect_view()}
                </div>
            }.into_any(),
            "image" => view! {
                <div class="pe-swatches" style=move || draft.with(|d| if d.look.accent.is_empty() { String::new() } else { format!("--pf-accent:{}", d.look.accent) })>
                    {IMAGES.iter().map(|&g| view! {
                        <button class=format!("pe-bg pf-img-{g}") class:on=move || bg_is(Background::Image(g.into())) title=tx(&format!("profile.img.{g}"))
                            aria-label=tx(&format!("profile.img.{g}")) on:click=move |_| draft.update(|d| d.look.background = Background::Image(g.into()))></button>
                    }).collect_view()}
                </div>
            }.into_any(),
            _ => view! {
                <div class="row gap8">
                    <label class="gb flat">
                        <Icon name="upload" size=15/>{tx("profile.look.upload_btn")}
                        <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden on:change=move |e| pick_image(e, move |id, url| {
                            draft.try_update(|d| { d.look.background = Background::Upload(id); d.background_url = Some(url); });
                        })/>
                    </label>
                    <span class="small muted">{tx("profile.look.upload_hint")}</span>
                </div>
            }.into_any(),
        }}
        {sec("profile.look.accent")}
        <div class="pe-accents">
            <button class="pe-acc default" class:on=move || draft.with(|d| d.look.accent.is_empty()) title=tx("profile.look.accent_default")
                aria-label=tx("profile.look.accent_default") on:click=move |_| draft.update(|d| d.look.accent.clear())></button>
            {ACCENTS.iter().map(|&c| view! {
                <button class="pe-acc" style=format!("background:{c}") class:on=move || draft.with(|d| d.look.accent == c) aria-label=c
                    on:click=move |_| draft.update(|d| d.look.accent = c.into())></button>
            }).collect_view()}
        </div>
        {sec("profile.look.frame")}
        <div class="pe-frames" style=move || draft.with(|d| if d.look.accent.is_empty() { String::new() } else { format!("--pf-accent:{}", d.look.accent) })>
            {FRAMES.iter().map(|&f| {
                let open = move || draft.with(|d| d.frames.iter().any(|x| x == f));
                let hint = frame_hint(f).unwrap_or_default();
                let title = hint.clone();
                view! {
                    <button class="pe-frame-opt" class:on=move || draft.with(|d| d.look.frame == f) disabled=move || !open()
                        title=title on:click=move |_| draft.update(|d| d.look.frame = f.into())>
                        <span class=format!("pf-frame frame-{f}")><span class="pf-frame-in"><Avatar user=user size=36/></span></span>
                        <span class="tiny" class:pe-unlock=move || !open()>
                            {move || if open() { tx(&format!("profile.frame.{f}")) } else { hint.clone() }}
                        </span>
                    </button>
                }
            }).collect_view()}
        </div>
        {sec("profile.look.featured")}
        <select class="pe-input" on:change=move |e| {
            let v = event_target_value(&e);
            draft.update(|d| d.look.featured = (!v.is_empty()).then_some(v));
        }>
            <option value="" selected=move || draft.with(|d| d.look.featured.is_none())>{tx("profile.look.featured_none")}</option>
            {move || draft.with(|d| d.badges.iter().filter(|b| b.earned_at.is_some() && !b.hidden).cloned().collect::<Vec<_>>()).into_iter().map(|b| {
                let key = b.key.clone();
                let k2 = key.clone();
                view! { <option value=key selected=move || draft.with(|d| d.look.featured.as_ref() == Some(&k2))>{badge_name(&b)}</option> }
            }).collect_view()}
        </select>
        {sec("profile.look.blocks")}
        <div class="pe-blocks">
            {move || draft.with(|d| d.look.blocks.clone()).into_iter().enumerate().map(|(i, b)| {
                let id = b.id.clone();
                let icon = match id.as_str() { "about" => "user", "common" => "members", "games" => "gamepad", "badges" => "award", "word" => "grid", "photos" => "image", _ => "text" };
                let extra = (id == "games").then(|| format!(" · {}", draft.with_untracked(|d| d.games.len())));
                view! {
                    <div class="lrow" class:dragging=move || dragging.get() == Some(i) draggable="true" tabindex="0"
                        on:dragstart=move |e| { if let Some(dt) = e.data_transfer() { let _ = dt.set_data("text/plain", ""); } dragging.set(Some(i)); }
                        on:dragend=move |_| dragging.set(None)
                        on:dragover=move |e| if dragging.get_untracked().is_some() { e.prevent_default() }
                        on:drop=move |e| { e.prevent_default(); if let Some(from) = dragging.get_untracked() { move_block(from, i); } dragging.set(None); }
                        on:keydown=move |e| if e.alt_key() && (e.key() == "ArrowUp" || e.key() == "ArrowDown") {
                            e.prevent_default();
                            let to = if e.key() == "ArrowUp" { i.saturating_sub(1) } else { i + 1 };
                            move_block(i, to);
                        }>
                        <span class="g"><Icon name="grip" size=16/></span>
                        <span class="i"><Icon name=icon size=16/></span>
                        <span class="n">{tx(&format!("profile.block.{id}"))}<span class="muted tiny">{extra}</span></span>
                        <input type="checkbox" class="switch" prop:checked=b.on aria-label=tx(&format!("profile.block.{id}"))
                            on:change=move |e| { let on = event_target_checked(&e); draft.update(|d| d.look.blocks[i].on = on); }/>
                    </div>
                }
            }).collect_view()}
        </div>
        <div class="tiny muted">{tx("profile.look.blocks_hint")}</div>
    }
}

/// A list of short tags: chips with ×, and a field that adds on Enter or comma.
#[component]
fn Tags(
    get: Signal<Vec<String>>,
    set: Callback<Vec<String>>,
    max: usize,
    placeholder: &'static str,
    accent_first: bool,
) -> impl IntoView {
    let typed = RwSignal::new(String::new());
    // Each comma-separated piece becomes a tag (typing a comma, Enter, or pasting a list).
    let add = move || {
        let mut v = get.get_untracked();
        let before = v.len();
        for t in typed.get_untracked().split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if v.len() < max && !v.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                v.push(t.chars().take(MAX_TAG_LEN).collect());
            }
        }
        if v.len() != before {
            set.run(v);
        }
        typed.set(String::new());
    };
    view! {
        <div class="pe-tags">
            {move || get.get().into_iter().enumerate().map(|(i, t)| view! {
                <span class="tag-pill" class:acc=accent_first && i < 2>{t}
                    <button class="chip-x" aria-label=tx("profile.remove") on:click=move |_| { let mut v = get.get_untracked(); v.remove(i); set.run(v); }>"×"</button>
                </span>
            }).collect_view()}
            <Show when=move || get.with(|v| v.len() < max)>
                <input class="pe-tag-input" placeholder=tx(placeholder) prop:value=move || typed.get()
                    on:input=move |e| { typed.set(event_target_value(&e)); if typed.get_untracked().contains(',') { add(); } }
                    on:keydown=move |e| if e.key() == "Enter" { e.prevent_default(); add(); }
                    on:blur=move |_| add()/>
            </Show>
        </div>
    }
}

#[component]
fn AboutTab(
    draft: RwSignal<Profile>,
    me_draft: RwSignal<Mine>,
    photos: RwSignal<Vec<laklak_proto::Photo>>,
    uploading: RwSignal<u32>,
    user: Id,
) -> impl IntoView {
    let s = store();
    let nc = s.nextcloud_session.get_untracked();
    let zones = StoredValue::new(time_zones());
    let field = move |label: &'static str, max: usize, get: fn(&Profile) -> String, set: fn(&mut Profile, String)| {
        view! {
            {sec(label)}
            <input class="pe-input" maxlength=max.to_string() prop:value=move || draft.with(get) on:input=move |e| { let v = event_target_value(&e); draft.update(|d| set(d, v)); }/>
        }
    };
    let mine_field = move |max: u32, get: fn(&Mine) -> String, set: fn(&mut Mine, String), placeholder: String| {
        view! {
            <input class="pe-input" maxlength=max.to_string() placeholder=placeholder prop:value=move || me_draft.with(get)
                on:input=move |e| { let v = event_target_value(&e); me_draft.update(|m| set(m, v)); }/>
        }
    };
    view! {
        {sec("profile.me.picture")}
        <div class="row gap8">
            <Avatar user=user size=56/>
            <label class="gb flat">
                <Icon name="upload" size=15/>{tx("profile.me.change_avatar")}
                <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden
                    on:change=move |e| pick_image(e, |id, _| set_my_picture(id))/>
            </label>
            <Show when=move || s.me.with(|m| m.as_ref().is_some_and(|u| u.avatar.is_some()))>
                <button class="gb flat" on:click=move |_| set_my_picture(0)>{tx("settings.common.remove")}</button>
            </Show>
        </div>
        {nc.then(|| view! { <div class="tiny muted">{tx("profile.me.nextcloud_pic")}</div> })}
        {sec("profile.me.display_name")}
        {mine_field(100, |m| m.name.clone(), |m, v| m.name = v, String::new())}
        {nc.then(|| view! { <div class="tiny muted">{tx("profile.me.nextcloud_name")}</div> })}
        {sec("profile.me.custom_status")}
        {mine_field(128, |m| m.status.clone(), |m, v| m.status = v, tx("profile.me.status_example"))}
        {sec("profile.about.about")}
        <textarea class="pe-input" rows="3" maxlength=MAX_ABOUT_LEN.to_string() prop:value=move || me_draft.with(|m| m.about.clone())
            on:input=move |e| { let v = event_target_value(&e); me_draft.update(|m| m.about = v); }></textarea>
        <div class="tiny muted">{tx("profile.about.about_hint")}</div>
        <Show when=super::photos::photos_on>
            <div class="pe-photos"><super::photos::PhotoSlots photos uploading/></div>
        </Show>
        {sec("profile.about.languages")}
        <Tags get=Signal::derive(move || draft.with(|d| d.facts.languages.clone())) set=Callback::new(move |v| draft.update(|d| d.facts.languages = v))
            max=MAX_LANGUAGES placeholder="profile.about.add" accent_first=false/>
        {sec("profile.about.time_zone")}
        <div class="row gap8">
            <input class="pe-input grow" list="pe-zones" maxlength=MAX_TIME_ZONE_LEN.to_string() placeholder="Europe/Istanbul"
                prop:value=move || draft.with(|d| d.facts.time_zone.clone()) on:input=move |e| { let v = event_target_value(&e); draft.update(|d| d.facts.time_zone = v); }/>
            <button class="gb flat" on:click=move |_| { let tz = device_tz(); draft.update(|d| d.facts.time_zone = tz); }>{tx("profile.about.use_mine")}</button>
        </div>
        <datalist id="pe-zones">{zones.get_value().into_iter().map(|z| view! { <option value=z></option> }).collect_view()}</datalist>
        <div class="tiny muted">{move || match draft.with(usual) {
            Some(h) => text("profile.about.usual_is", &[("hours", &h)]),
            None => tx("profile.about.usual_none"),
        }}</div>
        {field("profile.about.country", MAX_COUNTRY_LEN, |d| d.facts.country.clone(), |d, v| d.facts.country = v)}
        {field("profile.about.pronouns", MAX_PRONOUNS_LEN, |d| d.facts.pronouns.clone(), |d, v| d.facts.pronouns = v)}
        {sec("profile.about.interests")}
        <Tags get=Signal::derive(move || draft.with(|d| d.interests.clone())) set=Callback::new(move |v| draft.update(|d| d.interests = v))
            max=MAX_INTERESTS placeholder="profile.about.add" accent_first=true/>
        <div class="tiny muted">{tx("profile.about.interests_hint")}</div>
        {field("profile.about.text_title", MAX_TEXT_TITLE_LEN, |d| d.text_title.clone(), |d, v| d.text_title = v)}
        {sec("profile.about.text")}
        <textarea class="pe-input" rows="3" maxlength=MAX_TEXT_LEN.to_string() placeholder=tx("profile.about.text_placeholder")
            prop:value=move || draft.with(|d| d.text.clone()) on:input=move |e| { let v = event_target_value(&e); draft.update(|d| d.text = v); }></textarea>
    }
}

/// Your nickname, picture, status and About in one space. Empty fields show your main ones, greyed.
#[component]
fn SpaceTab(
    spaces: Vec<(Id, String)>,
    sp: RwSignal<Option<Id>>,
    here_draft: RwSignal<Here>,
    here_dirty: Memo<bool>,
    me_draft: RwSignal<Mine>,
    user: Id,
    on_pick: Callback<Option<Id>>,
) -> impl IntoView {
    let s = store();
    let has_pic = move || sp.get().and_then(|x| s.member(x, user)).is_some_and(|m| m.avatar.is_some());
    type Get<T> = fn(&T) -> String;
    let input = move |label: &'static str, max: u32, get: Get<Here>, set: fn(&mut Here, String), main: Get<Mine>| {
        view! {
            {sec(label)}
            <input class="pe-input" maxlength=max.to_string() placeholder=move || me_draft.with(main)
                prop:value=move || here_draft.with(get) on:input=move |e| { let v = event_target_value(&e); here_draft.update(|h| set(h, v)); }/>
        }
    };
    view! {
        {sec("profile.space.space")}
        <select class="pe-input" disabled=move || here_dirty.get() on:change=move |e| on_pick.run(event_target_value(&e).parse().ok())>
            {spaces.into_iter().map(|(id, name)| view! {
                <option value=id.to_string() selected=move || sp.get() == Some(id)>{name}</option>
            }).collect_view()}
        </select>
        <div class="tiny muted">{move || tx(if here_dirty.get() { "profile.space.locked" } else { "profile.space.note" })}</div>
        {input("profile.space.nickname", 32, |h| h.nick.clone(), |h, v| h.nick = v, |m| m.name.clone())}
        {sec("profile.space.picture")}
        <div class="row gap8">
            {move || view! { <Avatar user=user size=56 space=sp.get()/> }}
            <label class="gb flat">
                <Icon name="upload" size=15/>{tx("profile.me.change_avatar")}
                <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden on:change=move |e| {
                    if let Some(space) = sp.get_untracked() { pick_image(e, move |id, _| set_space_picture(space, id)) }
                }/>
            </label>
            <Show when=has_pic>
                <button class="gb flat" on:click=move |_| if let Some(space) = sp.get_untracked() { set_space_picture(space, 0) }>
                    {tx("profile.space.use_main_avatar")}
                </button>
            </Show>
        </div>
        {input("profile.space.status", 128, |h| h.status.clone(), |h, v| h.status = v, |m| m.status.clone())}
        {sec("profile.space.about")}
        <textarea class="pe-input" rows="3" maxlength=MAX_ABOUT_LEN.to_string() placeholder=move || me_draft.with(|m| m.about.clone())
            prop:value=move || here_draft.with(|h| h.about.clone())
            on:input=move |e| { let v = event_target_value(&e); here_draft.update(|h| h.about = v); }></textarea>
    }
}

#[component]
fn GamesTab(draft: RwSignal<Profile>, picking: RwSignal<bool>) -> impl IntoView {
    let open = RwSignal::new(0usize);
    // Only which games, not what's typed into them: typing mustn't rebuild the fields.
    let games = Memo::new(move |_| {
        draft.with(|d| {
            d.games
                .iter()
                .map(|g| Game {
                    rank: String::new(),
                    role: String::new(),
                    hours: 0,
                    lfg: false,
                    lfg_until: None,
                    ..g.clone()
                })
                .collect::<Vec<_>>()
        })
    });
    view! {
        <div class="tiny muted pe-note">{tx("profile.games.note")}</div>
        {move || games.get().into_iter().enumerate().map(|(i, g)| {
            if open.get() != i {
                return view! {
                    <button class="lrow wide" on:click=move |_| open.set(i)>
                        <Cover game=g.clone() w=20 h=30/>
                        <span class="n ellipsis">{g.name.clone()}" "<span class="muted tiny">{move || draft.with(|d| d.games.get(i).map(rank_role))}</span></span>
                        {move || draft.with(|d| d.games.get(i).is_some_and(|g| g.lfg)).then(lfg_chip)}
                    </button>
                }.into_any();
            }
            let set = move |f: Box<dyn Fn(&mut Game)>| draft.update(|d| if let Some(g) = d.games.get_mut(i) { f(g) });
            let input = move |label: &'static str, max: usize, get: fn(&Game) -> String, put: fn(&mut Game, String)| view! {
                <div>
                    <div class="tiny muted">{tx(label)}</div>
                    <input class="pe-input" maxlength=max.to_string() prop:value=move || draft.with(|d| d.games.get(i).map(get).unwrap_or_default())
                        on:input=move |e| { let v = event_target_value(&e); set(Box::new(move |g| put(g, v.clone()))); }/>
                </div>
            };
            view! {
                <div class="pe-game">
                    <div class="row gap8">
                        <Cover game=g.clone() w=40 h=60/>
                        <div class="grow"><b>{g.name.clone()}</b>
                            <div class="tiny muted">{if g.appid.is_some() { tx("profile.games.steam") } else { tx("profile.games.custom") }}</div></div>
                        <button class="icon-btn" title=tx("profile.remove") aria-label=tx("profile.remove")
                            on:click=move |_| { draft.update(|d| { d.games.remove(i); }); open.set(0); }><Icon name="trash" size=16/></button>
                    </div>
                    <div class="pe-game-grid">
                        {input("profile.games.rank", MAX_RANK_LEN, |g| g.rank.clone(), |g, v| g.rank = v)}
                        {input("profile.games.role", MAX_RANK_LEN, |g| g.role.clone(), |g, v| g.role = v)}
                        <div>
                            <div class="tiny muted">{tx("profile.games.hours")}</div>
                            <input class="pe-input" type="number" min="0" max=MAX_HOURS.to_string()
                                prop:value=move || draft.with(|d| d.games.get(i).map(|g| g.hours.to_string()).unwrap_or_default())
                                on:input=move |e| { let h = event_target_value(&e).parse::<u32>().unwrap_or(0).min(MAX_HOURS); set(Box::new(move |g| g.hours = h)); }/>
                        </div>
                        <div>
                            <div class="tiny muted">{tx("profile.games.lfg")}</div>
                            <label class="row gap8 pe-lfg">
                                <input type="checkbox" class="switch" prop:checked=move || draft.with(|d| d.games.get(i).is_some_and(|g| g.lfg))
                                    on:change=move |e| { let on = event_target_checked(&e); set(Box::new(move |g| { g.lfg = on; if !on { g.lfg_until = None; } })); }/>
                                {move || draft.with(|d| d.games.get(i).is_some_and(|g| g.lfg)).then(lfg_chip)}
                            </label>
                        </div>
                    </div>
                    <div class="tiny muted">{move || match draft.with(|d| d.games.get(i).and_then(|g| g.lfg_until)) {
                        Some(until) => text("profile.games.lfg_until", &[("time", &util::short_time(until))]),
                        None => tx("profile.games.lfg_hint"),
                    }}</div>
                </div>
            }.into_any()
        }).collect_view()}
        <button class="gb flat" on:click=move |_| picking.set(true)><Icon name="plus" size=16/>
            {move || if draft.with(|d| d.games.is_empty()) { tx("profile.games.add") } else { tx("profile.games.change") }}</button>
    }
}

// ---------------------------------------------------------------- game picker

#[component]
fn GamePicker(games: Vec<Game>, on_done: Callback<Option<Vec<Game>>>) -> impl IntoView {
    let picked = RwSignal::new(games);
    let q = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<StoreGame>::new());
    let searching = RwSignal::new(false);
    let seq = StoredValue::new(0u32);
    let custom = RwSignal::new(None::<Game>);
    let dragging = RwSignal::new(None::<usize>);
    let full = move || picked.with(|p| p.len() >= MAX_GAMES);
    let search = move |text_now: String| {
        q.set(text_now.clone());
        let n = seq.get_value() + 1;
        seq.set_value(n);
        if text_now.trim().is_empty() {
            results.set(vec![]);
            return;
        }
        set_timeout(
            move || {
                if seq.try_get_value() != Some(n) {
                    return;
                }
                searching.set(true);
                spawn_local(async move {
                    let r =
                        api::get::<Vec<StoreGame>>(&format!("/api/games/search?q={}", api::enc(text_now.trim()))).await;
                    // The picker may be closed, or a newer search under way.
                    if seq.try_get_value() == Some(n) {
                        searching.try_set(false);
                        match r {
                            Ok(v) => {
                                results.try_set(v);
                            }
                            Err(e) => store().error(e),
                        }
                    }
                });
            },
            std::time::Duration::from_millis(300),
        );
    };
    let toggle = move |g: StoreGame| {
        picked.update(|p| match p.iter().position(|x| x.appid == Some(g.appid)) {
            Some(i) => {
                p.remove(i);
            }
            None if p.len() < MAX_GAMES => {
                p.push(Game { appid: Some(g.appid), name: g.name.clone(), ..Default::default() })
            }
            None => {}
        })
    };
    let input = NodeRef::<leptos::html::Input>::new();
    input.on_load(|i| {
        request_animation_frame(move || {
            let _ = i.focus();
        })
    });
    let keys = move |e: leptos::ev::KeyboardEvent| {
        if e.key() == "Escape" {
            e.stop_propagation();
            on_done.run(None);
        }
    };
    view! {
        <div class="pf-sheet-back" on:mousedown=move |_| on_done.run(None)>
            <div class="pf-sheet gp" on:mousedown=|e| e.stop_propagation() on:keydown=keys>
                <div class="row">
                    <span class="pe-title grow">{tx("profile.picker.title")}</span>
                    <button class="icon-btn" aria-label=tx("settings.close") on:click=move |_| on_done.run(None)><Icon name="x"/></button>
                </div>
                <div class="small muted">{text("profile.picker.hint", &[("max", &MAX_GAMES.to_string())])}</div>
                <div class="pe-search">
                    <Icon name="search" size=16/>
                    <input node_ref=input placeholder=tx("profile.picker.search") prop:value=move || q.get() on:input=move |e| search(event_target_value(&e))/>
                </div>
                <div class="tiny muted gp-label">{move || if searching.get() { tx("profile.picker.searching") } else { tx("profile.picker.results") }}</div>
                <div class="gp-results">
                    {move || results.get().into_iter().map(|g| {
                        let id = g.appid;
                        let on = move || picked.with(|p| p.iter().any(|x| x.appid == Some(id)));
                        let game = Game { appid: Some(id), name: g.name.clone(), ..Default::default() };
                        let g2 = g.clone();
                        view! {
                            <button class="gp-result" class:on=on disabled=move || !on() && full() on:click=move |_| toggle(g2.clone())>
                                <Cover game=game w=104 h=156/>
                                {move || on().then(|| view! { <span class="gp-check"><Icon name="check" size=14/></span> })}
                                <span class="gp-name">{g.name.clone()}</span>
                            </button>
                        }
                    }).collect_view()}
                    {move || (!q.get().trim().is_empty() && !full()).then(|| view! {
                        <button class="gp-add" on:click=move |_| custom.set(Some(Game { name: q.get_untracked().trim().chars().take(MAX_GAME_NAME_LEN).collect(), color: "#c04d7e".into(), ..Default::default() }))>
                            <Icon name="plus" size=20/>{text("profile.picker.add_named", &[("name", q.get().trim())])}
                        </button>
                    })}
                </div>
                {move || custom.get().map(|g| view! { <CustomGame game=g on_done=Callback::new(move |g: Option<Game>| {
                    if let Some(g) = g {
                        picked.update(|p| if p.len() < MAX_GAMES && !p.iter().any(|x| same_game(x.appid, &x.name, None, &g.name)) { p.push(g) });
                    }
                    custom.set(None);
                })/> })}
                <div class="row gp-tray-head">
                    <b>{tx("profile.picker.favourites")}</b>
                    <span class="small muted">{move || text("profile.picker.count", &[("n", &picked.with(|p| p.len()).to_string()), ("max", &MAX_GAMES.to_string())])}</span>
                </div>
                <div class="gp-tray">
                    {move || picked.get().into_iter().enumerate().map(|(i, g)| view! {
                        <div class="gp-slot" class:dragging=move || dragging.get() == Some(i) draggable="true" tabindex="0" title=g.name.clone()
                            on:dragstart=move |e| { if let Some(dt) = e.data_transfer() { let _ = dt.set_data("text/plain", ""); } dragging.set(Some(i)); }
                            on:dragend=move |_| dragging.set(None)
                            on:dragover=move |e| if dragging.get_untracked().is_some() { e.prevent_default() }
                            on:drop=move |e| { e.prevent_default(); if let Some(from) = dragging.get_untracked() { picked.update(|v| super::photos::move_item(v, from, i)); } dragging.set(None); }
                            on:keydown=move |e| if e.alt_key() && (e.key() == "ArrowLeft" || e.key() == "ArrowRight") {
                                e.prevent_default();
                                let to = if e.key() == "ArrowLeft" { i.saturating_sub(1) } else { i + 1 };
                                picked.update(|v| super::photos::move_item(v, i, to));
                            }>
                            <Cover game=g.clone() w=70 h=105/>
                            <span class="gp-n">{i + 1}</span>
                            <button class="gp-x" aria-label=tx("profile.remove") on:click=move |_| picked.update(|v| { v.remove(i); })><Icon name="x" size=12/></button>
                        </div>
                    }).collect_view()}
                    {move || (picked.with(|p| p.len())..MAX_GAMES).map(|_| view! {
                        <button class="gp-empty" aria-label=tx("profile.picker.search") on:click=move |_| { if let Some(i) = input.get_untracked() { let _ = i.focus(); } }>
                            <Icon name="plus" size=18/>
                        </button>
                    }).collect_view()}
                </div>
                <div class="tiny muted">{tx("profile.picker.order_hint")}</div>
                <div class="row gp-foot">
                    <span class="tiny muted grow">{tx("profile.picker.steam_note")}</span>
                    <button class="gb flat" on:click=move |_| on_done.run(None)>{tx("profile.cancel")}</button>
                    <button class="gb pri" on:click=move |_| on_done.run(Some(picked.get_untracked()))>{tx("profile.done")}</button>
                </div>
            </div>
        </div>
    }
}

/// A game not on Steam: its name, and a colour or an uploaded cover.
#[component]
fn CustomGame(game: Game, on_done: Callback<Option<Game>>) -> impl IntoView {
    let g = RwSignal::new(game);
    view! {
        <div class="gp-custom">
            {move || view! { <Cover game=g.get() w=70 h=105/> }}
            <div class="grow">
                <div class="pe-sec">{tx("profile.picker.name")}</div>
                <input class="pe-input" maxlength=MAX_GAME_NAME_LEN.to_string() prop:value=move || g.with(|g| g.name.clone())
                    on:input=move |e| { let v = event_target_value(&e); g.update(|g| g.name = v); }/>
                <div class="pe-sec">{tx("profile.picker.cover")}</div>
                <div class="pe-accents">
                    {ACCENTS.iter().chain(["#c04d7e", "#5b2a86", "#1b2838"].iter()).map(|&c| view! {
                        <button class="pe-acc" style=format!("background:{c}") aria-label=c class:on=move || g.with(|g| g.color == c && g.cover.is_none())
                            on:click=move |_| g.update(|g| { g.color = c.into(); g.cover = None; g.cover_url = None; })></button>
                    }).collect_view()}
                </div>
                <div class="row gap8">
                    <label class="gb flat"><Icon name="upload" size=15/>{tx("profile.look.upload_btn")}
                        <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden on:change=move |e| pick_image(e, move |id, url| {
                            g.try_update(|g| { g.cover = Some(id); g.cover_url = Some(url); });
                        })/>
                    </label>
                    <span class="spacer"></span>
                    <button class="gb flat" on:click=move |_| on_done.run(None)>{tx("profile.cancel")}</button>
                    <button class="gb pri" disabled=move || g.with(|g| g.name.trim().is_empty()) on:click=move |_| on_done.run(Some(g.get_untracked()))>{tx("profile.picker.add")}</button>
                </div>
            </div>
        </div>
    }
}

// ---------------------------------------------------------------- space badges

/// "Give a badge" as a sheet (from a profile or the badge overview).
#[component]
pub fn GiveBadge(space: Id, badge: Option<Id>, to: Option<Id>) -> impl IntoView {
    view! { <BadgeForm space badge to on_done=Callback::new(|_| store().modal.set(None))/> }
}

#[component]
pub fn BadgeForm(space: Id, badge: Option<Id>, to: Option<Id>, on_done: Callback<()>) -> impl IntoView {
    let s = store();
    let name = RwSignal::new(String::new());
    let what = RwSignal::new(String::new());
    let color = RwSignal::new("#c04d7e".to_string());
    let icon = RwSignal::new("trophy".to_string());
    let image = RwSignal::new(None::<(Id, String)>);
    let people = RwSignal::new(to.into_iter().collect::<Vec<Id>>());
    let find = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    if let Some(id) = badge {
        spawn_local(async move {
            match api::get::<Vec<SpaceBadge>>(&format!("/api/spaces/{space}/badges")).await {
                Ok(list) => {
                    if let Some(b) = list.into_iter().find(|b| b.id == id) {
                        name.try_set(b.name);
                        what.try_set(b.description);
                        color.try_set(b.color);
                        icon.try_set(b.icon);
                        image.try_set(b.image_id.zip(b.image));
                        people.try_update(|p| {
                            for (u, _) in b.recipients {
                                if !p.contains(&u) {
                                    p.push(u);
                                }
                            }
                        });
                    }
                }
                Err(e) => store().error(e),
            }
        });
    }
    let space_name = move || s.space(space).map(|sp| sp.name).unwrap_or_default();
    let candidates = move || {
        let q = i18n::fold(&find.get());
        if q.is_empty() {
            return vec![];
        }
        let mut v: Vec<Id> =
            s.space(space).map(|sp| sp.members.iter().map(|m| m.user_id).collect()).unwrap_or_default();
        v.retain(|u| !people.with(|p| p.contains(u)) && i18n::fold(&s.name(*u, Some(space))).contains(&q));
        v.truncate(6);
        v
    };
    let preview = move || Badge {
        key: String::new(),
        kind: "space".into(),
        goal: 0,
        earned_at: Some(0),
        progress: None,
        share: None,
        hidden: false,
        frame: None,
        space: Some(SpaceBadgeInfo {
            id: 0,
            space_id: space,
            space_name: space_name(),
            name: name.get(),
            description: what.get(),
            color: color.get(),
            icon: icon.get(),
            image: image.get().map(|i| i.1),
        }),
    };
    let submit = move |_| {
        busy.set(true);
        let body = SpaceBadgeEdit {
            name: name.get_untracked(),
            description: what.get_untracked(),
            color: color.get_untracked(),
            icon: icon.get_untracked(),
            image: image.get_untracked().map(|i| i.0),
            recipients: people.get_untracked(),
        };
        spawn_local(async move {
            let res = match badge {
                Some(id) => {
                    api::call::<_, SpaceBadge>("PATCH", &format!("/api/spaces/{space}/badges/{id}"), &body).await
                }
                None => api::call::<_, SpaceBadge>("POST", &format!("/api/spaces/{space}/badges"), &body).await,
            };
            if busy.try_set(false).is_some() {
                return;
            }
            match res {
                Ok(_) => {
                    store()
                        .toast(tx(if badge.is_some() { "settings.common.saved" } else { "badges.given_toast" }), false);
                    store().profile_rev.update(|n| *n += 1);
                    on_done.run(());
                }
                Err(e) => store().error(e),
            }
        });
    };
    let delete = move |_| {
        let Some(id) = badge else { return };
        store().confirm(&tx("badges.delete_title"), &tx("badges.delete_body"), &tx("badges.delete"), move || {
            spawn_local(async move {
                match api::act("DELETE", &format!("/api/spaces/{space}/badges/{id}")).await {
                    Ok(()) => {
                        store().profile_rev.update(|n| *n += 1);
                        on_done.run(());
                    }
                    Err(e) => store().error(e),
                }
            })
        });
    };
    view! {
        <div class="give">
            <h2>{tx(if badge.is_some() { "badges.edit_title" } else { "profile.give_badge" })}</h2>
            <div class="small muted">{move || text("badges.sheet_where", &[("space", &space_name())])}</div>
            <div class="pe-sec">{tx("badges.name")}</div>
            <input class="pe-input" maxlength=MAX_BADGE_NAME_LEN.to_string() prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            <div class="pe-sec">{tx("badges.picture")}</div>
            <div class="give-icons">
                {BADGE_ICONS.iter().map(|&i| view! {
                    <button class="give-icon" class:on=move || image.with(Option::is_none) && icon.get() == i aria-label=i
                        on:click=move |_| { icon.set(i.into()); image.set(None); }><Icon name=i size=18/></button>
                }).collect_view()}
                <label class="give-icon" class:on=move || image.with(Option::is_some) title=tx("profile.look.upload_btn")>
                    <Icon name="upload" size=18/>
                    <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" hidden on:change=move |e| pick_image(e, move |id, url| { image.try_set(Some((id, url))); })/>
                </label>
            </div>
            <div class="pe-sec">{tx("badges.colour")}</div>
            <div class="pe-accents">
                {ACCENTS.iter().chain(["#c04d7e"].iter()).map(|&c| view! {
                    <button class="pe-acc" style=format!("background:{c}") aria-label=c class:on=move || color.get() == c on:click=move |_| color.set(c.into())></button>
                }).collect_view()}
            </div>
            <div class="pe-sec">{tx("badges.what")}</div>
            <input class="pe-input" maxlength=MAX_BADGE_WHAT_LEN.to_string() prop:value=move || what.get() on:input=move |e| what.set(event_target_value(&e))/>
            <div class="pe-sec">{tx("badges.give_to")}</div>
            <div class="pe-tags">
                {move || people.get().into_iter().map(|u| view! {
                    <span class="tag-pill"><Avatar user=u size=18 space=Some(space)/>{s.name(u, Some(space))}
                        <button class="chip-x" aria-label=tx("profile.remove") on:click=move |_| people.update(|p| p.retain(|x| *x != u))>"×"</button>
                    </span>
                }).collect_view()}
                <input class="pe-tag-input" placeholder=tx("badges.add_people") prop:value=move || find.get() on:input=move |e| find.set(event_target_value(&e))/>
            </div>
            <div class="give-found">
                {move || candidates().into_iter().map(|u| view! {
                    <button class="lrow wide" on:click=move |_| { people.update(|p| p.push(u)); find.set(String::new()); }>
                        <Avatar user=u size=24 space=Some(space)/><span class="n">{s.name(u, Some(space))}</span>
                    </button>
                }).collect_view()}
            </div>
            <div class="pe-sec">{tx("badges.preview")}</div>
            <div class="give-preview">
                {move || medal(&preview(), 56)}
                <div>
                    <div class="bdg-name">{move || { let n = name.get(); if n.trim().is_empty() { tx("badges.name") } else { n } }}</div>
                    <div class="small muted">{move || what.get()}</div>
                    <div class="tiny muted">{move || text("badges.space_badge", &[("space", &space_name())])}</div>
                </div>
            </div>
            <div class="modal-foot">
                {badge.is_some().then(|| view! { <button class="btn danger-link" on:click=delete>{tx("badges.delete")}</button> })}
                <span class="spacer"></span>
                <button class="btn link" on:click=move |_| on_done.run(())>{tx("profile.cancel")}</button>
                <button class="btn primary" disabled=move || busy.get() || name.with(|n| n.trim().is_empty()) on:click=submit>
                    {move || if badge.is_some() { tx("profile.save") } else { util::plural(i18n::current(), "plural.give_to", people.with(|p| p.len()), &[]) }}
                </button>
            </div>
        </div>
    }
}

/// Space settings › Badges: the space's badges, who has them, and making new ones.
#[component]
pub fn SpaceBadges(space: Id) -> impl IntoView {
    let list = RwSignal::new(Vec::<SpaceBadge>::new());
    let editing = RwSignal::new(None::<Option<Id>>);
    let reload = move || {
        spawn_local(async move {
            match api::get(&format!("/api/spaces/{space}/badges")).await {
                Ok(v) => {
                    list.try_set(v);
                }
                Err(e) => store().error(e),
            }
        })
    };
    reload();
    let done = Callback::new(move |_| {
        editing.set(None);
        reload();
    });
    view! {
        {move || match editing.get() {
            Some(badge) => view! { <BadgeForm space badge to=None on_done=done/> }.into_any(),
            None => view! {
                <h2>{tx("badges.title")}</h2>
                <p class="muted">{tx("badges.settings_intro")}</p>
                <button class="btn primary" on:click=move |_| editing.set(Some(None))><Icon name="plus" size=16/>{tx("badges.new")}</button>
                <div class="give-list">
                    {move || list.get().into_iter().map(|b| {
                        let id = b.id;
                        let shown = Badge {
                            key: String::new(), kind: "space".into(), goal: 0, earned_at: Some(0), progress: None, share: None, hidden: false, frame: None,
                            space: Some(SpaceBadgeInfo { id, space_id: space, space_name: String::new(), name: b.name.clone(), description: b.description.clone(),
                                color: b.color.clone(), icon: b.icon.clone(), image: b.image.clone() }),
                        };
                        view! {
                            <div class="bdg-card">
                                {medal(&shown, 48)}
                                <div class="bdg-text">
                                    <div class="bdg-name">{b.name.clone()}</div>
                                    <div class="small muted">{b.description.clone()}</div>
                                    <div class="tiny muted">{util::plural(i18n::current(), "plural.people", b.recipients.len(), &[])}</div>
                                </div>
                                <button class="btn small" on:click=move |_| editing.set(Some(Some(id)))>{tx("badges.edit")}</button>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any(),
        }}
    }
}

// ---------------------------------------------------------------- who plays…?

/// The game filter on top of a space's member list.
#[component]
pub fn WhoPlaysBar(space: Id) -> impl IntoView {
    let s = store();
    // Now, every two minutes, and whenever someone joins or leaves a call (joining one ends LFG).
    let in_calls = Memo::new(move |_| s.voice.with(|v| v.keys().copied().collect::<std::collections::BTreeSet<Id>>()));
    Effect::new(move |_| {
        in_calls.track();
        refresh_space_games(space);
    });
    if let Ok(h) = set_interval_with_handle(move || refresh_space_games(space), std::time::Duration::from_secs(120)) {
        on_cleanup(move || h.clear());
    }
    let open = RwSignal::new(false);
    let q = RwSignal::new(String::new());
    let current = move || s.who_plays.get().filter(|w| w.space == space);
    let games = move || {
        let f = i18n::fold(&q.get());
        s.space_games
            .with(|m| m.get(&space).map(|g| g.games.clone()).unwrap_or_default())
            .into_iter()
            .filter(|g| i18n::fold(&g.name).contains(&f))
            .collect::<Vec<_>>()
    };
    let pick = move |g: SpaceGame| {
        open.set(false);
        q.set(String::new());
        spawn_local(async move {
            let path = match g.appid {
                Some(a) => format!("/api/spaces/{space}/players?appid={a}"),
                None => format!("/api/spaces/{space}/players?name={}", api::enc(&g.name)),
            };
            match api::get::<Vec<GamePlayer>>(&path).await {
                Ok(players) => store().who_plays.set(Some(WhoPlays { space, game: g, players })),
                Err(e) => store().error(e),
            }
        });
    };
    view! {
        <div class="wp">
            {move || match current() {
                Some(w) => view! {
                    <div class="wp-chip">
                        <Icon name="gamepad" size=16/><span class="tiny muted">{tx("profile.wp.title")}</span>
                        <b class="ellipsis grow">{w.game.name.clone()}</b>
                        <button class="chip-x" aria-label=tx("profile.wp.clear") on:click=move |_| store().who_plays.set(None)>"×"</button>
                    </div>
                }.into_any(),
                None => view! {
                    <button class="wp-btn" on:click=move |e| { e.stop_propagation(); open.update(|o| *o = !*o); }>
                        <Icon name="gamepad" size=16/><span class="grow">{tx("profile.wp.title")}</span><Icon name="chevron" size=14/>
                    </button>
                }.into_any(),
            }}
            <Show when=move || open.get()>
                <div class="wp-pop" on:click=|e| e.stop_propagation()>
                    <div class="pe-search"><Icon name="search" size=14/>
                        <input placeholder=move || text("profile.wp.search", &[("space", &s.space(space).map(|x| x.name).unwrap_or_default())])
                            prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e))/>
                    </div>
                    <div class="tiny muted wp-label">{tx("profile.wp.most_played")}</div>
                    {move || {
                        let v = games();
                        if v.is_empty() {
                            return view! { <div class="small muted wp-empty">{tx("profile.wp.empty")}</div> }.into_any();
                        }
                        v.into_iter().map(|g| {
                            let count = if g.lfg > 0 {
                                text("profile.wp.count_lfg", &[("n", &g.players.to_string()), ("lfg", &g.lfg.to_string())])
                            } else {
                                g.players.to_string()
                            };
                            let g2 = g.clone();
                            view! {
                                <button class="lrow wide" on:click=move |_| pick(g2.clone())>
                                    <Cover game=Game { appid: g.appid, name: g.name.clone(), color: g.color.clone(), cover_url: g.cover_url.clone(), ..Default::default() } w=20 h=30/>
                                    <span class="n ellipsis">{g.name.clone()}</span>
                                    <span class="tiny muted">{count}</span>
                                </button>
                            }
                        }).collect_view().into_any()
                    }}
                </div>
            </Show>
        </div>
    }
}

/// The member list's groups while a game is picked: looking for a group, then who plays it (by rank), then the
/// rest (faded). Each: (label, people, faded).
pub fn who_plays_groups(users: &[Id], w: &WhoPlays) -> Vec<(String, Vec<Id>, bool)> {
    let s = store();
    let mut lfg = vec![];
    let mut plays = vec![];
    for p in w.players.iter().filter(|p| users.contains(&p.user_id)) {
        if p.game.lfg { lfg.push(p.user_id) } else { plays.push(p.user_id) }
    }
    let mut others: Vec<Id> = users.iter().copied().filter(|u| !w.players.iter().any(|p| p.user_id == *u)).collect();
    others.sort_by_cached_key(|&u| util::name_key(&s.name(u, Some(w.space))));
    let group =
        |label: String, v: &Vec<Id>| i18n::text("members.group", &[("label", &label), ("count", &v.len().to_string())]);
    [
        (group(tx("profile.wp.lfg"), &lfg), lfg, false),
        (group(text("profile.wp.plays", &[("game", &w.game.name)]), &plays), plays, false),
        (group(tx("profile.wp.others"), &others), others, true),
    ]
    .into_iter()
    .filter(|g| !g.1.is_empty())
    .collect()
}

/// `user`'s game in the picked filter, if they play it.
pub fn filtered_game(space: Option<Id>, user: Id) -> Option<Game> {
    let w = store().who_plays.get().filter(|w| Some(w.space) == space)?;
    w.players.into_iter().find(|p| p.user_id == user).map(|p| p.game)
}

/// A member row's line while filtering: rank and role.
pub fn rank_line(g: &Game) -> impl IntoView + use<> {
    let text = rank_role(g);
    view! { <span class="sub ellipsis wp-rank"><Icon name="star" size=12/>{text}</span> }
}

/// The profile card's part: the filtered game first, then what you share.
#[component]
pub fn PopoutExtra(user: Id, data: RwSignal<Option<Profile>>) -> impl IntoView {
    let s = store();
    let space = s.nav.get_untracked().space;
    let game = filtered_game(space, user);
    view! {
        {game.map(|g| {
            let name = g.name.clone();
            view! {
                <div class="profile-section">
                    <div class="profile-label">{tx("profile.plays")}</div>
                    {game_card(&g, 44)}
                    {move || data.with(|d| d.as_ref().map(|p| p.games.iter().filter(|x| x.name != name).count())).filter(|n| *n > 0)
                        .map(|n| view! { <div class="tiny muted">{text("profile.more_games", &[("n", &n.to_string())])}</div> })}
                </div>
            }
        })}
        {move || data.get().and_then(|p| p.in_common).map(|c| {
            let mut parts: Vec<String> = vec![];
            if !c.games.is_empty() {
                parts.push(c.games.join(", "));
            }
            if !c.spaces.is_empty() {
                parts.push(util::plural(i18n::current(), "plural.spaces", c.spaces.len(), &[]));
            }
            (!parts.is_empty()).then(|| view! {
                <div class="profile-section small"><b>{tx("profile.in_common")}</b>" "<span class="muted">{parts.join(" · ")}</span></div>
            })
        })}
    }
}

#[component]
pub fn OpenProfile(user: Id) -> impl IntoView {
    view! { <button class="btn wide" on:click=move |_| open(user)><Icon name="user" size=16/>{tx("profile.open")}</button> }
}
