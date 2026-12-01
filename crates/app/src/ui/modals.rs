//! Dialogs: create/join space, invites, channels, quick switcher, shortcuts, new DM, pins,
//! image viewer, Nextcloud file browser, confirmations.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::*;

use super::icons::Icon;
use super::{Avatar, chat, settings};
use crate::i18n::{self, fold, t, text, upper, use_i18n};
use crate::store::{Modal, open_channel, store};
use crate::{api, changelog, util};

#[component]
pub fn ModalHost() -> impl IntoView {
    let s = store();
    view! {
        {move || s.modal.get().map(|m| {
            let wide = matches!(m, Modal::UserSettings | Modal::SpaceSettings(_) | Modal::ChannelPermissions(_));
            let image = matches!(m, Modal::Image(_) | Modal::Photos { .. });
            let game = matches!(m, Modal::WordGame(_));
            let body = match m {
                Modal::CreateSpace => view! { <CreateSpace/> }.into_any(),
                Modal::Invite(sp, ch) => view! { <InviteDialog space=sp channel=ch/> }.into_any(),
                Modal::CreateChannel { space, kind, parent } => view! { <CreateChannel space=space kind=kind parent=parent/> }.into_any(),
                Modal::EditChannel(id) => view! { <EditChannel id=id/> }.into_any(),
                Modal::SpaceSettings(id) => view! { <settings::SpaceSettings space=id/> }.into_any(),
                Modal::UserSettings => view! { <settings::UserSettings/> }.into_any(),
                Modal::QuickSwitcher => view! { <QuickSwitcher/> }.into_any(),
                Modal::Shortcuts => view! { <Shortcuts/> }.into_any(),
                Modal::NewDm => view! { <NewDm/> }.into_any(),
                Modal::Image(url) => view! { <ImageViewer url=url/> }.into_any(),
                Modal::Pins(c) => view! { <Pins channel=c/> }.into_any(),
                Modal::Nextcloud => view! { <NextcloudBrowser/> }.into_any(),
                Modal::CreateThread { channel, message } => view! { <CreateThreadDialog channel=channel message=message/> }.into_any(),
                Modal::Threads(c) => view! { <ThreadBrowser channel=c/> }.into_any(),
                Modal::ChannelPermissions(c) => view! { <settings::ChannelPermissions channel=c/> }.into_any(),
                Modal::SpaceProfile(sp) => view! { <SpaceProfile space=sp/> }.into_any(),
                Modal::SpacePrivacy(sp) => view! { <settings::SpacePrivacy space=sp/> }.into_any(),
                Modal::WordGame(sp) => view! { <super::word::WordGame space=sp/> }.into_any(),
                Modal::GoLive => view! { <super::call::GoLive/> }.into_any(),
                Modal::ResetPassword(u) => view! { <ResetPassword user=u/> }.into_any(),
                Modal::Report { channel, message } => view! {
                    <ReportDialog path=format!("/api/channels/{channel}/messages/{message}/report") title="modals.report.title" note="modals.report.note"/>
                }.into_any(),
                Modal::ReportPhoto { user, photo } => view! {
                    <ReportDialog path=format!("/api/users/{user}/photos/{photo}/report") title="modals.report.photo_title" note="modals.report.photo_note"/>
                }.into_any(),
                Modal::Photos { user, photos, index } => view! { <super::photos::PhotoViewer user photos index/> }.into_any(),
                Modal::Confirm { title, body, ok, action, focus_cancel } => view! { <Confirm title=title body=body ok=ok action=action focus_cancel=focus_cancel/> }.into_any(),
                Modal::WhatsNew(seen) => view! { <WhatsNew seen=seen/> }.into_any(),
                Modal::GiveBadge { space, badge, to } => view! { <super::profile::GiveBadge space badge to/> }.into_any(),
            };
            view! {
                <div class="modal-backdrop" class:image=image on:mousedown=move |_| s.modal.set(None)>
                    <div class="modal" class:wide=wide class:image=image class:game=game on:mousedown=|e| e.stop_propagation() on:click=|e| e.stop_propagation()>
                        {body}
                    </div>
                </div>
            }
        })}
    }
}

fn close() {
    store().modal.set(None);
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Once signed in: What's new if this device last saw an older version, otherwise just note this one as seen
/// (so a device's first run and "Don't show this after updates" stay silent).
pub fn whats_new_on_start() {
    let s = store();
    let seen = util::storage_get(changelog::SEEN_KEY);
    let on = s.settings.with_untracked(|x| x.whats_new);
    match seen {
        Some(seen) if changelog::should_show(Some(&seen), VERSION, on) => {
            // Another modal (invite, deep link) got there first: keep the key so it shows next start.
            if s.modal.get_untracked().is_none() {
                s.modal.set(Some(Modal::WhatsNew(seen)));
            }
        }
        _ => util::storage_set(changelog::SEEN_KEY, VERSION),
    }
}

/// What changed since `seen`: newest version open, older ones folded. Closing in any way marks this version seen.
#[component]
fn WhatsNew(seen: String) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    on_cleanup(|| util::storage_set(changelog::SEEN_KEY, VERSION));
    let releases = changelog::since(changelog::releases(i18n::current()), &seen, VERSION);
    let n = releases.len();
    view! {
        <h2><Icon name="star"/>{move || text("modals.wn.title", &[("version", VERSION)])}
            <button class="icon-btn wn-x" title=move || text("modals.wn.close", &[]) on:click=|_| close()><Icon name="x"/></button></h2>
        <p class="modal-text">{move || util::plural(i18n::current(), "modals.wn.since", n, &[("seen", &seen)])}</p>
        {releases.into_iter().enumerate().map(|(i, r)| {
            let count = r.sections.iter().map(|x| x.entries.len()).sum::<usize>();
            let iso = r.date.clone();
            view! {
                <details class="wn-release" open=i == 0>
                    <summary>
                        <b class="wn-ver">{r.version}</b>
                        <span class="muted small">{move || util::plural(i18n::current(), "modals.wn.meta", count, &[("date", &changelog::date(&iso))])}</span>
                        {(i == 0).then(|| view! { <span class="wn-new">{t!(i18n, modals.wn.new)}</span> })}
                        <Icon name="chevron" size=16/>
                    </summary>
                    {r.sections.into_iter().map(|x| view! {
                        {(!x.heading.is_empty()).then(|| view! { <div class="wn-sec">{x.heading}</div> })}
                        <ul class="wn-list">
                            {x.entries.into_iter().map(|e| view! { <li>{crate::markdown::render(&e, None)}</li> }).collect_view()}
                        </ul>
                    }).collect_view()}
                </details>
            }
        }).collect_view()}
        <div class="modal-foot">
            <label class="check wn-off">
                <input type="checkbox" prop:checked=move || !s.settings.with(|x| x.whats_new)
                    on:change=move |e| { let off = event_target_checked(&e); s.update_settings(|x| x.whats_new = !off) }/>
                {t!(i18n, modals.wn.off)}
            </label>
            <button class="btn primary" autofocus=true on:click=|_| close()>{t!(i18n, modals.wn.got_it)}</button>
        </div>
    }
}

