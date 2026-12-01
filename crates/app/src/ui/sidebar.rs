//! Second column: the space's channels (or your DMs), with you and your call in one card at the top.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::{Channel, ChannelKind, ChannelType, Event, Id, Status, UpdateChannel, VoiceState, perm};
use wasm_bindgen::JsCast;

use super::icons::Icon;
use super::{Avatar, menu};
use crate::i18n::{self, t, t_string, upper, use_i18n};
use crate::store::{MenuItem, Modal, SIDEBAR_WIDTH, open_channel, set_status, store};
use crate::{api, voice};

/// Rules first, then announcements, other text, voice; then the saved position.
fn sort_key(c: &Channel) -> (u8, i32, Id) {
    let rank = match (c.kind, c.channel_type) {
        (ChannelKind::Voice, _) => 3,
        (_, ChannelType::Rules) => 0,
        (_, ChannelType::Announcement) => 1,
        _ => 2,
    };
    (rank, c.position, c.id)
}

/// Channels in display order: loose channels first, then each category followed by its children.
pub fn ordered_channels(chans: &[Channel]) -> Vec<Channel> {
    let mut loose: Vec<&Channel> =
        chans.iter().filter(|c| c.kind != ChannelKind::Category && c.parent_id.is_none_or(|p| !chans.iter().any(|x| x.id == p))).collect();
    loose.sort_by_key(|c| sort_key(c));
    let mut cats: Vec<&Channel> = chans.iter().filter(|c| c.kind == ChannelKind::Category).collect();
    cats.sort_by_key(|c| (c.position, c.id));
    let mut out: Vec<Channel> = loose.into_iter().cloned().collect();
    for cat in cats {
        out.push(cat.clone());
        let mut kids: Vec<&Channel> = chans.iter().filter(|c| c.parent_id == Some(cat.id) && c.kind != ChannelKind::Category).collect();
        kids.sort_by_key(|c| sort_key(c));
        out.extend(kids.into_iter().cloned());
    }
    out
}

/// Where a drop puts `src` (before or after `target`; onto a category: at its top): the new category and the
/// new order of its neighbours (for a category: of all categories).
fn plan_move(chans: &[Channel], src: Id, target: Id, after: bool) -> Option<(Option<Id>, Vec<Id>)> {
    let get = |id: Id| chans.iter().find(|c| c.id == id);
    let is_cat = |c: &Channel| c.kind == ChannelKind::Category;
    let cat_of = |c: &Channel| c.parent_id.filter(|&p| get(p).is_some_and(is_cat));
    let (a, b) = (get(src)?, get(target)?);
    if src == target || a.kind == ChannelKind::Thread || b.kind == ChannelKind::Thread {
        return None;
    }
    let in_cat = |p: Option<Id>| chans.iter().filter(move |c| !is_cat(c) && c.kind != ChannelKind::Thread && cat_of(c) == p);
    let (parent, mut group, at): (Option<Id>, Vec<&Channel>, Option<Id>) = match (is_cat(a), is_cat(b)) {
        (true, true) => (None, chans.iter().filter(|c| is_cat(c)).collect(), Some(target)),
        (true, false) => return None,
        (false, true) => (Some(target), in_cat(Some(target)).collect(), None),
        (false, false) => (cat_of(b), in_cat(cat_of(b)).collect(), Some(target)),
    };
    group.sort_by_key(|c| sort_key(c));
    let mut ids: Vec<Id> = group.iter().map(|c| c.id).filter(|&id| id != src).collect();
    let i = match at {
        Some(t) => ids.iter().position(|&x| x == t)? + usize::from(after),
        None => 0,
    };
    ids.insert(i, src);
    Some((parent, ids))
}

/// Move a channel or category (drag and drop, or Move up / down in its settings): shown at once, then saved,
/// renumbering its neighbours with the existing channel update call.
pub fn move_channel(src: Id, target: Id, after: bool) {
    let s = store();
    let Some(chans) = s.channel(src).and_then(|c| c.space_id).and_then(|sp| s.space(sp)).map(|sp| sp.channels) else { return };
    let Some((parent, order)) = plan_move(&chans, src, target, after) else { return };
    let mut changed: Vec<(Channel, UpdateChannel)> = Vec::new();
    for (i, id) in order.into_iter().enumerate() {
        let Some(c) = chans.iter().find(|c| c.id == id) else { continue };
        let moved = c.kind != ChannelKind::Category && c.parent_id != parent;
        if c.position != i as i32 || moved {
            changed.push((c.clone(), UpdateChannel { position: Some(i as i32), parent_id: moved.then(|| parent.unwrap_or(0)), ..Default::default() }));
        }
    }
    for (c, u) in &changed {
        let parent_id = if u.parent_id.is_some() { parent } else { c.parent_id };
        crate::store::apply(Event::ChannelUpdate(Channel { position: u.position.unwrap_or(c.position), parent_id, ..c.clone() }));
    }
    spawn_local(async move {
        for (i, (c, u)) in changed.iter().enumerate() {
            if let Err(e) = api::call::<_, Channel>("PATCH", &format!("/api/channels/{}", c.id), u).await {
                store().error(e);
                // Put back what didn't get saved.
                for (c, _) in &changed[i..] {
                    crate::store::apply(Event::ChannelUpdate(c.clone()));
                }
                return;
            }
        }
    });
}

