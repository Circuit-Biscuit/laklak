//! Member list (right column) and the profile popout.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::*;

use super::icons::Icon;
use super::{Avatar, status_label};
use crate::i18n::{self, t, t_string, use_i18n};
use crate::store::{MEMBERS_WIDTH, open_dm, store};
use crate::{api, util};

#[component]
pub fn MemberList() -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    // Like Discord: online members under their highest "display separately" role, then Online, then Offline.
    let groups = move || {
        let Some(c) = s.nav.get().channel.and_then(|c| s.channel(c)) else { return vec![] };
        let space = c.space_id;
        let sp = space.and_then(|id| s.space(id));
        let users: Vec<Id> = match &sp {
            // Only who can see this channel (private channels have a shorter list).
            Some(sp) => sp.viewers(&c),
            None => c.recipients.clone(),
        };
        // "Who plays…?": LFG first, then players by rank, the rest faded.
        if let Some(w) = space.and_then(|sp| s.who_plays.get().filter(|w| w.space == sp)) {
            return super::profile::who_plays_groups(&users, &w).into_iter().map(|(l, v, faded)| (l, v, space, faded)).collect();
        }
        let mut hoisted: Vec<(i64, String, Vec<Id>)> = vec![];
        let mut online = vec![];
        let mut offline = vec![];
        for u in users {
            if s.status(u) == Status::Offline {
                offline.push(u);
                continue;
            }
            match sp.as_ref().and_then(|sp| sp.roles_of(u).into_iter().find(|r| r.hoist).cloned()) {
                Some(r) => match hoisted.iter_mut().find(|(pos, ..)| *pos == r.position) {
                    Some(g) => g.2.push(u),
                    None => hoisted.push((r.position, r.name.clone(), vec![u])),
                },
                None => online.push(u),
            }
        }
        hoisted.sort_by_key(|(pos, ..)| std::cmp::Reverse(*pos));
        let mut out = vec![];
        for (label, mut v) in hoisted.into_iter().map(|(_, n, v)| (n, v)).chain([(i18n::text("shell.status_online", &[]), online), (i18n::text("shell.status_offline", &[]), offline)]) {
            if !v.is_empty() {
                v.sort_by_cached_key(|&u| util::name_key(&s.name(u, space)));
                out.push((i18n::text("members.group", &[("label", &label), ("count", &v.len().to_string())]), v, space, false));
            }
        }
        out
    };
    // Width: dragged at the left edge, like the channel list's right edge.
    let width = RwSignal::new(s.prefs.with_untracked(|p| p.members_width).clamp(MEMBERS_WIDTH.1, MEMBERS_WIDTH.2));
    let bar_space = Memo::new(move |_| s.nav.get().channel.and_then(|c| s.channel(c)).and_then(|c| c.space_id));
    let save = Callback::new(move |w| {
        s.prefs.update(|p| p.members_width = w);
        s.save_prefs();
    });
    view! {
        <super::sidebar::ResizeHandle width=width limits=MEMBERS_WIDTH left=true on_save=save
            label=Signal::derive(move || t_string!(i18n, members.resize_label).to_string())/>
        <aside class="members scroll" style:--members-w=move || format!("{}px", width.get())>
            <Show when=move || s.mobile.get()>
                <header class="chat-head">
                    <button class="icon-btn back" title=move || t_string!(i18n, members.back) on:click=|_| crate::store::go_back()><Icon name="arrow-left"/></button>
                    <span class="title">{t!(i18n, members.title)}</span>
                </header>
            </Show>
            {move || bar_space.get().map(|sp| view! { <super::profile::WhoPlaysBar space=sp/> })}
            <For each=groups key=|(l, v, _, faded)| (l.clone(), v.clone(), *faded) let:g>
                {
                    let (label, users, space, faded) = g;
                    view! {
                        <div class="members-label">{label}</div>
                        {users.into_iter().map(|u| view! { <MemberRow user=u space=space faded=faded/> }).collect_view()}
                    }
                }
            </For>
        </aside>
    }
}