/// Your nickname, picture, About me and status in one space, with a preview; blank keeps your main ones.
#[component]
fn SpaceProfile(space: Id) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let me = s.me_id();
    let (nick0, about0, status0, pic0) =
        s.member(space, me).map(|m| (m.nickname, m.about, m.custom_status, m.avatar)).unwrap_or_default();
    let had_pic = pic0.is_some();
    let nick = RwSignal::new(nick0.unwrap_or_default());
    let about = RwSignal::new(about0.unwrap_or_default());
    let status = RwSignal::new(status0.unwrap_or_default());
    // The space picture as it will be saved (URL), and what to send for it: a new upload's id, 0 to clear, or nothing.
    let pic = RwSignal::new(pic0);
    let pic_id = RwSignal::new(None::<Id>);
    let uploading = RwSignal::new(false); // Save waits for the picture
    let use_main = move || {
        pic.set(None);
        pic_id.set(had_pic.then_some(0));
    };
    let (name, username, main_about, main_status) = s.me.get_untracked().map(|u| (u.display_name, u.username, u.about, u.custom_status)).unwrap_or_default();
    let space_name = s.space(space).map(|sp| sp.name).unwrap_or_default();
    let first = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = first.get() {
            let _ = el.focus();
        }
    });
    let pick = move |e: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let Some(f) = input.files().and_then(|l| l.get(0)) else { return };
        uploading.set(true);
        spawn_local(async move {
            match api::upload(&f, &f.name(), None).await {
                Ok(a) => {
                    pic.set(Some(a.url));
                    pic_id.set(Some(a.id));
                }
                Err(e) => store().error(e),
            }
            uploading.set(false);
        });
    };
    // `Avatar` shows saved pictures only; this one follows the form.
    let face = move |size: u32| view! {
        <div class="avatar" style:width=format!("{size}px") style:height=format!("{size}px") style:font-size=format!("{}px", size * 2 / 5)>
            {move || match pic.get().or_else(|| s.avatar(me, None)) {
                Some(src) => view! { <img src=api::url(&src) alt="" draggable="false"/> }.into_any(),
                None => view! { <div class="initials" style:background=util::avatar_color(me)>{util::initials(&s.name(me, None))}</div> }.into_any(),
            }}
        </div>
    };
    let or = |v: String, main: &str| if v.is_empty() { main.to_string() } else { v };
    let shown_name = { let name = name.clone(); move || or(nick.get(), &name) };
    let shown_about = { let main = main_about.clone(); move || or(about.get(), &main) };
    let shown_status = { let main = main_status.clone().unwrap_or_default(); move || or(status.get(), &main) };
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = UpdateMember {
            nickname: Some(nick.get_untracked()),
            custom_status: Some(status.get_untracked()),
            about: Some(about.get_untracked()),
            avatar: pic_id.get_untracked(),
            ..Default::default()
        };
        spawn_local(async move {
            match api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}/members/{me}"), &body).await {
                Ok(()) => {
                    close();
                    store().toast(text("modals.sp.saved", &[]), false);
                }
                Err(e) => store().error(e),
            }
        });
    };
    view! {
        <h2>{let n = space_name.clone(); move || text("modals.sp.title", &[("space", &n)])}</h2>
        <p class="modal-text">{t!(i18n, modals.sp.note)}</p>
        <div class="space-profile">
            <form class="form" on:submit=save>
                <div class="space-profile-pic">
                    {face(64)}
                    <label class="btn small">{t!(i18n, modals.sp.change_avatar)}<input type="file" accept="image/*" class="hidden" on:change=pick/></label>
                    <button type="button" class="btn link small" on:click=move |_| use_main()>{t!(i18n, modals.sp.use_main_avatar)}</button>
                </div>
                <label>{t!(i18n, modals.sp.nickname)}<input maxlength="32" node_ref=first placeholder=name
                    prop:value=move || nick.get() on:input=move |e| nick.set(event_target_value(&e))/></label>
                <label>{t!(i18n, modals.sp.about)}<textarea rows="4" maxlength="190" placeholder=main_about
                    prop:value=move || about.get() on:input=move |e| about.set(event_target_value(&e))></textarea></label>
                <label>{t!(i18n, modals.sp.status)}<input maxlength="128" placeholder=main_status.unwrap_or_else(|| text("modals.sp.no_status", &[]))
                    prop:value=move || status.get() on:input=move |e| status.set(event_target_value(&e))/></label>
                <div class="modal-foot">
                    <button type="button" class="btn link" on:click=move |_| {
                        nick.set(String::new());
                        about.set(String::new());
                        status.set(String::new());
                        use_main();
                    }>{t!(i18n, modals.sp.reset)}</button>
                    <button class="btn primary" type="submit" prop:disabled=move || uploading.get()>{t!(i18n, modals.save)}</button>
                </div>
            </form>
            <div>
                <div class="profile-label">{t!(i18n, modals.sp.preview)}</div>
                <div class="profile preview">
                    <div class="profile-banner" style:background=util::avatar_color(me)></div>
                    <div class="profile-avatar">{face(80)}</div>
                    <div class="profile-body">
                        <div class="profile-name">{shown_name}</div>
                        <div class="profile-username">{move || text("modals.sp.in_space", &[("username", &username), ("space", &space_name)])}</div>
                        {move || Some(shown_status()).filter(|t| !t.is_empty()).map(|t| view! { <div class="profile-status">{t}</div> })}
                        {move || Some(shown_about()).filter(|t| !t.is_empty()).map(|t| view! {
                            <div class="profile-section">
                                <div class="profile-label">{t!(i18n, modals.sp.about)}</div>
                                <div class="profile-about">{crate::markdown::render(&t, None)}</div>
                            </div>
                        })}
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn Confirm(title: String, body: String, ok: String, action: crate::store::Action, focus_cancel: bool) -> impl IntoView {
    let i18n = use_i18n();
    // The dialog is inserted after page load, so the HTML autofocus attribute does nothing: focus on mount.
    let cancel = NodeRef::<leptos::html::Button>::new();
    let okb = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        let b = if focus_cancel { cancel.get() } else { okb.get() };
        if let Some(b) = b { let _ = b.focus(); }
    });
    view! {
        <h2>{title}</h2>
        <p class="modal-text">{body}</p>
        <div class="modal-foot">
            <button class="btn link" node_ref=cancel on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
            <button class="btn danger" node_ref=okb on:click=move |_| { close(); action(); }>{ok}</button>
        </div>
    }
}