/// Drag and drop in the channel list: the row in hand, and where it would land (row, after it?).
#[derive(Clone, Copy)]
struct Dnd {
    dragging: RwSignal<Option<Id>>,
    over: RwSignal<Option<(Id, bool)>>,
}

impl Dnd {
    fn start(self, id: Id) -> impl Fn(web_sys::DragEvent) + 'static {
        move |e| {
            if let Some(dt) = e.data_transfer() {
                // Firefox only starts a drag that carries data.
                let _ = dt.set_data("application/x-laklak-channel", &id.to_string());
                dt.set_effect_allowed("move");
            }
            self.dragging.set(Some(id));
        }
    }

    fn over(self, id: Id) -> impl Fn(web_sys::DragEvent) + 'static {
        move |e| {
            let s = store();
            let Some(src) = self.dragging.get_untracked().and_then(|x| s.channel(x)) else { return };
            let Some(target) = s.channel(id) else { return };
            let to_cat = target.kind == ChannelKind::Category;
            // Categories only go between categories.
            if src.id == id || (src.kind == ChannelKind::Category && !to_cat) {
                return;
            }
            e.prevent_default();
            let after = (to_cat && src.kind != ChannelKind::Category)
                || e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|el| {
                    let r = el.get_bounding_client_rect();
                    f64::from(e.client_y()) > r.top() + r.height() / 2.0
                });
            if self.over.get_untracked() != Some((id, after)) {
                self.over.set(Some((id, after)));
            }
        }
    }

    fn drop(self, id: Id) -> impl Fn(web_sys::DragEvent) + 'static {
        move |e| {
            e.prevent_default();
            let (src, over) = (self.dragging.get_untracked(), self.over.get_untracked());
            self.end();
            if let (Some(src), Some((target, after))) = (src, over) && target == id {
                move_channel(src, target, after);
            }
        }
    }

    fn end(self) {
        self.dragging.set(None);
        self.over.set(None);
    }

    fn line(self, id: Id, after: bool) -> impl Fn() -> bool + Copy + 'static {
        move || self.over.get() == Some((id, after))
    }
}

pub fn sorted_dms() -> Vec<Channel> {
    let mut v = store().dms.get();
    v.sort_by_key(|c| std::cmp::Reverse(c.last_message_id.unwrap_or(c.id)));
    v
}

#[component]
pub fn Sidebar() -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let space = Memo::new(move |_| s.nav.get().space);
    // Width: dragged at the right edge (or arrow keys on the handle), saved per device; double-click resets.
    let width = RwSignal::new(s.prefs.with_untracked(|p| p.sidebar_width).clamp(SIDEBAR_WIDTH.1, SIDEBAR_WIDTH.2));
    let save = Callback::new(move |w| {
        s.prefs.update(|p| p.sidebar_width = w);
        s.save_prefs();
    });
    view! {
        <aside class="sidebar" style:--sidebar-w=move || format!("{}px", width.get())>
            {move || match space.get() {
                Some(sp) => view! { <SpaceChannels space=sp/> }.into_any(),
                None => view! { <DmList/> }.into_any(),
            }}
        </aside>
        <ResizeHandle width=width limits=SIDEBAR_WIDTH left=false on_save=save
            label=Signal::derive(move || t_string!(i18n, sidebar.resize_label).to_string())/>
    }
}