#[component]
fn MemberRow(user: Id, space: Option<Id>, #[prop(optional)] faded: bool) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let color = move || s.role_color(space, user);
    view! {
        <div class="member" class:faded=faded class:offline=move || s.status(user) == Status::Offline
            on:click=move |e| s.open_profile(&e, user)
            on:contextmenu=move |e| super::volume::open_user_menu(&e, user, space)>
            <Avatar user=user size=32 status=true space=space/>
            <div class="member-text">
                <span class="name ellipsis" style:color=color>
                    {move || s.name(user, space)}
                    {move || (space.and_then(|sp| s.space(sp)).map(|sp| sp.owner_id) == Some(user)).then(|| view! { <span class="crown" title=move || t_string!(i18n, members.owner)>"👑"</span> })}
                    {move || s.user(user).is_some_and(|u| u.bot).then(|| view! { <span class="tag">"BOT"</span> })}
                    {move || super::profile::is_lfg(space, user).then(super::profile::lfg_chip)}
                </span>
                {move || match super::profile::filtered_game(space, user) {
                    Some(g) => super::profile::rank_line(&g).into_any(),
                    None => s.status_text(user, space).map(|c| view! { <span class="sub ellipsis">{c}</span> }).into_any(),
                }}
            </div>
            {move || s.voice.with(|v| v.get(&user).map(|v| v.channel_id)).map(|_| view! { <span class="in-call" title=move || t_string!(i18n, members.in_call)><Icon name="speaker" size=14/></span> })}
        </div>
    }
}

#[component]
pub fn PopoutHost() -> impl IntoView {
    let s = store();
    view! {
        {move || s.popout.get().map(|p| view! { <Profile user=p.user x=p.x y=p.y/> })}
        <super::emoji::PickerHost/>
        <super::gif::GifPickerHost/>
    }
}

#[component]
fn Profile(user: Id, x: i32, y: i32) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let me = s.me_id();
    let space = s.nav.get_untracked().space;
    let win = util::window();
    let vw = win.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1200.0) as i32;
    let vh = win.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0) as i32;
    let (w, h) = (320, 500);
    let left = if x + w + 16 > vw { (x - w - 16).max(8) } else { x + 16 };
    let top = (y - 60).clamp(8, (vh - h - 8).max(8));
    let u = move || s.user(user);
    let member = space.and_then(|sp| s.member(sp, user));
    let data = RwSignal::new(None);
    super::profile::fetch(user, data);
    // A nickname here comes first; then your own name next to the username.
    let main = move || u().map(|u| u.display_name).unwrap_or_default();
    let nick = move || Some(s.name(user, space)).filter(|n| *n != main());
    let note = RwSignal::new(String::new());
    let send = move || {
        let text = note.get_untracked();
        if text.trim().is_empty() {
            return;
        }
        open_dm(user);
        // Wait for the DM to open, then send; never into whatever other channel is open.
        set_timeout(
            move || {
                let s = store();
                match s.nav.get_untracked().channel.and_then(|c| s.channel(c)).filter(|c| c.kind.is_dm() && c.recipients.contains(&user)) {
                    Some(c) => crate::store::send_message(c.id, text, vec![], false, false),
                    None => s.toast(i18n::text("members.err_open_dm", &[]), true),
                }
            },
            std::time::Duration::from_millis(400),
        );
    };
    view! {
        <div class="profile" style:left=format!("{left}px") style:top=format!("{top}px") on:click=|e| e.stop_propagation()>
            <super::profile::CardHead user space data/>
            <div class="profile-body">
                <div class="profile-name">{move || nick().unwrap_or_else(main)}</div>
                <div class="profile-username">
                    {move || nick().map(|_| format!("{} · ", main()))}{move || u().map(|u| u.username).unwrap_or_default()}
                    {move || u().filter(|u| u.admin).map(|_| view! { <span class="tag">{move || i18n::upper(t_string!(i18n, members.server_admin), i18n::current())}</span> })}
                    {move || u().filter(|u| u.bot).map(|_| view! { <span class="tag">"BOT"</span> })}
                </div>
                {move || s.status_text(user, space).map(|c| view! { <div class="profile-status">{c}</div> })}
                <super::profile::PopoutExtra user=user data/>
                <div class="profile-section">
                    <div class="profile-label">{t!(i18n, members.status)}</div>
                    <div>{move || status_label(s.status(user))}</div>
                </div>
                {move || space.and_then(|sp| s.member(sp, user)).and_then(|m| m.about).or_else(|| u().map(|u| u.about))
                    .filter(|a| !a.is_empty()).map(|about| view! {
                    <div class="profile-section">
                        <div class="profile-label">{t!(i18n, members.about)}</div>
                        <div class="profile-about">{crate::markdown::render(&about, None)}</div>
                    </div>
                })}
                <Show when=super::photos::photos_on><super::photos::PhotoRow user=user/></Show>
                <div class="profile-section">
                    <div class="profile-label">{t!(i18n, members.since)}</div>
                    <div class="muted">
                        {move || u().map(|u| util::day_label(u.created_at)).unwrap_or_default()}
                        {member.as_ref().map(|m| { let at = m.joined_at; move || format!(" · {}", i18n::text("members.joined", &[("date", &util::day_label(at))])) })}
                    </div>
                </div>
                {space.filter(|_| member.is_some()).map(|sp| view! {
                    <div class="profile-section">
                        <div class="profile-label">{t!(i18n, members.roles)}</div>
                        <RoleChips space=sp user=user/>
                    </div>
                })}
                <super::profile::OpenProfile user=user/>
                {if user == me {
                    view! {
                        <button class="btn wide" on:click=move |_| super::profile::edit("about", None)>
                            <Icon name="edit" size=16/>{t!(i18n, members.edit_profile)}
                        </button>
                    }.into_any()
                } else {
                    view! {
                        <input class="profile-note" placeholder=move || i18n::text("members.message_placeholder", &[("name", &u().map(|u| u.username).unwrap_or_default())])
                            prop:value=move || note.get() on:input=move |e| note.set(event_target_value(&e))
                            on:keydown=move |e| if e.key() == "Enter" { send(); }/>
                    }.into_any()
                }}
            </div>
        </div>
    }
}