/// A server admin gives someone a new, temporary password (theirs is lost). The server signs them out everywhere;
/// the admin passes the password on, once.
#[component]
fn ResetPassword(user: Id) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let name = s.user(user).map(|u| u.display_name).unwrap_or_default();
    let temp = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let reset = move |_| {
        busy.set(true);
        spawn_local(async move {
            match api::call::<_, TempPassword>("POST", &format!("/api/users/{user}/password"), &serde_json::json!({})).await {
                Ok(t) => temp.set(Some(t.password)),
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    let copy = move |_| {
        util::copy_text(&temp.get_untracked().unwrap_or_default());
        store().toast(text("modals.rp.copied", &[]), false);
    };
    view! {
        <h2>{move || text("modals.rp.title", &[("name", &name)])}</h2>
        <Show when=move || temp.get().is_some() fallback=move || view! {
            <p class="modal-text">{t!(i18n, modals.rp.intro)}</p>
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <div class="modal-foot">
                <button class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
                <button class="btn danger" disabled=move || busy.get() on:click=reset>{t!(i18n, modals.rp.button)}</button>
            </div>
        }>
            <p class="modal-text">{t!(i18n, modals.rp.sent)}</p>
            <div class="temp-password"><code>{move || temp.get()}</code><button class="btn" on:click=copy>{t!(i18n, modals.copy)}</button></div>
            <div class="modal-foot"><button class="btn primary" on:click=|_| close()>{t!(i18n, modals.done)}</button></div>
        </Show>
    }
}

/// Report a message or a profile photo (`path`) to the server's admins: they see it and the reason, and can remove
/// it or suspend its author. The author isn't told who reported it. `title` and `note` are locale keys.
#[component]
fn ReportDialog(path: String, title: &'static str, note: &'static str) -> impl IntoView {
    let i18n = use_i18n();
    let path = StoredValue::new(path);
    let reason = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    // `r` is an i18n key: the reason is sent in the language it was picked in.
    let pick = move |r: &'static str| reason.set(text(r, &[]));
    let send = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        busy.set(true);
        let body = ReportReq { reason: reason.get_untracked() };
        spawn_local(async move {
            match api::call::<_, ()>("POST", &path.get_value(), &body).await {
                Ok(()) => {
                    close();
                    store().toast(text("modals.report.thanks", &[]), false);
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    view! {
        <h2>{move || text(title, &[])}</h2>
        <p class="modal-text">{move || text(note, &[])}</p>
        <form class="form" on:submit=send>
            <div class="report-reasons">
                {["modals.report.spam", "modals.report.harassment", "modals.report.explicit", "modals.report.minor", "modals.report.other"].map(|r| view! {
                    <button type="button" class="btn" class:active=move || reason.get() == text(r, &[]) on:click=move |_| pick(r)>{move || text(r, &[])}</button>
                }).to_vec()}
            </div>
            <label>{t!(i18n, modals.report.what)}
                <textarea required=true maxlength="1000" rows="3" prop:value=move || reason.get() on:input=move |e| reason.set(event_target_value(&e))></textarea>
            </label>
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <div class="modal-foot">
                <button type="button" class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
                <button class="btn danger" type="submit" disabled=move || busy.get() || reason.get().trim().is_empty()>{t!(i18n, modals.report.button)}</button>
            </div>
        </form>
    }
}

/// "https://chat.example.com/invite/AbC123?channel=22" or "AbC123" → "AbC123".
fn invite_code(s: &str) -> String {
    s.trim().split('?').next().unwrap_or("").trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
}

#[component]
fn CreateSpace() -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let name = RwSignal::new(text("modals.cs.default_name", &[("name", &s.me.get_untracked().map(|u| u.display_name).unwrap_or_default())]));
    let invite = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<InvitePreview>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let create = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        busy.set(true);
        spawn_local(async move {
            match api::call::<_, Space>("POST", "/api/spaces", &CreateSpace { name: name.get_untracked().trim().to_string() }).await {
                Ok(sp) => {
                    let id = sp.id;
                    crate::store::apply(Event::SpaceCreate(sp));
                    close();
                    util::storage_set("laklak.space", &id.to_string());
                    crate::store::open_space(Some(id));
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    let look_up = move || {
        let code = invite_code(&invite.get_untracked());
        if code.is_empty() {
            return;
        }
        spawn_local(async move {
            match api::get::<InvitePreview>(&format!("/api/invites/{}", api::enc(&code))).await {
                Ok(p) => {
                    preview.set(Some(p));
                    error.set(None);
                }
                Err(e) => {
                    preview.set(None);
                    error.set(Some(e.message));
                }
            }
        });
    };
    let join = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let code = invite_code(&invite.get_untracked());
        busy.set(true);
        spawn_local(async move {
            match api::call::<_, Space>("POST", &format!("/api/invites/{}", api::enc(&code)), &serde_json::json!({})).await {
                Ok(sp) => {
                    let id = sp.id;
                    crate::store::apply(Event::SpaceCreate(sp));
                    close();
                    util::storage_set("laklak.space", &id.to_string());
                    crate::store::open_space(Some(id));
                    // An Invite to voice link: straight to that channel.
                    if let Some(ch) = util::invite_channel(&invite.get_untracked()).filter(|&ch| store().channel(ch).is_some()) {
                        open_channel(ch);
                    }
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    view! {
        <h2>{t!(i18n, modals.cs.title)}</h2>
        <p class="modal-text">{t!(i18n, modals.cs.note)}</p>
        <form class="form" on:submit=create>
            <label>{t!(i18n, modals.cs.name)}
                <input required=true maxlength="100" autofocus=true prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            </label>
            <button class="btn primary wide" type="submit" disabled=move || busy.get()>{t!(i18n, modals.create)}</button>
        </form>
        <div class="or"><span>{t!(i18n, modals.cs.or_join)}</span></div>
        <form class="form" on:submit=join>
            <label>{t!(i18n, modals.cs.invite_link)}
                <input placeholder="https://chat.example.com/invite/AbC123" prop:value=move || invite.get()
                    on:input=move |e| invite.set(event_target_value(&e)) on:blur=move |_| look_up()/>
            </label>
            {move || preview.get().map(|p| {
                let (online, members) = (p.online_count.to_string(), p.member_count as usize);
                view! {
                <div class="invite-preview">
                    <div class="space-initials big">{util::initials(&p.space_name)}</div>
                    <div><b>{p.space_name}</b><div class="muted">{move || util::plural(i18n::current(), "modals.cs.meta", members, &[("online", &online)])}</div></div>
                </div>
            }})}
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <button class="btn wide" type="submit" disabled=move || busy.get() || invite.with(|i| i.trim().is_empty())>{t!(i18n, modals.cs.join)}</button>
        </form>
    }
}

#[component]
fn InviteDialog(space: Id, channel: Option<Id>) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let expiry = RwSignal::new(7 * 86_400u64);
    let uses = RwSignal::new(0u32);
    let invite = RwSignal::new(None::<Invite>);
    let copied = RwSignal::new(false);
    let make = move || {
        let body = CreateInvite {
            max_uses: Some(uses.get_untracked()).filter(|&u| u > 0),
            expires_in_secs: Some(expiry.get_untracked()).filter(|&e| e > 0),
        };
        spawn_local(async move {
            match api::call::<_, Invite>("POST", &format!("/api/spaces/{space}/invites"), &body).await {
                Ok(i) => invite.set(Some(i)),
                Err(e) => s.error(e),
            }
        });
    };
    make();
    let link = move || {
        invite.get().map(|i| {
            let link = format!("{}/invite/{}", util::link_base(), i.code);
            match channel {
                Some(ch) => format!("{link}?channel={ch}"),
                None => link,
            }
        })
    };
    view! {
        <h2>{move || match channel.and_then(|ch| s.channel(ch)) {
            Some(c) => text("modals.inv.title_voice", &[("channel", &c.name)]),
            None => text("modals.inv.title", &[("space", &s.space(space).map(|s| s.name).unwrap_or_default())]),
        }}</h2>
        <p class="modal-text">{move || text(if channel.is_some() { "modals.inv.note_voice" } else { "modals.inv.note" }, &[])}</p>
        <div class="copy-row">
            <input readonly=true prop:value=move || link().unwrap_or_else(|| text("modals.inv.creating", &[]))/>
            <button class="btn primary" on:click=move |_| {
                if let Some(l) = link() {
                    util::copy_text(&l);
                    copied.set(true);
                    set_timeout(move || copied.set(false), std::time::Duration::from_millis(1500));
                }
            }>{move || text(if copied.get() { "modals.copied" } else { "modals.copy" }, &[])}</button>
        </div>
        <div class="row gap">
            <label class="grow">{t!(i18n, modals.inv.expires)}
                <select on:change=move |e| { expiry.set(event_target_value(&e).parse().unwrap_or(0)); make(); }>
                    {[(1800u64, "modals.inv.exp_30m"), (3600, "modals.inv.exp_1h"), (86_400, "modals.inv.exp_1d"), (604_800, "modals.inv.exp_7d"), (2_592_000, "modals.inv.exp_30d"), (0, "modals.inv.exp_never")].into_iter().map(|(v, l)| view! {
                        <option value=v.to_string() selected=v == 604_800>{move || text(l, &[])}</option>
                    }).collect_view()}
                </select>
            </label>
            <label class="grow">{t!(i18n, modals.inv.max_uses)}
                <select on:change=move |e| { uses.set(event_target_value(&e).parse().unwrap_or(0)); make(); }>
                    {[0u32, 1, 5, 10, 25, 100].into_iter().map(|v| view! {
                        <option value=v.to_string()>{move || if v == 0 { text("modals.inv.no_limit", &[]) } else { util::plural(i18n::current(), "modals.inv.uses", v as usize, &[]) }}</option>
                    }).collect_view()}
                </select>
            </label>
        </div>
    }
}

#[component]
fn CreateChannel(space: Id, kind: ChannelKind, parent: Option<Id>) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let pick = RwSignal::new((kind, ChannelType::Text));
    let name = RwSignal::new(String::new());
    let private = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let category = kind == ChannelKind::Category;
    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        // Private: hidden from @everyone; whoever makes it keeps seeing it (admins see everything anyway).
        let mut overwrites = vec![];
        if private.get_untracked() {
            overwrites.push(Overwrite { id: space, kind: OverwriteKind::Role, allow: 0, deny: perm::VIEW_CHANNEL });
            if !s.can(Some(space), perm::ADMINISTRATOR) {
                overwrites.push(Overwrite { id: s.me_id(), kind: OverwriteKind::Member, allow: perm::VIEW_CHANNEL, deny: 0 });
            }
        }
        let body = CreateChannel { name: name.get_untracked(), kind: pick.get_untracked().0, parent_id: parent, topic: String::new(), overwrites, channel_type: pick.get_untracked().1 };
        let then_permissions = private.get_untracked();
        let announcement = pick.get_untracked().1 == ChannelType::Announcement;
        spawn_local(async move {
            match api::call::<_, Channel>("POST", &format!("/api/spaces/{space}/channels"), &body).await {
                Ok(c) => {
                    let id = c.id;
                    let k = c.kind;
                    crate::store::apply(Event::ChannelCreate(c));
                    close();
                    if k == ChannelKind::Text {
                        open_channel(id);
                    }
                    // Straight on to choosing who may see it (or, for an announcement channel, who may post).
                    if then_permissions || announcement {
                        store().modal.set(Some(Modal::ChannelPermissions(id)));
                    }
                }
                Err(e) => error.set(Some(e.message)),
            }
        });
    };
    let shown = move || {
        let n = name.get();
        if pick.get().0 == ChannelKind::Text { channel_slug(&n) } else { n }
    };
    view! {
        <h2>{move || text(if category { "modals.cc.title_category" } else { "modals.cc.title_channel" }, &[])}</h2>
        {parent.and_then(|p| s.channel(p)).map(|p| view! { <p class="modal-text">{move || text("modals.cc.parent", &[("name", &p.name)])}</p> })}
        <form class="form" on:submit=submit>
            {(!category).then(|| view! {
                <div class="kind-label">{t!(i18n, modals.cc.channel_type)}</div>
                <div class="kind-pick">
                    {[
                        (ChannelKind::Text, ChannelType::Text, "hash", "modals.cc.text", "modals.cc.text_sub"),
                        (ChannelKind::Voice, ChannelType::Text, "speaker", "modals.cc.voice", "modals.cc.voice_sub"),
                        (ChannelKind::Text, ChannelType::Announcement, "megaphone", "modals.cc.announcement", "modals.cc.announcement_sub"),
                        (ChannelKind::Text, ChannelType::Rules, "book", "modals.cc.rules", "modals.cc.rules_sub"),
                    ].map(|(k, t, icon, title, sub)| view! {
                        <label class="kind" class:active=move || pick.get() == (k, t)>
                            <input type="radio" name="kind" checked=(kind, ChannelType::Text) == (k, t) on:change=move |_| pick.set((k, t))/>
                            <Icon name=icon size=24/><div><b>{move || text(title, &[])}</b><div class="muted">{move || text(sub, &[])}</div></div>
                        </label>
                    })}
                </div>
            })}
            <label>{move || text(if category { "modals.cc.name_category" } else { "modals.cc.name_channel" }, &[])}
                <input required=true maxlength="100" autofocus=true placeholder=move || text(if category { "modals.cc.ph_category" } else { "modals.cc.ph_channel" }, &[])
                    prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            </label>
            <Show when=move || pick.get().0 == ChannelKind::Text && !name.with(|n| n.is_empty())>
                <div class="muted small">{move || text("modals.cc.shown", &[("name", &shown())])}</div>
            </Show>
            <label class="check"><input type="checkbox" prop:checked=move || private.get() on:change=move |e| private.set(event_target_checked(&e))/>
                <Icon name="lock" size=16/>{move || format!(" {}", text(if category { "modals.cc.private_category" } else { "modals.cc.private_channel" }, &[]))}</label>
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <div class="modal-foot">
                <button type="button" class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
                <button type="submit" class="btn primary">{t!(i18n, modals.create)}</button>
            </div>
        </form>
    }
}

/// Slow-mode steps: seconds and the i18n key of their label.
const SLOW_KEYS: [(u32, &str); 8] = [(0, "modals.slow.off"), (5, "modals.slow.s5"), (10, "modals.slow.s10"), (30, "modals.slow.s30"), (60, "modals.slow.m1"), (300, "modals.slow.m5"), (900, "modals.slow.m15"), (3600, "modals.slow.h1")];

/// The slow-mode delay as shown, in the language shown now.
pub fn slow_label(secs: u32) -> String {
    match SLOW_KEYS.iter().find(|m| m.0 == secs) {
        Some(m) => text(m.1, &[]),
        None => text("modals.slow.other", &[("count", &secs.to_string())]),
    }
}

#[component]
fn EditChannel(id: Id) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let Some(c) = s.channel(id) else { return view! { <p>{t!(i18n, modals.ec.not_found)}</p> }.into_any() };
    let name = RwSignal::new(c.name.clone());
    let topic = RwSignal::new(c.topic.clone());
    let ctype = RwSignal::new(c.channel_type);
    let slow = RwSignal::new(c.slow_mode);
    let trap = RwSignal::new(c.bot_trap);
    let parent = RwSignal::new(c.parent_id.unwrap_or(0));
    let error = RwSignal::new(None::<String>);
    let category = c.kind == ChannelKind::Category;
    let cats: Vec<Channel> = c.space_id.and_then(|sp| s.space(sp)).map(|sp| sp.channels.into_iter().filter(|x| x.kind == ChannelKind::Category).collect()).unwrap_or_default();
    let save = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = UpdateChannel {
            name: Some(name.get_untracked()),
            topic: Some(topic.get_untracked()),
            channel_type: Some(ctype.get_untracked()).filter(|t| *t != c.channel_type),
            parent_id: (!category).then(|| parent.get_untracked()),
            position: None,
            archived: None,
            slow_mode: (slow.get_untracked() != c.slow_mode).then(|| slow.get_untracked()),
            bot_trap: (trap.get_untracked() != c.bot_trap).then(|| trap.get_untracked()),
            ..Default::default()
        };
        spawn_local(async move {
            match api::call::<_, Channel>("PATCH", &format!("/api/channels/{id}"), &body).await {
                Ok(c) => {
                    crate::store::apply(Event::ChannelUpdate(c));
                    close();
                }
                Err(e) => error.set(Some(e.message)),
            }
        });
    };
    // Swap places with the neighbour above / below, as dragging it there would.
    let move_by = move |delta: isize| {
        let s = store();
        let Some(c) = s.channel(id) else { return };
        let chans = c.space_id.and_then(|sp| s.space(sp)).map(|sp| sp.channels).unwrap_or_default();
        let group: Vec<Id> = super::sidebar::ordered_channels(&chans).into_iter()
            .filter(|x| if category { x.kind == ChannelKind::Category } else { x.kind != ChannelKind::Category && x.parent_id == c.parent_id })
            .map(|x| x.id).collect();
        let next = group.iter().position(|&x| x == id).and_then(|i| i.checked_add_signed(delta)).and_then(|i| group.get(i));
        if let Some(&target) = next {
            super::sidebar::move_channel(id, target, delta > 0);
        }
    };
    view! {
        <h2>{move || text(if category { "modals.ec.title_category" } else { "modals.ec.title_channel" }, &[])}</h2>
        <form class="form" on:submit=save>
            <label>{t!(i18n, modals.ec.name)}<input required=true maxlength="100" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/></label>
            {(!category).then(|| view! {
                <label>{t!(i18n, modals.ec.topic)}<textarea rows="3" maxlength="1024" prop:value=move || topic.get() on:input=move |e| topic.set(event_target_value(&e))></textarea></label>
                <label>{t!(i18n, modals.ec.category)}
                    <select on:change=move |e| parent.set(event_target_value(&e).parse().unwrap_or(0))>
                        <option value="0" selected=c.parent_id.is_none()>{t!(i18n, modals.ec.no_category)}</option>
                        {cats.iter().map(|cat| view! { <option value=cat.id.to_string() selected=c.parent_id == Some(cat.id)>{cat.name.clone()}</option> }).collect_view()}
                    </select>
                </label>
            })}
            {(c.kind == ChannelKind::Text && c.space_id.is_some()).then(|| view! {
                <label>{t!(i18n, modals.cc.channel_type)}
                    <select on:change=move |e| ctype.set(match event_target_value(&e).as_str() { "announcement" => ChannelType::Announcement, "rules" => ChannelType::Rules, _ => ChannelType::Text })>
                        <option value="text" selected=c.channel_type == ChannelType::Text>{t!(i18n, modals.cc.text)}</option>
                        <option value="announcement" selected=c.channel_type == ChannelType::Announcement>{t!(i18n, modals.cc.announcement)}</option>
                        <option value="rules" selected=c.channel_type == ChannelType::Rules>{t!(i18n, modals.cc.rules)}</option>
                    </select>
                </label>
            })}
            {(c.kind == ChannelKind::Text && c.space_id.is_some()).then(|| view! {
                <label>{t!(i18n, modals.ec.slow_mode)}
                    <select on:change=move |e| slow.set(event_target_value(&e).parse().unwrap_or(0))>
                        {SLOW_KEYS.iter().map(|&(n, l)| view! { <option value=n.to_string() selected=c.slow_mode == n>{move || text(l, &[])}</option> }).collect_view()}
                    </select>
                </label>
            })}
            // Arming needs Ban members (server rule); an armed trap can always be switched off.
            {(c.kind == ChannelKind::Text && c.space_id.is_some() && (c.bot_trap || s.can_in(id, perm::BAN_MEMBERS))).then(|| view! {
                <label class="switch-row">
                    <div class="grow">
                        <div class="switch-label">{t!(i18n, modals.ec.trap)}</div>
                        <div class="muted small">{t!(i18n, modals.ec.trap_sub)}</div>
                    </div>
                    <input type="checkbox" class="switch" prop:checked=move || trap.get() on:change=move |e| trap.set(event_target_checked(&e))/>
                </label>
                <Show when=move || trap.get()>
                    <div class="trap-info">
                        <div class="muted small">{t!(i18n, modals.ec.trap_what)}</div>
                        <div>{t!(i18n, modals.ec.trap_what_text)}</div>
                        <div class="muted small">{t!(i18n, modals.ec.trap_safe)}</div>
                        <div>{t!(i18n, modals.ec.trap_safe_text)}</div>
                    </div>
                </Show>
            })}
            {(c.space_id.is_some() && s.can_in(id, perm::MANAGE_ROLES)).then(|| view! {
                <button type="button" class="btn" on:click=move |_| s.modal.set(Some(Modal::ChannelPermissions(id)))>
                    <Icon name="lock" size=16/>" "{t!(i18n, modals.ec.permissions)}
                </button>
            })}
            <div class="row gap">
                <span class="muted small">{t!(i18n, modals.ec.order)}</span>
                <button type="button" class="btn small" on:click=move |_| move_by(-1)>{t!(i18n, modals.ec.up)}</button>
                <button type="button" class="btn small" on:click=move |_| move_by(1)>{t!(i18n, modals.ec.down)}</button>
            </div>
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <div class="modal-foot">
                <button type="button" class="btn danger-link" on:click=move |e| {
                    let items = super::menu::channel_menu(id);
                    if let Some(Some(del)) = items.into_iter().last() { let _ = e; (del.action)(); }
                }>{t!(i18n, modals.delete)}</button>
                <span class="spacer"></span>
                <button type="button" class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
                <button type="submit" class="btn primary">{t!(i18n, modals.save)}</button>
            </div>
        </form>
    }
    .into_any()
}

#[derive(Clone, PartialEq)]
enum Hit {
    Channel(Channel),
    User(User),
    /// A device preset: switch to it.
    Preset(crate::presets::DevicePreset),
}

#[component]
fn QuickSwitcher() -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let q = RwSignal::new(String::new());
    let sel = RwSignal::new(0usize);
    let hits = move || -> Vec<Hit> {
        let query = fold(&q.get());
        let (kind, query) = match query.chars().next() {
            Some('#') => (Some('#'), query[1..].to_string()),
            Some('@') => (Some('@'), query[1..].to_string()),
            _ => (None, query),
        };
        let mut chans: Vec<Channel> = s.spaces.with(|v| v.iter().flat_map(|sp| sp.channels.iter().filter(|c| c.kind.has_messages()).cloned()).collect());
        chans.extend(s.dms.get());
        let mut out: Vec<(i32, Hit)> = vec![];
        if kind != Some('@') {
            for c in chans {
                let title = fold(&s.channel_title(&c));
                let score = if query.is_empty() {
                    if s.unread(&c) { 2 + s.mentions(c.id) as i32 * 10 } else { 0 }
                } else if title.starts_with(&query) {
                    50
                } else if title.contains(&query) {
                    20
                } else {
                    continue;
                };
                if query.is_empty() && score == 0 {
                    continue;
                }
                out.push((score, Hit::Channel(c)));
            }
        }
        if kind != Some('#') && !query.is_empty() {
            let me = s.me_id();
            for u in s.users.with(|u| u.values().filter(|u| u.id != me).cloned().collect::<Vec<_>>()) {
                let n = fold(&u.display_name);
                let score = if u.username.starts_with(&query) || n.starts_with(&query) { 45 } else if n.contains(&query) || u.username.contains(&query) { 15 } else { continue };
                out.push((score, Hit::User(u)));
            }
        }
        if !query.is_empty() && kind.is_none() {
            for p in s.prefs.with(|v| v.presets.clone()) {
                let n = fold(&p.name);
                let score = if n.starts_with(&query) { 48 } else if n.contains(&query) || "preset".starts_with(&query) || fold(&text("presets.word", &[])).starts_with(&query) { 18 } else { continue };
                out.push((score, Hit::Preset(p)));
            }
        }
        out.sort_by_key(|(sc, _)| -sc);
        out.into_iter().take(12).map(|(_, h)| h).collect()
    };
    let go = move |h: Hit| {
        close();
        match h {
            Hit::Channel(c) => open_channel(c.id),
            Hit::User(u) => crate::store::open_dm(u.id),
            Hit::Preset(p) => crate::presets::switch(p.id),
        }
    };
    view! {
        <div class="switcher">
            <input class="switcher-input" autofocus=true placeholder=move || text("modals.qs.placeholder", &[])
                prop:value=move || q.get()
                on:input=move |e| { q.set(event_target_value(&e)); sel.set(0); }
                on:keydown=move |e| {
                    let n = hits().len().max(1);
                    match e.key().as_str() {
                        "ArrowDown" => { e.prevent_default(); sel.update(|i| *i = (*i + 1) % n); }
                        "ArrowUp" => { e.prevent_default(); sel.update(|i| *i = (*i + n - 1) % n); }
                        "Enter" => { if let Some(h) = hits().get(sel.get_untracked()).cloned() { go(h); } }
                        _ => {}
                    }
                }/>
            <div class="switcher-label">{move || upper(&text(if q.with(|q| q.is_empty()) { "modals.qs.unread" } else { "modals.qs.results" }, &[]), i18n::current())}</div>
            <div class="switcher-list">
                {move || hits().into_iter().enumerate().map(|(i, h)| {
                    let h2 = h.clone();
                    let (icon, label, sub) = match &h {
                        Hit::Channel(c) if c.kind.is_dm() => ("at", s.channel_title(c), text("modals.qs.dm", &[])),
                        Hit::Channel(c) => (match c.kind { ChannelKind::Voice => "speaker", ChannelKind::Thread => "thread", _ => "hash" }, c.name.clone(),
                            c.space_id.and_then(|sp| s.space(sp)).map(|sp| sp.name).unwrap_or_default()),
                        Hit::User(u) => ("at", u.display_name.clone(), u.username.clone()),
                        Hit::Preset(p) => ("headphones", p.name.clone(), text("modals.qs.preset", &[("summary", &crate::presets::summary(p))])),
                    };
                    let mentions = match &h { Hit::Channel(c) => s.mentions(c.id), _ => 0 };
                    view! {
                        <div class="switcher-item" class:selected=move || sel.get() == i on:mouseenter=move |_| sel.set(i)
                            on:click=move |_| go(h2.clone())>
                            {match &h {
                                Hit::User(u) => view! { <Avatar user=u.id size=20 status=true/> }.into_any(),
                                Hit::Preset(p) => view! { <span class="preset-tile" style=format!("background:{};width:20px;height:20px", p.color)><Icon name=crate::presets::icon(&p.icon) size=12/></span> }.into_any(),
                                _ => view! { <Icon name=icon size=18/> }.into_any(),
                            }}
                            <span class="ellipsis">{label}</span>
                            <span class="muted small">{sub}</span>
                            <span class="spacer"></span>
                            {(mentions > 0).then(|| view! { <span class="badge">{mentions}</span> })}
                        </div>
                    }
                }).collect_view()}
            </div>
            <div class="muted small switcher-tip">{t!(i18n, modals.qs.tip)}</div>
        </div>
    }
}

#[component]
fn Shortcuts() -> impl IntoView {
    let i18n = use_i18n();
    // Rows are `modals.sc.k{n}` (the keys) and `modals.sc.d{n}` (what they do).
    view! {
        <h2>{t!(i18n, modals.sc.title)}</h2>
        <div class="shortcuts">
            {(1..=18).map(|n| view! {
                <div class="sc-row"><kbd>{move || text(&format!("modals.sc.k{n}"), &[])}</kbd><span>{move || text(&format!("modals.sc.d{n}"), &[])}</span></div>
            }).collect_view()}
        </div>
    }
}

#[component]
fn NewDm() -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let q = RwSignal::new(String::new());
    let picked = RwSignal::new(Vec::<Id>::new());
    let people = move || {
        let me = s.me_id();
        let query = fold(&q.get());
        let mut v: Vec<User> = s.users.with(|u| u.values().filter(|u| u.id != me && (fold(&u.display_name).contains(&query) || u.username.contains(&query))).cloned().collect());
        v.sort_by_cached_key(|u| util::name_key(&u.display_name));
        v
    };
    let create = move |_| {
        let recipients = picked.get_untracked();
        if recipients.len() == 1 {
            close();
            crate::store::open_dm(recipients[0]);
            return;
        }
        spawn_local(async move {
            match api::call::<_, Channel>("POST", "/api/dms", &CreateDm { recipients }).await {
                Ok(c) => {
                    let id = c.id;
                    crate::store::apply(Event::ChannelCreate(c));
                    close();
                    open_channel(id);
                }
                Err(e) => store().error(e),
            }
        });
    };
    view! {
        <h2>{t!(i18n, modals.dm.title)}</h2>
        <p class="modal-text">{t!(i18n, modals.dm.note)}</p>
        <input class="wide-input" autofocus=true placeholder=move || text("modals.dm.placeholder", &[]) prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e))/>
        <div class="pick-list scroll">
            <For each=people key=|u| u.id let:u>
                {
                    let id = u.id;
                    view! {
                        <label class="pick">
                            <Avatar user=id size=32 status=true/>
                            <span class="grow">{u.display_name.clone()}<span class="muted small">{format!("  {}", u.username)}</span></span>
                            <input type="checkbox" prop:checked=move || picked.with(|p| p.contains(&id)) on:change=move |e| {
                                let on = event_target_checked(&e);
                                picked.update(|p| if on { if p.len() < 10 { p.push(id) } } else { p.retain(|&x| x != id) });
                            }/>
                        </label>
                    }
                }
            </For>
        </div>
        <div class="modal-foot">
            <button class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
            <button class="btn primary" disabled=move || picked.with(|p| p.is_empty()) on:click=create>
                {move || text(if picked.with(|p| p.len() > 1) { "modals.dm.group" } else { "modals.dm.message" }, &[])}
            </button>
        </div>
    }
}

#[component]
fn ImageViewer(url: String) -> impl IntoView {
    let i18n = use_i18n();
    let open = url.clone();
    view! {
        <img class="lightbox" src=url alt=""/>
        <a class="lightbox-link" href="#" on:click=move |e| { e.prevent_default(); crate::desktop::open_url(&open); }>{t!(i18n, modals.image.open)}</a>
    }
}

#[component]
fn Pins(channel: Id) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let pins = RwSignal::new(None::<Vec<Message>>);
    spawn_local(async move {
        match api::get::<Vec<Message>>(&format!("/api/channels/{channel}/pins")).await {
            Ok(v) => pins.set(Some(v)),
            Err(e) => {
                s.error(e);
                pins.set(Some(vec![]));
            }
        }
    });
    let space = s.channel(channel).and_then(|c| c.space_id);
    view! {
        <h2>{t!(i18n, modals.pins.title)}</h2>
        <div class="pins scroll">
            {move || match pins.get() {
                None => view! { <div class="spinner"></div> }.into_any(),
                Some(v) if v.is_empty() => view! { <div class="empty-hint">{t!(i18n, modals.pins.empty)}</div> }.into_any(),
                Some(v) => v.into_iter().map(|m| {
                    let id = m.id;
                    view! {
                        <div class="pin">
                            <chat::MessageItem m=m head=true space=space/>
                            <div class="pin-actions">
                                <button class="btn small" on:click=move |_| { close(); crate::store::jump_to(channel, id); }>{t!(i18n, modals.pins.jump)}</button>
                                <Show when=move || s.can_pin_in(channel)>
                                    <button class="btn small" on:click=move |_| {
                                        crate::store::set_pinned(channel, id, false);
                                        pins.update(|p| if let Some(p) = p { p.retain(|m| m.id != id) });
                                    }>{t!(i18n, modals.pins.unpin)}</button>
                                </Show>
                            </div>
                        </div>
                    }
                }).collect_view().into_any(),
            }}
        </div>
    }
}

#[component]
fn NextcloudBrowser() -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let path = RwSignal::new("/".to_string());
    let entries = RwSignal::new(None::<Result<Vec<NcFile>, String>>);
    let busy = RwSignal::new(false);
    Effect::new(move |_| {
        let p = path.get();
        entries.set(None);
        spawn_local(async move {
            let r = api::get::<Vec<NcFile>>(&format!("/api/nextcloud/files?path={}", api::enc(&p))).await;
            entries.set(Some(r.map_err(|e| e.message)));
        });
    });
    let crumbs = move || {
        let p = path.get();
        let mut acc = String::new();
        let mut v = vec![(text("modals.nc.home", &[]), "/".to_string())];
        for part in p.split('/').filter(|x| !x.is_empty()) {
            acc.push('/');
            acc.push_str(part);
            v.push((part.to_string(), acc.clone()));
        }
        v
    };
    let share = move |f: NcFile| {
        busy.set(true);
        spawn_local(async move {
            match api::call::<_, Attachment>("POST", "/api/nextcloud/share", &NcShare { path: f.path }).await {
                Ok(a) => {
                    super::composer::external().update(|v| v.push(a));
                    close();
                }
                Err(e) => s.error(e),
            }
            busy.set(false);
        });
    };
    view! {
        <h2><Icon name="cloud"/>" "{t!(i18n, modals.nc.title)}</h2>
        <div class="crumbs">
            {move || crumbs().into_iter().map(|(label, p)| view! {
                <button class="crumb" on:click=move |_| path.set(p.clone())>{label}</button><span class="sep">"/"</span>
            }).collect_view()}
        </div>
        <div class="nc-list scroll">
            {move || match entries.get() {
                None => view! { <div class="spinner"></div> }.into_any(),
                Some(Err(e)) => view! { <div class="form-error">{e}</div> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <div class="empty-hint">{t!(i18n, modals.nc.empty)}</div> }.into_any(),
                Some(Ok(mut v)) => {
                    v.sort_by_key(|f| (!f.dir, f.name.to_lowercase()));
                    v.into_iter().map(|f| {
                        let f2 = f.clone();
                        let dir = f.dir;
                        view! {
                            <div class="nc-item" on:click=move |_| if dir { path.set(f2.path.clone()) } else if !busy.get_untracked() { share(f2.clone()) }>
                                <Icon name=if dir { "folder" } else { "file" }/>
                                <span class="ellipsis grow">{f.name.clone()}</span>
                                <span class="muted small">{move || if dir { String::new() } else { util::file_size(f.size) }}</span>
                            </div>
                        }
                    }).collect_view().into_any()
                }
            }}
        </div>
        <p class="muted small">{t!(i18n, modals.nc.note)}</p>
    }
}

#[component]
fn CreateThreadDialog(channel: Id, message: Option<Id>) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let space = s.channel(channel).and_then(|c| c.space_id);
    let starter = message.and_then(|m| s.message(channel, m));
    // Suggest a name from the message, like Discord does.
    let suggested: String = starter
        .as_ref()
        .map(|m| crate::markdown::plain(&m.content, &|u| s.name(u, space)))
        .unwrap_or_default()
        .chars()
        .take(40)
        .collect();
    let name = RwSignal::new(suggested.trim().to_string());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        busy.set(true);
        let body = CreateThread { name: name.get_untracked().trim().to_string(), message_id: message };
        spawn_local(async move {
            match api::call::<_, Channel>("POST", &format!("/api/channels/{channel}/threads"), &body).await {
                Ok(t) => {
                    let id = t.id;
                    crate::store::apply(Event::ChannelCreate(t));
                    close();
                    open_channel(id);
                    util::focus(&format!("composer-{id}"));
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    view! {
        <h2><Icon name="thread"/>" "{t!(i18n, modals.th.create_title)}</h2>
        {starter.map(|m| view! {
            <div class="thread-starter"><chat::MessageItem m=m head=true space=space/></div>
        })}
        <form class="form" on:submit=submit>
            <label>{t!(i18n, modals.th.name)}
                <input required=true maxlength="100" autofocus=true placeholder=move || text("modals.th.placeholder", &[])
                    prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/>
            </label>
            {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
            <div class="modal-foot">
                <button type="button" class="btn link" on:click=|_| close()>{t!(i18n, modals.cancel)}</button>
                <button type="submit" class="btn primary" disabled=move || busy.get() || name.with(|n| n.trim().is_empty())>{t!(i18n, modals.th.create_title)}</button>
            </div>
        </form>
    }
}

#[component]
fn ThreadBrowser(channel: Id) -> impl IntoView {
    let i18n = use_i18n();
    let s = store();
    let list = RwSignal::new(None::<Vec<Channel>>);
    let show_archived = RwSignal::new(false);
    spawn_local(async move {
        match api::get::<Vec<Channel>>(&format!("/api/channels/{channel}/threads")).await {
            Ok(v) => list.set(Some(v)),
            Err(e) => {
                s.error(e);
                list.set(Some(vec![]));
            }
        }
    });
    let space = s.channel(channel).and_then(|c| c.space_id);
    let shown = move || {
        let archived = show_archived.get();
        list.get().map(|v| v.into_iter().filter(|t| t.thread.as_ref().is_some_and(|i| i.archived) == archived).collect::<Vec<_>>())
    };
    view! {
        <h2><Icon name="thread"/>{move || format!(" {}", text("modals.th.list_title", &[("name", &s.channel(channel).map(|c| c.name).unwrap_or_default())]))}</h2>
        <div class="row gap">
            <div class="tabs grow">
                <button class:active=move || !show_archived.get() on:click=move |_| show_archived.set(false)>{t!(i18n, modals.th.active)}</button>
                <button class:active=move || show_archived.get() on:click=move |_| show_archived.set(true)>{t!(i18n, modals.th.archived)}</button>
            </div>
            <button class="btn primary small" on:click=move |_| s.modal.set(Some(Modal::CreateThread { channel, message: None }))>{t!(i18n, modals.create)}</button>
        </div>
        <div class="thread-list scroll">
            {move || match shown() {
                None => view! { <div class="spinner"></div> }.into_any(),
                Some(v) if v.is_empty() => view! {
                    <div class="empty-hint">{move || text(if show_archived.get() { "modals.th.none_archived" } else { "modals.th.none_active" }, &[])}</div>
                }.into_any(),
                Some(v) => v.into_iter().map(|t| {
                    let id = t.id;
                    let info = t.thread.clone();
                    let count = info.as_ref().map(|i| i.message_count).unwrap_or(0);
                    let owner = info.as_ref().map(|i| i.owner_id).unwrap_or(0);
                    let when = t.last_message_id.unwrap_or(t.id);
                    view! {
                        <div class="thread-item" on:click=move |_| { close(); open_channel(id); }>
                            <Icon name="thread"/>
                            <div class="grow">
                                <div class="thread-name">{t.name.clone()}</div>
                                <div class="muted small">{move || util::plural(crate::i18n::current(), "plural.thread_line", count as usize, &[("name", &s.name(owner, space)), ("when", &util::timestamp(laklak_proto::id_time(when)))])}</div>
                            </div>
                        </div>
                    }
                }).collect_view().into_any(),
            }}
        </div>
    }
}