/// The drag handle on a side panel's inner edge (`left`: the panel is to its right, so dragging left widens it).
/// Arrow keys step it, double-click resets; `on_save` gets the width when a change ends. `limits`: (default, min, max).
#[component]
pub(super) fn ResizeHandle(
    width: RwSignal<u16>,
    limits: (u16, u16, u16),
    left: bool,
    on_save: Callback<u16>,
    label: Signal<String>,
) -> impl IntoView {
    let i18n = use_i18n();
    let (default_w, min_w, max_w) = limits;
    let dir = if left { -1 } else { 1 };
    let set = move |w: i32| width.set(w.clamp(i32::from(min_w), i32::from(max_w)) as u16);
    let save = move || on_save.run(width.get_untracked());
    // (pointer x, width) when the drag started
    let drag = RwSignal::new(None::<(i32, i32)>);
    let mv = window_event_listener(leptos::ev::mousemove, move |e| {
        if let Some((x0, w0)) = drag.get_untracked() {
            set(w0 + dir * (e.client_x() - x0));
        }
    });
    let up = window_event_listener(leptos::ev::mouseup, move |_| {
        if drag.get_untracked().is_some() {
            drag.set(None);
            save();
        }
    });
    on_cleanup(move || {
        mv.remove();
        up.remove();
    });
    view! {
        <div class="sidebar-resize" class:active=move || drag.get().is_some() tabindex="0" role="separator"
            aria-orientation="vertical" aria-label=move || label.get() title=move || t_string!(i18n, sidebar.resize_tip)
            aria-valuenow=move || width.get().to_string() aria-valuemin=min_w.to_string() aria-valuemax=max_w.to_string()
            on:mousedown=move |e| {
                e.prevent_default();
                drag.set(Some((e.client_x(), i32::from(width.get_untracked()))));
            }
            on:dblclick=move |_| { width.set(default_w); save(); }
            on:keydown=move |e| {
                let step = match e.key().as_str() { "ArrowLeft" => -16, "ArrowRight" => 16, _ => return };
                e.prevent_default();
                set(i32::from(width.get_untracked()) + dir * step);
                save();
            }></div>
        // Over everything while dragging: keeps the cursor and stops videos and text from taking the mouse.
        <Show when=move || drag.get().is_some()>
            <div class="resize-cover"></div>
        </Show>
    }
}

#[component]
fn SpaceChannels(space: Id) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let name = move || s.space(space).map(|sp| sp.name).unwrap_or_default();
    let is_mod = move || s.can(Some(space), perm::MANAGE_CHANNELS);
    let all = move || ordered_channels(&s.space(space).map(|sp| sp.channels).unwrap_or_default());
    let is_fav = move |c: &Channel| !matches!(c.kind, ChannelKind::Category | ChannelKind::Thread) && s.settings.with(|st| st.favorites.contains(&c.id));
    // ponytail: no drag-to-sort for favorites; add if people ask.
    let favs = move || all().into_iter().filter(|c| is_fav(c)).collect::<Vec<_>>();
    let rows = move || all().into_iter().filter(|c| !is_fav(c)).collect::<Vec<_>>();
    let collapsed = move |cat: Id| s.settings.with(|st| st.collapsed.contains(&cat));
    let dnd = Dnd { dragging: RwSignal::new(None), over: RwSignal::new(None) };
    let draggable = move || if is_mod() { "true" } else { "false" };
    view! {
        <header class="sidebar-head clickable" on:click=move |e| {
            let el: web_sys::Element = event_target(&e);
            let r = el.get_bounding_client_rect();
            e.stop_propagation();
            s.menu.set(Some(crate::store::Menu { x: r.left() as i32 + 8, y: r.bottom() as i32 + 4, items: menu::space_menu(space), head: None }));
        }>
            <span class="ellipsis">{name}</span>
            <Icon name="chevron" size=18/>
        </header>
        <MeCard/>
        <div class="channel-list scroll" on:dragover=move |e: web_sys::DragEvent| {
            // Not over a place it can go: no drop line.
            if !e.default_prevented() && dnd.over.get_untracked().is_some() { dnd.over.set(None); }
        }>
            <Show when=move || !favs().is_empty()>
                <div class="category static favorites"><Icon name="star" size=12/><span>{move || upper(t_string!(i18n, sidebar.favorites), i18n::current())}</span></div>
            </Show>
            <For each=favs key=|c| (c.id, c.name.clone(), c.kind, c.parent_id, c.position, c.read_only, c.channel_type, c.bot_trap, c.last_message_id) let:c>
                <ChannelRow channel=c dnd=dnd draggable=draggable/>
            </For>
            <For each=rows key=|c| (c.id, c.name.clone(), c.kind, c.parent_id, c.position, c.read_only, c.channel_type, c.bot_trap, c.last_message_id) let:c>
                {
                    let id = c.id;
                    if c.kind == ChannelKind::Category {
                        let cname = c.name.clone();
                        view! {
                            <div class="category" draggable=draggable class:dragging=move || dnd.dragging.get() == Some(id)
                                class:drop-before=dnd.line(id, false) class:drop-after=dnd.line(id, true)
                                on:dragstart=dnd.start(id) on:dragend=move |_| dnd.end() on:dragover=dnd.over(id) on:drop=dnd.drop(id)
                                on:click=move |_| s.update_settings(|st| {
                                if let Some(i) = st.collapsed.iter().position(|&x| x == id) { st.collapsed.remove(i); } else { st.collapsed.push(id); }
                            }) on:contextmenu=move |e| s.open_menu(&e, menu::channel_menu(id))>
                                <span class="chev" class:closed=move || collapsed(id)><Icon name="chevron" size=12/></span>
                                <span class="ellipsis">{upper(&cname, crate::i18n::current())}</span>
                                <Show when=is_mod>
                                    <button class="icon-btn" title=move || t_string!(i18n, sidebar.create_channel) on:click=move |e| {
                                        e.stop_propagation();
                                        s.modal.set(Some(Modal::CreateChannel { space, kind: ChannelKind::Text, parent: Some(id) }));
                                    }><Icon name="plus" size=16/></button>
                                </Show>
                            </div>
                        }.into_any()
                    } else {
                        let parent = c.parent_id;
                        let hidden = move || parent.is_some_and(|p| collapsed(p))
                            && s.nav.get().channel != Some(id)
                            && !s.channel(id).is_some_and(|c| s.unread(&c) && !s.muted(id))
                            && s.voice_in(id).is_empty();
                        view! { <Show when=move || !hidden()><ChannelRow channel=c.clone() dnd=dnd draggable=draggable/></Show> }.into_any()
                    }
                }
            </For>
        </div>
    }
}