/// A member's roles as chips; people with Manage roles can add roles below their own and remove them.
#[component]
pub fn RoleChips(space: Id, user: Id) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let picking = RwSignal::new(false);
    let can_manage = move || s.can(Some(space), perm::MANAGE_ROLES);
    let my_rank = move || s.rank(space, s.me_id());
    let held = move || s.space(space).map(|sp| sp.roles_of(user).into_iter().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let assignable = move || {
        let mine = s.perms(Some(space));
        let have: Vec<Id> = held().iter().map(|r| r.id).collect();
        s.space(space)
            .map(|sp| sp.roles.into_iter().filter(|r| r.position < my_rank() && r.permissions & !mine == 0 && !have.contains(&r.id)).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let set = move |role: Id, add: bool| {
        spawn_local(async move {
            let path = format!("/api/spaces/{space}/members/{user}/roles/{role}");
            if let Err(e) = api::act(if add { "PUT" } else { "DELETE" }, &path).await {
                store().error(e);
            }
        })
    };
    view! {
        <div class="role-chips">
            {move || held().into_iter().map(|r| {
                let id = r.id;
                let removable = can_manage() && r.position < my_rank();
                view! {
                    <span class="role-chip">
                        <span class="role-dot" style:background=role_swatch(&r.color)></span>
                        {(!r.emoji.is_empty()).then(|| view! { <span class="role-emoji">{r.emoji.clone()}</span> })}
                        <span>{r.name.clone()}</span>
                        {removable.then(|| view! { <button class="chip-x" title=move || t_string!(i18n, members.remove_role) on:click=move |_| set(id, false)>"×"</button> })}
                    </span>
                }
            }).collect_view()}
            <Show when=move || can_manage() && !assignable().is_empty()>
                <button class="role-chip add" title=move || t_string!(i18n, members.add_role) on:click=move |_| picking.update(|p| *p = !*p)>"+"</button>
            </Show>
            {move || (held().is_empty() && !can_manage()).then(|| view! { <span class="muted small">{t!(i18n, members.no_roles)}</span> })}
        </div>
        <Show when=move || picking.get()>
            <div class="role-pick">
                {move || assignable().into_iter().map(|r| {
                    let id = r.id;
                    view! {
                        <button on:click=move |_| { picking.set(false); set(id, true); }>
                            <span class="role-dot" style:background=role_swatch(&r.color)></span>
                            {(!r.emoji.is_empty()).then(|| r.emoji.clone())}" "{r.name.clone()}
                        </button>
                    }
                }).collect_view()}
            </div>
        </Show>
    }
}

/// A role's colour for dots and swatches (grey when it has none).
pub fn role_swatch(color: &str) -> String {
    if color.is_empty() { "#99aab5".into() } else { color.into() }
}