#[component]
fn ChannelRow(channel: Channel, dnd: Dnd, draggable: impl Fn() -> &'static str + Copy + Send + Sync + 'static) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let id = channel.id;
    let kind = channel.kind;
    let icon = super::icons::channel_icon(&channel);
    let active = move || s.nav.get().channel == Some(id);
    let unread = move || !s.muted(id) && s.channel(id).is_some_and(|c| s.unread(&c));
    let mentions = move || s.mentions(id);
    let muted = move || s.muted(id);
    let in_call = move || s.call.with(|c| c.channel == Some(id));
    let name = channel.name.clone();
    view! {
        <div class="channel" class:active=active class:unread=unread class:muted=muted class:voice=kind == ChannelKind::Voice class:in-call=in_call
            draggable=draggable class:dragging=move || dnd.dragging.get() == Some(id)
            class:drop-before=dnd.line(id, false) class:drop-after=dnd.line(id, true)
            on:dragstart=dnd.start(id) on:dragend=move |_| dnd.end() on:dragover=dnd.over(id) on:drop=dnd.drop(id)
            on:click=move |_| {
                if kind == ChannelKind::Voice {
                    if !in_call() { voice::join(id); }
                }
                open_channel(id);
            }
            on:contextmenu=move |e| s.open_menu(&e, menu::channel_menu(id))>
            <span class="unread-pill"></span>
            <span class="ch-icon"><Icon name=icon size=20/>{channel.bot_trap.then(|| view! { <i class="trap-mark">"!"</i> })}</span>
            <span class="ellipsis name">{name}</span>
            {move || s.is_private(id).then(|| view! { <span class="private-lock" title=move || t_string!(i18n, sidebar.private_channel)><Icon name="lock" size=12/></span> })}
            {move || (mentions() > 0).then(|| view! { <span class="badge">{mentions()}</span> })}
            // Shown on hover, on the open channel and on the one you're in (CSS), and while one has focus.
            <span class="ch-acts">
                {(kind == ChannelKind::Voice).then(|| {
                    let space = channel.space_id;
                    view! {
                        <Show when=move || space.is_some_and(|sp| s.can(Some(sp), perm::CREATE_INVITES))>
                            <button class="ch-act" title=move || t_string!(i18n, sidebar.invite_voice) on:click=move |e| {
                                e.stop_propagation();
                                if let Some(sp) = space { s.modal.set(Some(Modal::Invite(sp, Some(id)))); }
                            }><Icon name="user-plus" size=16/></button>
                        </Show>
                        <button class="ch-act" title=move || i18n::text("sidebar.open_chat", &[("channel", &s.channel(id).map(|c| c.name).unwrap_or_default())])
                            on:click=move |e| { e.stop_propagation(); open_channel(id); s.voice_chat.set(Some(id)); }><Icon name="chat" size=16/></button>
                    }
                })}
                <Show when=move || s.channel(id).is_some_and(|c| c.kind != ChannelKind::Thread) && s.can_in(id, perm::MANAGE_CHANNELS)>
                    <button class="ch-act" title=move || t_string!(i18n, sidebar.edit_channel) on:click=move |e| {
                        e.stop_propagation();
                        s.modal.set(Some(Modal::EditChannel(id)));
                    }><Icon name="gear" size=16/></button>
                </Show>
            </span>
        </div>
        {(kind == ChannelKind::Voice).then(|| view! { <VoiceMembers channel=id/> })}
        {(kind == ChannelKind::Text).then(|| view! { <ThreadRows parent=id/> })}
    }
}

/// Active threads, tucked under their channel with a little spine.
#[component]
fn ThreadRows(parent: Id) -> impl IntoView {
    let s = store();
    view! {
        <For each=move || s.threads_of(parent) key=|t| (t.id, t.name.clone()) let:t>
            {
                let id = t.id;
                let unread = move || !s.muted(id) && s.channel(id).is_some_and(|c| s.unread(&c));
                view! {
                    <div class="channel thread-row" class:active=move || s.thread.get() == Some(id) class:unread=unread
                        on:click=move |_| open_channel(id)
                        on:contextmenu=move |e| s.open_menu(&e, menu::channel_menu(id))>
                        <span class="thread-spine"></span>
                        <span class="ellipsis name">{move || s.channel(id).map(|c| c.name).unwrap_or_default()}</span>
                        {move || (s.mentions(id) > 0).then(|| view! { <span class="badge">{s.mentions(id)}</span> })}
                    </div>
                }
            }
        </For>
    }
}

#[component]
pub fn VoiceMembers(channel: Id) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    view! {
        <div class="voice-members">
            <For each=move || s.voice_in(channel) key=move |v: &VoiceState| (v.user_id, v.muted, v.deafened, v.video, v.screen, v.server_muted, s.settings.with(|st| st.local_mutes.contains(&v.user_id))) let:v>
                {
                    let u = v.user_id;
                    view! {
                        <div class="voice-member" on:click=move |e| s.open_profile(&e, u)
                            on:contextmenu=move |e| super::volume::open_user_menu(&e, u, s.nav.get_untracked().space)>
                            <Avatar user=u size=24 ring=true space=s.nav.get_untracked().space/>
                            <span class="ellipsis" class:speaking=move || s.call.with(|c| c.speaking.contains(&u))>{move || s.name(u, s.nav.get().space)}</span>
                            <super::soundboard::SoundChip user=u/>
                            // Click to watch: the badge turns into "WATCH" under the pointer.
                            {v.screen.then(|| view! {
                                <button class="live watch" title=move || t_string!(i18n, sidebar.watch_stream) on:click=move |e| { e.stop_propagation(); voice::watch(channel, u, "screen"); }>
                                    <span class="live-label">{move || upper(t_string!(i18n, sidebar.live), i18n::current())}</span><span class="watch-label">{move || upper(t_string!(i18n, sidebar.watch), i18n::current())}</span>
                                </button>
                            })}
                            {v.video.then(|| view! {
                                <button class="watch-cam" title=move || t_string!(i18n, sidebar.watch_camera) on:click=move |e| { e.stop_propagation(); voice::watch(channel, u, "cam"); }>
                                    <Icon name="video" size=14/>
                                </button>
                            })}
                            {s.settings.with(|st| st.local_mutes.contains(&u)).then(|| view! { <span class="vm-icon" title=move || t_string!(i18n, sidebar.muted_you)><Icon name="speaker-off" size=14/></span> })}
                            {v.server_muted.then(|| view! { <span class="vm-icon" title=move || t_string!(i18n, sidebar.muted_all)><Icon name="mic-off" size=14/></span> })}
                            {(v.muted && !v.deafened && !v.server_muted).then(|| view! { <span class="vm-icon"><Icon name="mic-off" size=14/></span> })}
                            {v.deafened.then(|| view! { <span class="vm-icon"><Icon name="headphones-off" size=14/></span> })}
                        </div>
                    }
                }
            </For>
        </div>
    }
}

#[component]
fn DmList() -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    view! {
        <header class="sidebar-head">
            <button class="search-like" on:click=move |_| s.modal.set(Some(Modal::QuickSwitcher))>{t!(i18n, sidebar.find_dm)}</button>
        </header>
        <MeCard/>
        <div class="channel-list scroll">
            <div class="category static">
                <span class="ellipsis">{move || upper(t_string!(i18n, sidebar.dms), i18n::current())}</span>
                <button class="icon-btn" title=move || t_string!(i18n, sidebar.new_message) on:click=move |_| s.modal.set(Some(Modal::NewDm))><Icon name="plus" size=16/></button>
            </div>
            <For each=sorted_dms key=|c| (c.id, c.recipients.len(), c.name.clone()) let:c>
                {
                    let id = c.id;
                    let partner = s.dm_partner(&c);
                    let group = c.kind == ChannelKind::GroupDm;
                    let count = c.recipients.len();
                    let unread = move || !s.muted(id) && s.channel(id).is_some_and(|c| s.unread(&c));
                    view! {
                        <div class="dm" class:active=move || s.nav.get().channel == Some(id) class:unread=unread
                            on:click=move |_| open_channel(id)
                            on:contextmenu=move |e| s.open_menu(&e, menu::channel_menu(id))>
                            {match partner {
                                Some(u) => view! { <Avatar user=u size=32 status=true/> }.into_any(),
                                None => view! { <div class="group-icon"><Icon name="members" size=18/></div> }.into_any(),
                            }}
                            <div class="dm-text">
                                <span class="ellipsis name">{move || s.channel(id).map(|c| s.channel_title(&c)).unwrap_or_default()}</span>
                                {group.then(|| view! { <span class="sub">{move || crate::util::plural(i18n::current(), "sidebar.members", count, &[])}</span> })}
                                {partner.map(|u| view! {
                                    <span class="sub ellipsis">{move || s.user(u).and_then(|u| u.custom_status).unwrap_or_default()}</span>
                                })}
                            </div>
                            {move || (s.mentions(id) > 0).then(|| view! { <span class="badge">{s.mentions(id)}</span> })}
                            {move || (!s.voice_in(id).is_empty()).then(|| view! { <span class="in-call" title=move || t_string!(i18n, sidebar.call_tip)><Icon name="phone" size=14/></span> })}
                        </div>
                    }
                }
            </For>
            <Show when=move || s.dms.with(|d| d.is_empty())>
                <div class="empty-hint">{t!(i18n, sidebar.no_dms)}</div>
            </Show>
        </div>
    }
}

thread_local! {
    /// The call you're in and when you joined it on this device, for the timer on your card. Kept outside the
    /// card so switching spaces (which redraws it) doesn't reset the clock.
    static JOINED: std::cell::Cell<(Option<Id>, laklak_proto::Millis)> = const { std::cell::Cell::new((None, 0)) };
}

fn call_time(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// You and your call in one card under the space name (or the DM search). Row 1 is you, with mic and headset
/// while you're not in a call; in a call a second row grows in with mic, headset, camera, screen and hang up,
/// popping in one after another (the motion is CSS: `.me-card` in style.css).
#[component]
fn MeCard() -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
    let me = move || s.me_id();
    let status_menu = move |e: leptos::ev::MouseEvent| {
        let items = vec![
            Some(MenuItem::new(i18n::text("shell.status_online", &[]), || set_status(Status::Online)).dot(super::status_class(Status::Online))),
            Some(MenuItem::new(i18n::text("shell.status_idle", &[]), || set_status(Status::Idle)).dot(super::status_class(Status::Idle))),
            Some(MenuItem::new(i18n::text("sidebar.status_dnd", &[]), || set_status(Status::Dnd)).dot(super::status_class(Status::Dnd))),
            Some(MenuItem::new(i18n::text("sidebar.status_invisible", &[]), || set_status(Status::Invisible)).dot(super::status_class(Status::Invisible))),
            None,
            Some(MenuItem::new(i18n::text("sidebar.edit_profile", &[]), move || s.modal.set(Some(Modal::UserSettings)))),
            Some(MenuItem::new(i18n::text("sidebar.copy_username", &[]), move || crate::util::copy_text(&s.me.get_untracked().map(|u| u.username).unwrap_or_default()))),
        ];
        s.open_menu(&e, items);
    };
    let call = Memo::new(move |_| s.call.with(|c| c.channel));
    let in_call = move || call.get().is_some();
    let connecting = move || s.call.with(|c| c.connecting);
    let muted = move || s.call.with(|c| c.muted);
    let deaf = move || s.call.with(|c| c.deafened);
    let cam = move || s.call.with(|c| c.video);
    // A memo: `s.call` changes whenever someone starts or stops talking.
    let soundboard = Memo::new(move |_| crate::soundboard::available().is_some());

    // The call timer: a tick a second while you're in a call.
    let tick = RwSignal::new(crate::util::now());
    if let Ok(h) = set_interval_with_handle(
        move || {
            if call.get_untracked().is_some() {
                tick.set(crate::util::now());
            }
        },
        std::time::Duration::from_millis(1000),
    ) {
        on_cleanup(move || h.clear());
    }
    let elapsed = move || {
        let ch = call.get();
        let started = JOINED.with(|j| {
            let (was, at) = j.get();
            if was == ch { at } else { j.set((ch, crate::util::now())); crate::util::now() }
        });
        call_time(tick.get() - started)
    };
    let room = move || call.get().and_then(|ch| s.channel(ch)).map(|c| if c.kind.is_dm() { s.channel_title(&c) } else { c.name }).unwrap_or_default();
    let room_space = move || call.get().and_then(|ch| s.channel(ch)).and_then(|c| c.space_id).and_then(|sp| s.space(sp)).map(|sp| sp.name);
    let sig = NodeRef::<leptos::html::Button>::new();
    let sig_pop = RwSignal::new(None::<String>);
    let sig_click = move |e: leptos::ev::MouseEvent| {
        e.stop_propagation();
        if sig_pop.get_untracked().is_some() {
            return sig_pop.set(None);
        }
        let Some(b) = sig.get_untracked() else { return };
        sig_pop.set(Some(crate::util::pop_at(&b, 272.0)));
    };
    // The signal button: tinted good / fair / poor; hover says the ping.
    let ping = move || voice::conn().get().map(|c| format!("{:.0}", c.rtt_ms));
    let sig_tip = move || match ping() {
        Some(ms) => i18n::text("sidebar.ping_tip", &[("ms", &ms)]),
        None => t_string!(i18n, sidebar.connection).to_string(),
    };
    let sig_label = move || {
        let state = i18n::text(match super::quality::own() {
            Some(voice::Quality::Poor) => "quality.poor",
            Some(voice::Quality::Fair) => "quality.fair",
            _ => "quality.good",
        }, &[]);
        i18n::text("sidebar.connection_label", &[("state", &state), ("ms", &ping().unwrap_or_default())])
    };
    // "Space / Channel · 1:31:57" on its own line under your name; the space name shortens first.
    let where_line = move || call.get().map(|ch| view! {
        <a class="mc-loc" class:connecting=connecting href="#" title=move || t_string!(i18n, sidebar.go_to_call)
            on:click=move |e| { e.prevent_default(); e.stop_propagation(); open_channel(ch); }>
            {move || if connecting() {
                view! { <span class="cn">{t_string!(i18n, shell.connecting)}</span> }.into_any()
            } else {
                view! {
                    {room_space().map(|sp| view! { <span class="sp">{sp}</span><span class="sl">"/"</span> })}
                    <span class="cn">{room}</span>
                    <span class="tm">{move || format!("· {}", elapsed())}</span>
                }.into_any()
            }}
        </a>
    });
    let status_line = move || s.status_text(me(), s.nav.get().space).unwrap_or_else(|| super::status_label(s.my_status.get()));
    let menu = RwSignal::new(None::<(&'static str, String)>);
    let ctx = move |kind: &'static str| move |e: leptos::ev::MouseEvent| {
        use wasm_bindgen::JsCast;
        e.prevent_default();
        if let Some(b) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
            menu.set(Some((kind, crate::util::pop_at(&b, 272.0))));
        }
    };
    let mic = move || view! {
        <button class="mc-btn has-menu" on:contextmenu=ctx("mic") class:on=move || in_call() && !muted() class:off=muted
            title=move || if muted() { t_string!(i18n, sidebar.unmute_tip) } else { t_string!(i18n, sidebar.mute_tip) } on:click=|_| voice::toggle_mute()>
            {move || view! { <Icon name=if muted() { "mic-off" } else { "mic" } size=18/> }}
        </button>
    };
    let head = move || view! {
        <button class="mc-btn has-menu" on:contextmenu=ctx("head") class:on=move || in_call() && !deaf() class:off=deaf
            title=move || if deaf() { t_string!(i18n, sidebar.undeafen_tip) } else { t_string!(i18n, sidebar.deafen_tip) } on:click=|_| voice::toggle_deafen()>
            {move || view! { <Icon name=if deaf() { "headphones-off" } else { "headphones" } size=18/> }}
        </button>
    };
    view! {
        <div class="me-card" class:calling=in_call>
            {move || menu.get().map(|(kind, style)| view! { <super::devices::DeviceMenu kind style open=menu/> })}
            {move || sig_pop.get().map(|style| view! { <super::quality::QualityPopover style open=sig_pop/> })}
            <div class="mc-row">
                <div class="mc-me" on:click=status_menu>
                    {move || view! { <Avatar user=me() size=32 status=true ring=true/> }}
                    <div class="mc-text">
                        <span class="ellipsis name">{move || s.name(me(), s.nav.get().space)}</span>
                        <Show when=move || !in_call()><span class="ellipsis sub">{status_line}</span></Show>
                    </div>
                </div>
                <span class="mc-r1" inert=in_call>{mic()}</span>
                <span class="mc-r1" inert=in_call>{head()}</span>
                <span class="mc-sigw" inert=move || !in_call()>
                    <button class=move || format!("mc-btn mc-sig {}", super::quality::class(super::quality::own())) title=sig_tip aria-label=sig_label
                        node_ref=sig on:click=sig_click><Icon name="signal" size=18/></button>
                </span>
                <button class="mc-btn" title=move || t_string!(i18n, sidebar.user_settings) on:click=move |_| s.modal.set(Some(Modal::UserSettings))><Icon name="gear" size=18/></button>
            </div>
            <div class="mc-row2" inert=move || !in_call()>
                {where_line}
                <div>
                    <span style="--i:0">{mic()}</span>
                    <span style="--i:1">{head()}</span>
                    <span style="--i:2">
                        <button class="mc-btn soft has-menu" on:contextmenu=ctx("cam") class:on=cam title=move || if cam() { t_string!(i18n, sidebar.cam_off) } else { t_string!(i18n, sidebar.cam_on) }
                            on:click=|_| voice::toggle_camera()><Icon name="video" size=18/></button>
                    </span>
                    <span style="--i:3">
                        <super::share::ShareButton class="mc-btn soft" size=18/>
                    </span>
                    {move || soundboard.get().then(|| view! { <span style="--i:4"><super::soundboard::SoundboardButton/></span> })}
                    <span style="--i:5">
                        <button class="mc-btn leave" title=move || t_string!(i18n, sidebar.leave_call) on:click=|_| voice::leave()><Icon name="hangup" size=18/></button>
                    </span>
                </div>
            </div>
            <super::presets::PresetChip/>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(id: Id, kind: ChannelKind, position: i32, parent_id: Option<Id>) -> Channel {
        Channel {
            id, space_id: Some(1), kind, name: String::new(), topic: String::new(), position, parent_id, read_only: false,
            channel_type: ChannelType::Text, slow_mode: 0, bot_trap: false, last_message_id: None, recipients: vec![], thread: None, overwrites: vec![],
        }
    }

    #[test]
    fn rules_and_announcements_lead_their_category() {
        use ChannelKind::*;
        let typed = |id, pos, t| Channel { channel_type: t, ..ch(id, Text, pos, Some(10)) };
        let v = [ch(10, Category, 0, None), ch(11, Text, 0, Some(10)), typed(12, 1, ChannelType::Announcement),
                 ch(13, Voice, 2, Some(10)), typed(14, 3, ChannelType::Rules)];
        let ids: Vec<Id> = ordered_channels(&v).iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![10, 14, 12, 11, 13]);
    }

    #[test]
    fn drops() {
        use ChannelKind::*;
        let v = [
            ch(10, Category, 0, None), ch(11, Text, 0, Some(10)), ch(12, Text, 1, Some(10)), ch(13, Voice, 2, Some(10)),
            ch(20, Category, 1, None), ch(21, Text, 0, Some(20)), ch(30, Text, 0, None), ch(31, Thread, 0, Some(11)),
        ];
        // Within a category, before / after.
        assert_eq!(plan_move(&v, 12, 11, false), Some((Some(10), vec![12, 11, 13])));
        assert_eq!(plan_move(&v, 11, 12, true), Some((Some(10), vec![12, 11, 13])));
        // Into another category: next to a channel, or onto its header (top).
        assert_eq!(plan_move(&v, 11, 21, true), Some((Some(20), vec![21, 11])));
        assert_eq!(plan_move(&v, 13, 20, true), Some((Some(20), vec![13, 21])));
        // Out of categories, next to a loose channel (the thread stays out of it).
        assert_eq!(plan_move(&v, 21, 30, false), Some((None, vec![21, 30])));
        // Categories between categories only.
        assert_eq!(plan_move(&v, 20, 10, false), Some((None, vec![20, 10])));
        assert_eq!(plan_move(&v, 20, 11, false), None);
        assert_eq!(plan_move(&v, 31, 12, false), None);
    }
}
