//! Settings: your profile, appearance, notifications, voice & video, devices; and space settings.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::*;

use super::Avatar;
use super::icons::Icon;
use crate::i18n::{self, fold, t, t_string, upper, use_i18n};
use crate::store::{Keybind, Modal, store};
use crate::{api, desktop, sound, util, voice};

/// Text for a key under `settings.` (or any key), in the language shown now; reactive inside a `move ||`.
fn tx(key: &str) -> String {
    i18n::text(key, &[])
}

/// A label for `switch`: a fixed string, or a closure so it follows a language switch.
pub(super) trait Txt {
    fn txt(&self) -> String;
}

impl Txt for &'static str {
    fn txt(&self) -> String {
        (*self).to_string()
    }
}

impl<F: Fn() -> String> Txt for F {
    fn txt(&self) -> String {
        self()
    }
}

/// The apps' privacy policy (Google Play wants it reachable from inside the app).
const PRIVACY_URL: &str = "https://circuit-biscuit.com/privacy/laklak/";

thread_local! {
    /// The tab the settings open on next.
    static START_TAB: std::cell::Cell<&'static str> = const { std::cell::Cell::new("account") };
    /// The tab the next Space settings open on (if you may see it).
    static SPACE_TAB: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Open the user settings on a tab.
pub fn open_at(tab: &'static str) {
    START_TAB.set(tab);
    store().modal.set(Some(Modal::UserSettings));
}

/// Open a Space's settings on a tab.
pub fn open_space_at(space: Id, tab: &'static str) {
    SPACE_TAB.set(Some(tab));
    store().modal.set(Some(Modal::SpaceSettings(space)));
}

#[component]
pub fn UserSettings() -> impl IntoView {
    let tab = RwSignal::new(START_TAB.replace("account"));
    let item = move |id: &'static str, label: &'static str| view! {
        <button class:active=move || tab.get() == id on:click=move |_| tab.set(id)>{move || tx(label)}</button>
    };
    view! {
        <div class="settings">
            <nav class="settings-nav">
                <div class="settings-group">{move || upper(&tx("settings.nav.user"), i18n::current())}</div>
                {item("account", "settings.nav.account")}
                {item("profile", "settings.nav.profile")}
                {item("privacy", "settings.nav.privacy")}
                {item("devices", "settings.nav.devices")}
                <Show when=move || store().me.with(|m| m.as_ref().is_some_and(|m| m.admin))
                    && store().info.with(|i| i.as_ref().is_some_and(|i| i.moderation))>
                    <button class:active=move || tab.get() == "reports" on:click=move |_| tab.set("reports")>
                        {move || tx("settings.nav.reports")}
                        {move || (store().open_reports.get() > 0).then(|| view! { <span class="badge">{store().open_reports.get()}</span> })}
                    </button>
                </Show>
                <div class="settings-sep"></div>
                <div class="settings-group">{move || upper(&tx("settings.nav.app"), i18n::current())}</div>
                {item("appearance", "settings.nav.appearance")}
                {item("accessibility", "settings.nav.accessibility")}
                {item("notifications", "settings.nav.notifications")}
                {item("voice", "settings.nav.voice")}
                {desktop::is_desktop().then(|| item("overlay", "settings.nav.overlay"))}
                {item("keybinds", "settings.nav.keybinds")}
                {desktop::is_desktop().then(|| item("system", "settings.nav.system"))}
                <button on:click=|_| store().modal.set(Some(Modal::Shortcuts))>{move || tx("settings.nav.shortcuts")}</button>
                <button class:active=move || tab.get() == "language" on:click=move |_| tab.set("language")>{t!(use_i18n(), lang.title)}</button>
                {item("whats_new", "settings.nav.whats_new")}
                <div class="settings-sep"></div>
                <button class="danger" on:click=|_| crate::store::sign_out()><Icon name="logout" size=16/>" "{move || tx("settings.nav.sign_out")}</button>
                <button class="settings-version" on:click=move |_| tab.set("whats_new")>{format!("Laklak {}", env!("CARGO_PKG_VERSION"))}</button>
            </nav>
            <section class="settings-body scroll">
                <button class="settings-close icon-btn" title=move || tx("settings.close") on:click=|_| store().modal.set(None)><Icon name="x"/></button>
                {move || match tab.get() {
                    "profile" => view! { <ProfileTab/> }.into_any(),
                    "privacy" => view! { <PrivacyTab/> }.into_any(),
                    "appearance" => view! { <AppearanceTab/> }.into_any(),
                    "accessibility" => view! { <AccessibilityTab/> }.into_any(),
                    "notifications" => view! { <NotificationsTab/> }.into_any(),
                    "voice" => view! { <VoiceTab/> }.into_any(),
                    "overlay" => view! { <super::overlay::OverlayTab/> }.into_any(),
                    "keybinds" => view! { <KeybindsTab/> }.into_any(),
                    "system" => view! { <SystemTab/> }.into_any(),
                    "devices" => view! { <DevicesTab/> }.into_any(),
                    "reports" => view! { <ReportsTab/> }.into_any(),
                    "language" => view! { <LanguageTab/> }.into_any(),
                    "whats_new" => view! { <WhatsNewTab/> }.into_any(),
                    _ => view! { <AccountTab/> }.into_any(),
                }}
            </section>
        </div>
    }
}

/// A language's own name: the same in every interface language.
pub(super) fn own_name(code: &str) -> &'static str {
    match code {
        "tr" => "Türkçe",
        "de" => "Deutsch",
        _ => "English",
    }
}

/// Which language Laklak shows: this device's, or one of ours. Each card shows the language's own name and, under it, its name in the current language.
#[component]
fn LanguageTab() -> impl IntoView {
    let i18n = use_i18n();
    let st = store().settings;
    view! {
        <h2>{t!(i18n, lang.title)}</h2>
        <div class="muted small lang-note">{t!(i18n, lang.note)}</div>
        <div class="lang-list" role="radiogroup" aria-label=move || t_string!(i18n, lang.title)>
            {["", "tr", "en", "de"].into_iter().map(|code| view! {
                <button type="button" role="radio" class="lang-opt"
                    class:on=move || st.with(|x| x.lang == code)
                    aria-checked=move || st.with(|x| x.lang == code).to_string()
                    on:click=move |_| i18n::pick(code)>
                    <span class="lang-radio"><i></i></span>
                    <span class="lang-text">
                        <b>
                            {move || if code.is_empty() { t_string!(i18n, lang.device) } else { own_name(code) }}
                            {(code == "de").then(|| view! { <span class="lang-beta">{t!(i18n, lang.beta)}</span> })}
                        </b>
                        <span>{move || match code {
                            "" => i18n::text("lang.current", &[("name", own_name(i18n::device_lang()))]),
                            "tr" => t_string!(i18n, lang.in_tr).to_string(),
                            "en" => t_string!(i18n, lang.in_en).to_string(),
                            _ => t_string!(i18n, lang.in_de).to_string(),
                        }}</span>
                    </span>
                </button>
            }).collect_view()}
        </div>
        <div class="lang-preview">
            <div class="lang-preview-title">{t!(i18n, lang.preview.title)}</div>
            <div class="lang-preview-msg">
                <i class="lang-preview-av">"G"</i>
                <div>
                    <div><b>"Grace"</b><span class="msg-time">{move || i18n::text("date.today_at", &[("time", "14:03")])}</span></div>
                    <div>{t!(i18n, lang.preview.up)}<span class="muted small">{move || format!(" · {}", util::fmt_size(i18n::current(), 1536))}</span></div>
                </div>
            </div>
            <div class="day-divider"><span>{move || util::fmt_day(i18n::current(), 20, 10, 2026)}</span></div>
            <div class="muted small">{move || i18n::text("lang.preview.caps", &[("sample", &upper(&i18n::text("lang.preview.sample", &[]), i18n::current()))])}</div>
        </div>
    }
}

/// The on/off switch for the popup, and the classic changelog: one lead phrase per change, click for the rest.
#[component]
fn WhatsNewTab() -> impl IntoView {
    use crate::{changelog, markdown};
    let s = store();
    let st = s.settings;
    view! {
        <h2>{move || tx("settings.nav.whats_new")}</h2>
        {switch(|| tx("settings.wn.show"), || tx("settings.wn.show_hint"),
            move || st.with(|x| x.whats_new), move |on| s.update_settings(|x| x.whats_new = on))}
        <h3>{move || tx("settings.wn.changelog")}</h3>
        <div class="muted small">{move || tx("settings.wn.click")}</div>
        {changelog::releases(i18n::current()).into_iter().map(|r| view! {
            <div class="wn-head">
                <b class="wn-ver">{r.version.clone()}</b>
                <span class="muted small">{format!("· {}", changelog::date(&r.date))}</span>
                {(r.version == env!("CARGO_PKG_VERSION")).then(|| view! { <span class="wn-new">{move || tx("settings.wn.current")}</span> })}
            </div>
            {r.sections.into_iter().map(|x| view! {
                {(!x.heading.is_empty()).then(|| view! { <div class="wn-sec">{x.heading}</div> })}
                {x.entries.into_iter().map(|e| view! {
                    <details class="wn-line">
                        <summary><Icon name="chevron" size=14/>{changelog::lead(&e).to_string()}</summary>
                        {markdown::render(&e, None)}
                    </details>
                }).collect_view()}
            }).collect_view()}
        }).collect_view()}
    }
}

#[component]
fn AccountTab() -> impl IntoView {
    let s = store();
    let old = RwSignal::new(String::new());
    let new = RwSignal::new(String::new());
    let msg = RwSignal::new(None::<(bool, String)>);
    let (show_old, show_new, show_del) = (RwSignal::new(false), RwSignal::new(false), RwSignal::new(false));
    // E-mail for password resets.
    let email_in = RwSignal::new(s.email.get_untracked().unwrap_or_default());
    let email_pw = RwSignal::new(String::new());
    let show_epw = RwSignal::new(false);
    let email_msg = RwSignal::new(None::<(bool, String)>);
    // Servers with open sign-up confirm a new address with an e-mailed code.
    let email_code = RwSignal::new(None::<String>);
    let save_email = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = SetEmail {
            email: email_in.get_untracked(),
            password: email_pw.get_untracked(),
            code: email_code.get_untracked().filter(|c| !c.trim().is_empty()),
        };
        spawn_local(async move {
            match api::call::<_, ()>("PUT", "/api/me/email", &body).await {
                Err(e) if e.code.as_deref() == Some("email_code_sent") => {
                    email_code.set(Some(String::new()));
                    email_msg.set(Some((true, format!("{}.", e.message))));
                }
                Ok(()) => {
                    email_code.set(None);
                    let saved = email_key(&body.email);
                    email_msg.set(Some((true, if saved.is_some() { tx("settings.common.saved") } else { tx("settings.account.email_removed") })));
                    email_in.set(saved.clone().unwrap_or_default());
                    store().email.set(saved);
                    email_pw.set(String::new());
                }
                Err(e) => email_msg.set(Some((false, e.message))),
            }
        });
    };
    let change = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = ChangePassword { old_password: old.get_untracked(), new_password: new.get_untracked() };
        spawn_local(async move {
            match api::call::<_, ()>("PUT", "/api/me/password", &body).await {
                Ok(()) => {
                    msg.set(Some((true, tx("settings.account.pw_changed"))));
                    old.set(String::new());
                    new.set(String::new());
                }
                Err(e) => msg.set(Some((false, e.message))),
            }
        });
    };
    let deleting = RwSignal::new(false);
    let del_pw = RwSignal::new(String::new());
    let del_err = RwSignal::new(None::<String>);
    let pw_input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = pw_input.get() {
            let _ = el.focus();
        }
    });
    let delete =move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        // Nextcloud sessions have no password here: clicking the button is the confirmation.
        let body = DeleteAccount { password: (!s.nextcloud_session.get_untracked()).then(|| del_pw.get_untracked()), confirm: true };
        spawn_local(async move {
            match api::call::<_, ()>("DELETE", "/api/me", &body).await {
                Ok(()) => {
                    store().modal.set(None);
                    crate::store::session_expired();
                }
                Err(e) => del_err.set(Some(e.message)),
            }
        });
    };
    view! {
        <h2>{move || tx("settings.nav.account")}</h2>
        <div class="account-card">
            {move || view! { <Avatar user=s.me_id() size=72 status=true/> }}
            <div>
                <div class="big-name">{move || s.me.get().map(|u| u.display_name).unwrap_or_default()}</div>
                <div class="muted">{move || s.me.get().map(|u| u.username).unwrap_or_default()}</div>
                <Show when=move || s.nextcloud_session.get()>
                    <div class="muted small"><Icon name="cloud" size=14/>" "{move || tx("settings.account.nextcloud")}</div>
                </Show>
            </div>
        </div>
        <Show when=move || !s.nextcloud_session.get() fallback=|| view! {
            <p class="muted">{move || tx("settings.account.nextcloud_pw")}</p>
        }>
            <h3>{move || tx("settings.account.change_pw")}</h3>
            <form class="form narrow" on:submit=change>
                <label>{move || tx("settings.common.current_password")}<div class="pw"><input type=super::pw_type(show_old) required=true autocomplete="current-password" prop:value=move || old.get() on:input=move |e| old.set(event_target_value(&e))/><super::Reveal shown=show_old/></div></label>
                <label>{move || tx("settings.account.new_password")}<div class="pw"><input type=super::pw_type(show_new) required=true minlength="8" autocomplete="new-password" prop:value=move || new.get() on:input=move |e| new.set(event_target_value(&e))/><super::Reveal shown=show_new/></div></label>
                {move || msg.get().map(|(ok, m)| view! { <div class=if ok { "form-ok" } else { "form-error" }>{m}</div> })}
                <button class="btn primary" type="submit">{move || tx("settings.account.change_pw")}</button>
            </form>
            <Show when=move || s.info.with(|i| i.as_ref().is_some_and(|i| i.email_reset))>
                <h3>{move || tx("settings.common.email")}</h3>
                <p class="muted small">{move || match s.email.get() {
                    Some(e) => i18n::text("settings.account.email_set", &[("email", &e)]),
                    None => tx("settings.account.email_none"),
                }}</p>
                <form class="form narrow" on:submit=save_email>
                    <label>{move || tx("settings.common.email")}<input type="email" maxlength="254" autocomplete="email" placeholder="you@example.com" prop:value=move || email_in.get() on:input=move |e| { email_in.set(event_target_value(&e)); email_code.set(None); }/></label>
                    <label>{move || tx("settings.common.current_password")}<div class="pw"><input type=super::pw_type(show_epw) required=true autocomplete="current-password" prop:value=move || email_pw.get() on:input=move |e| email_pw.set(event_target_value(&e))/><super::Reveal shown=show_epw/></div></label>
                    {move || email_code.get().is_some().then(|| view! {
                        <label><span>{move || tx("settings.account.code_label")}" "<span class="muted">{move || tx("settings.account.code_hint")}</span></span>
                            <input autocomplete="one-time-code" autocapitalize="characters" spellcheck="false" placeholder="XXXX-XXXX"
                                prop:value=move || email_code.get().unwrap_or_default() on:input=move |e| email_code.set(Some(event_target_value(&e)))/>
                        </label>
                    })}
                    {move || email_msg.get().map(|(ok, m)| view! { <div class=if ok { "form-ok" } else { "form-error" }>{m}</div> })}
                    <button class="btn primary" type="submit">{move || if email_in.get().trim().is_empty() && s.email.get().is_some() { tx("settings.account.email_remove") } else { tx("settings.account.email_save") }}</button>
                </form>
            </Show>
            <Show when=move || s.info.with(|i| i.as_ref().is_some_and(|i| i.totp))>
                <TwoFactor/>
            </Show>
        </Show>
        <h3>{move || tx("settings.account.server")}</h3>
        <p class="muted">{move || {
            let base = api::server();
            let host = if base.is_empty() { util::window().location().host().unwrap_or_default() } else { base };
            i18n::text("settings.account.connected", &[("name", &s.info.get().map(|i| i.name).unwrap_or_default()), ("host", &host)])
        }}</p>
        <h3>{move || tx("settings.account.delete")}</h3>
        <p class="muted">{move || tx("settings.account.delete_hint")}</p>
        <button class="btn danger" on:click=move |_| { del_pw.set(String::new()); del_err.set(None); deleting.set(true); }>{move || tx("settings.account.delete")}</button>
        <p class="muted small">
            <a href=PRIVACY_URL on:click=|e| { e.prevent_default(); desktop::open_url(PRIVACY_URL); }>{move || tx("settings.account.privacy_policy")}</a>
        </p>
        <Show when=move || deleting.get()>
            // Inside the settings modal, which stops mousedown, so clicking outside closes only this one.
            <div class="modal-backdrop" on:mousedown=move |_| deleting.set(false)>
                <div class="modal" on:mousedown=|e| e.stop_propagation()>
                    <h2>{move || tx("settings.account.delete")}</h2>
                    <p class="modal-text">{move || tx("settings.account.delete_body")}</p>
                    <form class="form" on:submit=delete>
                        <Show when=move || !s.nextcloud_session.get()>
                            <label>{move || tx("settings.common.password")}<div class="pw"><input type=super::pw_type(show_del) required=true node_ref=pw_input autocomplete="current-password"
                                prop:value=move || del_pw.get() on:input=move |e| del_pw.set(event_target_value(&e))/><super::Reveal shown=show_del/></div></label>
                        </Show>
                        {move || del_err.get().map(|m| view! { <div class="form-error">{m}</div> })}
                        <div class="modal-foot">
                            <button type="button" class="btn link" on:click=move |_| deleting.set(false)>{move || tx("settings.common.cancel")}</button>
                            <button class="btn danger" type="submit">{move || tx("settings.account.delete")}</button>
                        </div>
                    </form>
                </div>
            </div>
        </Show>
    }
}

/// Server admins: reported messages (a copy as reported, the reason, who and when), with dismiss, delete the
/// message, or suspend its author; and the suspended accounts, to lift.
#[component]
fn ReportsTab() -> impl IntoView {
    let list = RwSignal::new(None::<ReportList>);
    let error = RwSignal::new(None::<String>);
    let load = move || {
        spawn_local(async move {
            match api::get::<ReportList>("/api/reports").await {
                Ok(l) => list.set(Some(l)),
                Err(e) => error.set(Some(e.message)),
            }
        });
    };
    load();
    // A report comes in or is resolved elsewhere: show it.
    Effect::new(move |prev: Option<u32>| {
        let n = store().open_reports.get();
        if prev.is_some_and(|p| p != n) {
            load();
        }
        n
    });
    let act = move |path: String, body: serde_json::Value| {
        spawn_local(async move {
            let r: Result<(), api::Error> = if path.contains("/suspended") {
                api::call("PUT", &path, &body).await
            } else {
                api::call("POST", &path, &body).await
            };
            match r {
                Ok(()) => load(),
                Err(e) => store().toast(e.message, true),
            }
        });
    };
    let name = move |id: Option<Id>| {
        let l = list.get_untracked();
        id.and_then(|id| l.and_then(|l| l.users.into_iter().find(|u| u.id == id)))
            .map(|u| format!("{} (@{})", u.display_name, u.username))
            .unwrap_or_else(|| tx("settings.reports.someone"))
    };
    view! {
        <h2>{move || tx("settings.nav.reports")}</h2>
        <p class="muted">{move || tx("settings.reports.hint")}</p>
        {move || error.get().map(|e| view! { <div class="form-error">{e}</div> })}
        {move || list.get().map(|l| {
            let (open, done): (Vec<Report>, Vec<Report>) = l.reports.into_iter().partition(|r| r.resolved_at.is_none());
            view! {
                {(open.is_empty()).then(|| view! { <p class="muted">{move || tx("settings.reports.none")}</p> })}
                {open.into_iter().map(|r| {
                    let id = r.id;
                    let author = r.author_id;
                    let delete_key = if r.photo { "settings.reports.remove_photo" } else { "settings.reports.delete_message" };
                    let item = if r.photo {
                        let pic = match r.photo_url.clone() {
                            Some(u) => view! { <img class="report-photo" src=api::url(&u) alt=""/> }.into_any(),
                            None => view! { <div class="muted">{move || tx("settings.reports.photo_gone")}</div> }.into_any(),
                        };
                        view! { <div class="muted small">{move || tx("settings.reports.photo")}</div>{pic} }.into_any()
                    } else {
                        view! { <blockquote class="report-content">{r.content.clone()}</blockquote> }.into_any()
                    };
                    view! {
                        <div class="report-card">
                            <div class="muted small">{move || i18n::text("settings.reports.line", &[("reporter", &name(r.reporter_id)), ("author", &name(author)), ("time", &util::long_time(r.created_at))])}</div>
                            {item}
                            <div><b>{move || tx("settings.reports.reason")}" "</b>{r.reason.clone()}</div>
                            <div class="row">
                                <button class="btn" on:click=move |_| act(format!("/api/reports/{id}/resolve"), serde_json::json!({"action": "dismiss"}))>{move || tx("settings.reports.dismiss")}</button>
                                {r.message_exists.then(|| view! {
                                    <button class="btn" on:click=move |_| act(format!("/api/reports/{id}/resolve"), serde_json::json!({"action": "delete"}))>{move || tx(delete_key)}</button>
                                })}
                                {author.map(|_| view! {
                                    <button class="btn danger" on:click=move |_| act(format!("/api/reports/{id}/resolve"), serde_json::json!({"action": "suspend"}))>{move || tx("settings.reports.suspend")}</button>
                                })}
                            </div>
                        </div>
                    }
                }).collect_view()}
                {(!l.suspended.is_empty()).then(|| view! {
                    <h3>{move || tx("settings.reports.suspended")}</h3>
                    {l.suspended.iter().map(|u| {
                        let uid = u.id;
                        view! {
                            <div class="blocked-row">
                                <span>{format!("{} (@{})", u.display_name, u.username)}</span>
                                <button class="btn small" on:click=move |_| act(format!("/api/users/{uid}/suspended"), serde_json::json!({"suspended": false}))>{move || tx("settings.reports.lift")}</button>
                            </div>
                        }
                    }).collect_view()}
                })}
                {(!done.is_empty()).then(|| view! {
                    <h3>{move || tx("settings.reports.resolved")}</h3>
                    {done.into_iter().map(|r| view! {
                        <div class="report-done muted small">
                            {let r = r.clone(); move || i18n::text(if r.photo { "settings.reports.done_photo" } else { "settings.reports.done_line" }, &[("time", &util::long_time(r.resolved_at.unwrap_or_default())), ("resolution", &resolution_label(r.resolution.as_deref().unwrap_or_default())), ("content", &r.content.chars().take(80).collect::<String>()), ("author", &name(r.author_id))])}
                        </div>
                    }).collect_view()}
                })}
            }
        })}
    }
}

/// Two-factor sign-in: set up with a QR code (or the key typed in), confirmed with a code, recovery codes shown once;
/// turning it off takes a code too.
#[component]
fn TwoFactor() -> impl IntoView {
    let s = store();
    let setup = RwSignal::new(None::<TotpSetup>);
    let recovery = RwSignal::new(None::<Vec<String>>);
    let code = RwSignal::new(String::new());
    let msg = RwSignal::new(None::<(bool, String)>);
    let start = move |_| {
        msg.set(None);
        spawn_local(async move {
            match api::call::<_, TotpSetup>("POST", "/api/me/2fa/setup", &()).await {
                Ok(x) => {
                    code.set(String::new());
                    setup.set(Some(x));
                }
                Err(e) => msg.set(Some((false, e.message))),
            }
        });
    };
    let turn_on = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = TotpCode { code: code.get_untracked() };
        spawn_local(async move {
            match api::call::<_, TotpEnabled>("POST", "/api/me/2fa/enable", &body).await {
                Ok(on) => {
                    setup.set(None);
                    recovery.set(Some(on.recovery_codes));
                    store().totp.set(true);
                    msg.set(None);
                }
                Err(e) => msg.set(Some((false, e.message))),
            }
        });
    };
    let turn_off = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let body = TotpCode { code: code.get_untracked() };
        spawn_local(async move {
            match api::call::<_, ()>("POST", "/api/me/2fa/disable", &body).await {
                Ok(()) => {
                    store().totp.set(false);
                    code.set(String::new());
                    msg.set(Some((true, tx("settings.tf.is_off"))));
                }
                Err(e) => msg.set(Some((false, e.message))),
            }
        });
    };
    let code_input = move || view! {
        <label>{move || tx("settings.tf.code")}
            <input required=true autocomplete="one-time-code" autocapitalize="none" spellcheck="false" maxlength="20" placeholder="123 456"
                prop:value=move || code.get() on:input=move |e| code.set(event_target_value(&e))/>
        </label>
    };
    view! {
        <h3>{move || tx("settings.tf.title")}</h3>
        {move || match (recovery.get(), s.totp.get(), setup.get()) {
            (Some(list), _, _) => {
                let text = list.join("\n");
                let copy = text.clone();
                view! {
                    <p class="muted small">{move || tx("settings.tf.recovery")}</p>
                    <pre class="recovery-codes">{text}</pre>
                    <div class="row">
                        <button class="btn" on:click=move |_| util::copy_text(&copy)>{move || tx("settings.tf.copy")}</button>
                        <button class="btn primary" on:click=move |_| recovery.set(None)>{move || tx("settings.common.done")}</button>
                    </div>
                }.into_any()
            }
            (None, true, _) => view! {
                <p class="muted small">{move || tx("settings.tf.on_hint")}</p>
                <form class="form narrow" on:submit=turn_off>
                    {code_input}
                    <button class="btn danger" type="submit">{move || tx("settings.tf.turn_off")}</button>
                </form>
            }.into_any(),
            (None, false, Some(x)) => {
                let key = x.secret.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ");
                view! {
                    <p class="muted small">{move || tx("settings.tf.scan")}</p>
                    <div class="totp-setup">
                        <div class="totp-qr" inner_html=x.qr_svg.clone()></div>
                        <div>
                            <div class="muted small">{move || tx("settings.tf.key")}</div>
                            <code class="totp-key">{key}</code>
                            <div class="small"><a href=x.uri.clone()>{move || tx("settings.tf.open_app")}</a></div>
                        </div>
                    </div>
                    <form class="form narrow" on:submit=turn_on>
                        {code_input}
                        <div class="row">
                            <button class="btn primary" type="submit">{move || tx("settings.tf.turn_on")}</button>
                            <button type="button" class="btn link" on:click=move |_| setup.set(None)>{move || tx("settings.common.cancel")}</button>
                        </div>
                    </form>
                }.into_any()
            }
            (None, false, None) => view! {
                <p class="muted small">{move || tx("settings.tf.off_hint")}</p>
                <button class="btn" on:click=start>{move || tx("settings.tf.set_up")}</button>
            }.into_any(),
        }}
        {move || msg.get().map(|(ok, m)| view! { <div class=if ok { "form-ok" } else { "form-error" }>{m}</div> })}
    }
}

#[component]
fn PrivacyTab() -> impl IntoView {
    let s = store();
    let st = s.settings;
    let seg = move |options: [(&'static str, &'static str); 2], get: fn(&crate::store::Settings) -> &String, set: fn(&mut crate::store::Settings, &'static str)| view! {
        <div class="seg">
            {options.into_iter().map(|(id, label)| view! {
                <button class:active=move || st.with(|x| get(x) == id) on:click=move |_| s.update_settings(|x| set(x, id))>{move || tx(label)}</button>
            }).collect_view()}
        </div>
    };
    view! {
        <h2>{move || tx("settings.nav.privacy")}</h2>
        <h3>{move || tx("settings.privacy.who_message")}</h3>
        <p class="muted small">{move || tx("settings.privacy.who_message_hint")}</p>
        {seg([("spaces", "settings.privacy.people_in_spaces"), ("nobody", "settings.privacy.nobody")], |x| &x.dm_from, |x, v| x.dm_from = v.into())}
        <h3>{move || tx("settings.privacy.who_call")}</h3>
        {seg([("same", "settings.privacy.same"), ("nobody", "settings.privacy.nobody")], |x| &x.calls_from, |x, v| x.calls_from = v.into())}
        <label class="switch-row">
            <div class="grow">
                <div class="switch-label">{move || tx("settings.privacy.typing")}</div>
                <div class="muted small">{move || i18n::text("settings.privacy.typing_hint", &[("name", &s.me.with(|m| m.as_ref().map(|m| m.display_name.clone()).unwrap_or_default()))])}</div>
            </div>
            <input type="checkbox" class="switch" prop:checked=move || st.with(|x| x.typing)
                on:change=move |e| { let on = event_target_checked(&e); s.update_settings(|x| x.typing = on) }/>
        </label>
        <h3>{move || tx("settings.privacy.blocked")}" "<span class="muted">{move || util::plural(i18n::current(), "settings.privacy.people", s.blocked.with(|b| b.len()), &[])}</span></h3>
        <p class="muted small">{move || tx("settings.privacy.blocked_hint")}</p>
        <div class="blocked-list">
            {move || s.blocked.get().into_iter().map(|u| view! {
                <div class="blocked-row">
                    <Avatar user=u size=28/>
                    <span>{move || s.name(u, None)}</span>
                    <button class="btn small" on:click=move |_| crate::store::set_blocked(u, false)>{move || tx("settings.privacy.unblock")}</button>
                </div>
            }).collect_view()}
        </div>
    }
}

/// Allow DMs and calls from one space's members (right-click a space).
#[component]
pub fn SpacePrivacy(space: Id) -> impl IntoView {
    let s = store();
    view! {
        <h2>{move || i18n::text("settings.privacy.in_space", &[("name", &s.space(space).map(|sp| sp.name).unwrap_or_default())])}</h2>
        {switch(|| tx("settings.privacy.allow_space"), || tx("settings.privacy.allow_space_hint"),
            move || s.settings.with(|x| !x.dm_blocked_spaces.contains(&space)),
            move |on| s.update_settings(|x| {
                x.dm_blocked_spaces.retain(|&id| id != space);
                if !on {
                    x.dm_blocked_spaces.push(space);
                }
            }))}
        <div class="modal-foot"><button class="btn primary" on:click=|_| store().modal.set(None)>{move || tx("settings.common.done")}</button></div>
    }
}

#[component]
fn ProfileTab() -> impl IntoView {
    let s = store();
    let me = s.me.get_untracked().unwrap_or_else(|| User {
        id: 0, username: String::new(), display_name: String::new(), avatar: None, about: String::new(),
        custom_status: None, admin: false, created_at: 0, bot: false,
    });
    let display = RwSignal::new(me.display_name.clone());
    let about = RwSignal::new(me.about.clone());
    let custom = RwSignal::new(me.custom_status.clone().unwrap_or_default());
    let photos = RwSignal::new(Vec::<Photo>::new());
    let saved_photos = RwSignal::new(Vec::<Photo>::new());
    let uploading = RwSignal::new(0u32);
    let me_id = me.id;
    // Until your list loads, Save leaves your photos alone.
    let loaded = RwSignal::new(false);
    if super::photos::photos_on() {
        spawn_local(async move {
            if let Ok(p) = api::get::<Vec<Photo>>(&format!("/api/users/{me_id}/photos")).await {
                photos.try_set(p.clone());
                saved_photos.try_set(p);
                loaded.try_set(true);
            }
        });
    }
    let saved = RwSignal::new(false);
    let nc = s.nextcloud_session.get_untracked();
    let save = move |body: UpdateMe| {
        // Taken now: Settings may be closed (its signals gone) by the time the server answers.
        let sent = body.photos.is_some().then(|| photos.get_untracked());
        spawn_local(async move {
            match api::call::<_, User>("PATCH", "/api/me", &body).await {
                Ok(u) => {
                    if let Some(p) = sent {
                        saved_photos.try_set(p);
                    }
                    store().me.set(Some(u.clone()));
                    store().users.update(|m| { m.insert(u.id, u); });
                    saved.try_set(true);
                    set_timeout(move || { saved.try_set(false); }, std::time::Duration::from_millis(2000));
                }
                Err(e) => store().error(e),
            }
        });
    };
    let pick_avatar = move |e: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let Some(f) = input.files().and_then(|l| l.get(0)) else { return };
        spawn_local(async move {
            match api::upload(&f, &f.name(), None).await {
                Ok(a) => save(UpdateMe { avatar: Some(a.id), ..Default::default() }),
                Err(e) => store().error(e),
            }
        });
    };
    view! {
        <h2>{move || tx("settings.nav.profile")}</h2>
        <div class="profile-edit">
            <div class="avatar-edit">
                {move || view! { <Avatar user=s.me_id() size=96/> }}
                <label class="btn small">{move || tx("settings.profile.change_avatar")}<input type="file" accept="image/*" class="hidden" on:change=pick_avatar/></label>
                <button class="btn link small" on:click=move |_| save(UpdateMe { avatar: Some(0), ..Default::default() })>{move || tx("settings.common.remove")}</button>
                {nc.then(|| view! { <div class="muted small">{move || tx("settings.profile.nextcloud_pic")}</div> })}
            </div>
            <form class="form grow" on:submit=move |e| {
                e.prevent_default();
                save(UpdateMe {
                    display_name: Some(display.get_untracked()),
                    about: Some(about.get_untracked()),
                    custom_status: Some(custom.get_untracked()),
                    photos: photos.with_untracked(|p| saved_photos.with_untracked(|sp| super::photos::save_ids(super::photos::photos_on(), loaded.get_untracked().then_some(p), sp))),
                    ..Default::default()
                });
            }>
                <label>{move || tx("settings.profile.display_name")}<input maxlength="100" required=true prop:value=move || display.get() on:input=move |e| display.set(event_target_value(&e))/></label>
                {nc.then(|| view! { <div class="muted small">{move || tx("settings.profile.nextcloud_name")}</div> })}
                <label>{move || tx("settings.profile.custom_status")}<input maxlength="128" placeholder=move || tx("settings.profile.status_example") prop:value=move || custom.get() on:input=move |e| custom.set(event_target_value(&e))/></label>
                <label>{move || tx("settings.profile.about")}<textarea rows="4" maxlength="190" prop:value=move || about.get() on:input=move |e| about.set(event_target_value(&e))></textarea></label>
                <Show when=move || super::photos::photos_on() && loaded.get()><super::photos::PhotoSlots photos uploading/></Show>
                <div class="row gap">
                    <button class="btn" type="button" on:click=move |_| {
                        if let Some(m) = store().me.get_untracked() {
                            display.set(m.display_name);
                            custom.set(m.custom_status.unwrap_or_default());
                            about.set(m.about);
                        }
                        photos.set(saved_photos.get_untracked());
                    }>{move || tx("settings.profile.reset")}</button>
                    <button class="btn primary" type="submit" disabled=move || uploading.get() != 0>{move || tx("settings.common.save")}</button>
                    <Show when=move || saved.get()><span class="form-ok">{move || tx("settings.common.saved")}</span></Show>
                </div>
            </form>
        </div>
    }
}

// ---------------------------------------------------------------- appearance

/// A colour theme: a gradient behind see-through panels. The colours live in style.css (`.grad-<id>`).
pub struct Gradient {
    pub id: &'static str,
    /// Light panels and text on it (else dark).
    pub light: bool,
}

/// The name shown is `settings.grad.<id>`.
const fn g(id: &'static str, light: bool) -> Gradient {
    Gradient { id, light }
}

pub const GRADIENTS: [Gradient; 15] = [
    // The default look: indigo with the logo's pink and turquoise glowing behind the chat.
    g("splash", false),
    g("mint", true),
    g("peach", true),
    g("lavender", true),
    g("candy", true),
    g("sky", true),
    g("sand", true),
    g("twilight", false),
    g("ocean", false),
    g("forest", false),
    g("ember", false),
    g("grape", false),
    g("sunset", false),
    g("neon", false),
    g("abyss", false),
];

pub fn gradient(id: &str) -> Option<&'static Gradient> {
    GRADIENTS.iter().find(|g| !id.is_empty() && g.id == id)
}

/// Names shown: `settings.base.<id>`.
pub(super) const BASE_THEMES: [&str; 4] = ["light", "dark", "darker", "midnight"];

/// (value, name, swatch); the empty value is the default blurple. Names shown: `settings.accent.<name>`.
pub(super) const ACCENTS: [(&str, &str, &str); 9] = [
    ("", "blurple", "#5d68ec"),
    ("#23a55a", "green", "#23a55a"),
    ("#13a8a0", "teal", "#13a8a0"),
    ("#2b8cff", "blue", "#2b8cff"),
    ("#9b59f6", "purple", "#9b59f6"),
    ("#e94f9c", "pink", "#e94f9c"),
    ("#e5484d", "red", "#e5484d"),
    ("#f28c28", "orange", "#f28c28"),
    ("#c99a06", "gold", "#c99a06"),
];

/// Names match `APP_ICONS` in glue.js; shown as `settings.icon.<id>`.
pub(super) const APP_ICONS: [&str; 10] = ["classic", "midnight", "snow", "sunset", "ocean", "forest", "candy", "gold", "crimson", "mint"];

/// A settings row with a label, a hint and a switch on the right.
pub(super) fn switch(
    label: impl Txt + Send + Sync + 'static,
    hint: impl Txt + Send + Sync + 'static,
    get: impl Fn() -> bool + Send + Sync + 'static,
    set: impl Fn(bool) + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <label class="switch-row">
            <div class="grow">
                <div class="switch-label">{move || label.txt()}</div>
                {move || Some(hint.txt()).filter(|h| !h.is_empty()).map(|h| view! { <div class="muted small">{h}</div> })}
            </div>
            <input type="checkbox" class="switch" prop:checked=get on:change=move |e| set(event_target_checked(&e))/>
        </label>
    }
}

/// A slider that updates live and saves when let go.
pub(super) fn slider(
    (min, max, step): (i32, i32, i32),
    unit: &'static str,
    get: impl Fn() -> i32 + Copy + Send + Sync + 'static,
    set: impl Fn(i32) + Send + Sync + 'static,
    save: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="slider-row">
            <input type="range" min=min max=max step=step prop:value=move || get().to_string()
                on:input=move |e| set(event_target_value(&e).parse().unwrap_or(min)) on:change=move |_| save()/>
            <span class="slider-value">{move || format!("{}{unit}", get())}</span>
        </div>
    }
}

#[component]
fn AppearanceTab() -> impl IntoView {
    let s = store();
    let st = s.settings;
    let prefs = s.prefs;
    let system = move || st.with(|x| x.theme == "system");
    view! {
        <h2>{move || tx("settings.nav.appearance")}</h2>
        <h3>{move || tx("settings.appearance.theme")}</h3>
        {switch(|| tx("settings.appearance.system"), || tx("settings.appearance.system_hint"), system,
            move |on| s.update_settings(|x| { x.theme = if on { "system" } else { "dark" }.into(); x.gradient.clear(); }))}
        <div class="tile-row">
            {BASE_THEMES.into_iter().map(|id| view! {
                <button class=format!("theme-tile base-{id}") title=move || tx(&format!("settings.base.{id}")) aria-label=move || tx(&format!("settings.base.{id}")) disabled=system
                    class:active=move || st.with(|x| x.gradient.is_empty() && x.theme == id)
                    on:click=move |_| s.update_settings(|x| { x.theme = id.into(); x.gradient.clear(); })></button>
            }).collect_view()}
        </div>
        <h3>{move || tx("settings.appearance.colour_themes")}</h3>
        <div class="tile-row">
            {GRADIENTS.iter().map(|g| {
                let id = g.id;
                view! {
                    <button class=format!("theme-tile grad-{id}") title=move || tx(&format!("settings.grad.{id}")) aria-label=move || tx(&format!("settings.grad.{id}"))
                        class:active=move || st.with(|x| x.gradient == id)
                        on:click=move |_| s.update_settings(|x| x.gradient = if x.gradient == id { String::new() } else { id.into() })></button>
                }
            }).collect_view()}
        </div>
        <p class="muted small">{move || tx("settings.appearance.grad_hint")}</p>
        <h3>{move || tx("settings.appearance.accent")}</h3>
        <div class="tile-row">
            {ACCENTS.into_iter().map(|(v, label, swatch)| view! {
                <button class="accent-dot" title=move || tx(&format!("settings.accent.{label}")) aria-label=move || tx(&format!("settings.accent.{label}")) style:background=swatch
                    class:active=move || st.with(|x| x.accent == v)
                    on:click=move |_| s.update_settings(|x| x.accent = v.into())></button>
            }).collect_view()}
        </div>
        {(!desktop::is_android()).then(|| view! {
            <h3>{move || tx("settings.appearance.app_icon")}</h3>
            <p class="muted small">{move || tx(if desktop::is_desktop() { "settings.appearance.icon_desktop" } else { "settings.appearance.icon_browser" })}</p>
            <div class="tile-row">
                {APP_ICONS.into_iter().map(|id| view! {
                    <button class="app-icon-pick" title=move || tx(&format!("settings.icon.{id}")) aria-label=move || tx(&format!("settings.icon.{id}"))
                        class:active=move || st.with(|x| x.app_icon == id)
                        on:click=move |_| s.update_settings(|x| x.app_icon = id.into())>
                        <img src=desktop::app_icon_url(id) alt=""/>
                    </button>
                }).collect_view()}
            </div>
            {desktop::is_desktop().then(|| view! {
                <h3>{move || tx("settings.appearance.tray_icon")}</h3>
                <div class="tile-row">
                    <button class="app-icon-pick" title=move || tx("settings.appearance.tray_inverted") aria-label=move || tx("settings.appearance.tray_inverted")
                        class:active=move || st.with(|x| x.tray_inverted)
                        on:click=move |_| s.update_settings(|x| x.tray_inverted = true)>
                        <img src=desktop::app_icon_url("inverted") alt=""/>
                    </button>
                    <button class="app-icon-pick" title=move || tx("settings.appearance.tray_same") aria-label=move || tx("settings.appearance.tray_same")
                        class:active=move || st.with(|x| !x.tray_inverted)
                        on:click=move |_| s.update_settings(|x| x.tray_inverted = false)>
                        <img src=move || desktop::app_icon_url(&st.with(|x| x.app_icon.clone())) alt=""/>
                    </button>
                </div>
            })}
        })}
        <h3>{move || tx("settings.appearance.message_display")}</h3>
        <div class="choice-row">
            <button class="choice" class:active=move || !st.with(|x| x.compact) on:click=move |_| s.update_settings(|x| x.compact = false)>
                <b>{move || tx("settings.appearance.cozy")}</b><span class="muted small">{move || tx("settings.appearance.cozy_hint")}</span>
            </button>
            <button class="choice" class:active=move || st.with(|x| x.compact) on:click=move |_| s.update_settings(|x| x.compact = true)>
                <b>{move || tx("settings.appearance.compact")}</b><span class="muted small">{move || tx("settings.appearance.compact_hint")}</span>
            </button>
        </div>
        {switch(|| tx("settings.appearance.embeds"), || tx("settings.appearance.embeds_hint"),
            move || st.with(|x| x.embeds), move |on| s.update_settings(|x| x.embeds = on))}
        {switch(|| tx("settings.appearance.gifs"), || tx("settings.appearance.gifs_hint"),
            move || st.with(|x| x.gif_autoplay), move |on| s.update_settings(|x| x.gif_autoplay = on))}
        {switch(|| tx("settings.appearance.emoticons"), || tx("settings.appearance.emoticons_hint"),
            move || st.with(|x| x.emoticons), move |on| s.update_settings(|x| x.emoticons = on))}
        <h3>{move || tx("settings.appearance.group_spacing")}</h3>
        {slider((0, 24, 4), "px", move || st.with(|x| i32::from(x.group_spacing)),
            move |v| st.update(|x| x.group_spacing = v as u8), move || s.save_settings())}
        <h3>{move || tx("settings.appearance.font_scale")}</h3>
        {slider((12, 20, 1), "px", move || st.with(|x| i32::from(x.font_size)),
            move |v| st.update(|x| x.font_size = v as u8), move || s.save_settings())}
        {desktop::is_desktop().then(|| view! {
            <h3>{move || tx("settings.appearance.zoom")}</h3>
            {slider((50, 200, 10), "%", move || prefs.with(|p| i32::from(p.zoom)),
                move |v| { prefs.update(|p| p.zoom = v as u16); desktop::set_zoom(v as u16); }, move || s.save_prefs())}
        })}
    }
}

#[component]
fn AccessibilityTab() -> impl IntoView {
    let s = store();
    let st = s.settings;
    view! {
        <h2>{move || tx("settings.nav.accessibility")}</h2>
        <h3>{move || tx("settings.a11y.saturation")}</h3>
        <p class="muted small">{move || tx("settings.a11y.saturation_hint")}</p>
        {slider((0, 100, 10), "%", move || st.with(|x| i32::from(x.saturation)),
            move |v| st.update(|x| x.saturation = v as u8), move || s.save_settings())}
        <h3>{move || tx("settings.a11y.motion")}</h3>
        {switch(|| tx("settings.a11y.reduce_motion"), || tx("settings.a11y.reduce_motion_hint"), move || st.with(|x| x.reduce_motion),
            move |on| s.update_settings(|x| x.reduce_motion = on))}
        <h3>{move || tx("settings.a11y.links")}</h3>
        {switch(|| tx("settings.a11y.underline"), || tx("settings.a11y.underline_hint"), move || st.with(|x| x.underline_links),
            move |on| s.update_settings(|x| x.underline_links = on))}
    }
}

// ---------------------------------------------------------------- notifications

#[component]
fn NotificationsTab() -> impl IntoView {
    let s = store();
    let st = s.settings;
    let test = move |_| {
        sound::play(sound::Sound::Message, st.with_untracked(|x| x.sounds));
        desktop::request_notification_permission();
        desktop::notify("Laklak", &tx("settings.notif.test_body"), None);
    };
    view! {
        <h2>{move || tx("settings.nav.notifications")}</h2>
        {switch(|| tx("settings.notif.desktop"), || tx("settings.notif.desktop_hint"),
            move || st.with(|x| x.notifications),
            move |on| { if on { desktop::request_notification_permission(); } s.update_settings(|x| x.notifications = on) })}
        <h3>{move || tx("settings.notif.about")}</h3>
        <label class="check"><input type="radio" name="notify-level" prop:checked=move || st.with(|x| x.notify_all)
            on:change=move |_| s.update_settings(|x| x.notify_all = true)/>{move || tx("settings.notif.all")}</label>
        <label class="check"><input type="radio" name="notify-level" prop:checked=move || !st.with(|x| x.notify_all)
            on:change=move |_| s.update_settings(|x| x.notify_all = false)/>{move || tx("settings.notif.dm_mentions")}</label>
        {switch(|| tx("settings.notif.favorites"), || tx("settings.notif.favorites_hint"),
            move || st.with(|x| x.only_favorites_notify), move |on| s.update_settings(|x| x.only_favorites_notify = on))}
        <p class="muted small">{move || tx("settings.notif.muted_hint")}</p>
        <h3>{move || tx("settings.notif.badges")}</h3>
        {switch(|| tx("settings.notif.badge"), || tx("settings.notif.badge_hint"),
            move || st.with(|x| x.badge), move |on| s.update_settings(|x| x.badge = on))}
        {desktop::is_desktop().then(|| switch(|| tx("settings.notif.flash"), || tx("settings.notif.flash_hint"),
            move || st.with(|x| x.flash), move |on| s.update_settings(|x| x.flash = on)))}
        <h3>{move || tx("settings.notif.sounds")}</h3>
        {switch(|| tx("settings.notif.sounds"), || tx("settings.notif.sounds_hint"),
            move || st.with(|x| x.sounds), move |on| s.update_settings(|x| x.sounds = on))}
        <div class="tile-row">
            {sound::MESSAGE_SOUNDS.into_iter().map(|id| view! {
                <button class="btn sound-pick" class:active=move || st.with(|x| x.message_sound == id)
                    on:click=move |_| { s.update_settings(|x| x.message_sound = id.into()); sound::preview_message(id); }>
                    <Icon name="bell" size=16/>{move || tx(&format!("settings.sound.{id}"))}
                </button>
            }).collect_view()}
        </div>
        <div class="row gap test-row">
            <button class="btn primary" on:click=test>{move || tx("settings.notif.test")}</button>
        </div>
    }
}

// ---------------------------------------------------------------- keybinds & system

#[component]
fn KeybindsTab() -> impl IntoView {
    let s = store();
    let prefs = s.prefs;
    let recording = RwSignal::new(None::<usize>);
    let save = move |f: Box<dyn FnOnce(&mut Vec<Keybind>)>| {
        prefs.update(|p| f(&mut p.keybinds));
        s.save_prefs();
        desktop::sync_keybinds();
    };
    let record = move |i: usize| {
        recording.set(Some(i));
        request_animation_frame(move || util::focus(&format!("keybind-{i}")));
    };
    let add = move |_| {
        save(Box::new(|k| k.push(Keybind { action: "toggle_mute".into(), keys: String::new() })));
        record(prefs.with_untracked(|p| p.keybinds.len() - 1));
    };
    view! {
        <h2>{move || tx("settings.nav.keybinds")}</h2>
        <p class="muted">{move || tx(if desktop::is_desktop() { "settings.keys.desktop_hint" } else { "settings.keys.browser_hint" })}</p>
        <button class="btn primary" on:click=add><Icon name="plus" size=16/>" "{move || tx("settings.keys.add")}</button>
        {move || prefs.with(|p| p.keybinds.clone()).into_iter().enumerate().map(|(i, b)| {
            let action = b.action.clone();
            let keys = b.keys.clone();
            view! {
                <div class="keybind-row">
                    <label class="grow">{move || tx("settings.keys.action")}
                        <select on:change=move |e| { let v = event_target_value(&e); save(Box::new(move |k| if let Some(b) = k.get_mut(i) { b.action = v })) }>
                            {desktop::KEYBIND_ACTIONS.into_iter().filter(|id| !matches!(*id, "toggle_window" | "overlay_unlock") || desktop::is_desktop()).map(|id| view! {
                                <option value=id selected=action == id>{move || tx(&format!("settings.keys.{id}"))}</option>
                            }).collect_view()}
                            {prefs.with_untracked(|p| p.presets.clone()).into_iter().map(|p| {
                                let id = format!("preset:{}", p.id);
                                view! { <option value=id.clone() selected=action == id>{move || i18n::text("settings.keys.preset", &[("name", &p.name)])}</option> }
                            }).collect_view()}
                        </select>
                    </label>
                    <label class="grow">{move || tx("settings.keys.keybind")}
                        <button id=format!("keybind-{i}") class="btn keybind" class:recording=move || recording.get() == Some(i)
                            on:click=move |_| record(i)
                            // Also fires as the dialog closes, after the signal is gone: hence try_.
                            on:blur=move |_| if recording.try_get_untracked() == Some(Some(i)) { recording.set(None) }
                            on:keydown=move |e| {
                                if recording.get_untracked() != Some(i) { return; }
                                e.prevent_default();
                                e.stop_propagation();
                                if e.key() == "Escape" { recording.set(None); return; }
                                if let Some(c) = desktop::combo(&e) {
                                    recording.set(None);
                                    save(Box::new(move |k| if let Some(b) = k.get_mut(i) { b.keys = c }));
                                }
                            }>
                            {move || if recording.get() == Some(i) {
                                tx("settings.keys.press")
                            } else if keys.is_empty() {
                                tx("settings.keys.record")
                            } else {
                                desktop::combo_label(&keys)
                            }}
                        </button>
                    </label>
                    <button class="icon-btn danger" title=move || tx("settings.keys.remove") on:click=move |_| save(Box::new(move |k| { if i < k.len() { k.remove(i); } }))>
                        <Icon name="trash"/>
                    </button>
                </div>
            }
        }).collect_view()}
        <h3>{move || tx("settings.keys.builtin")}</h3>
        <p class="muted small">{move || tx("settings.keys.builtin_hint")}</p>
        <button class="btn" on:click=move |_| s.modal.set(Some(Modal::Shortcuts))><Icon name="keyboard" size=16/>" "{move || tx("settings.keys.see_all")}</button>
    }
}

#[component]
fn SystemTab() -> impl IntoView {
    let s = store();
    let prefs = s.prefs;
    let autostart = RwSignal::new(false);
    spawn_local(async move { autostart.set(desktop::autostart_enabled().await) });
    let apply = move |on: bool| {
        let minimized = prefs.with_untracked(|p| p.start_minimized);
        spawn_local(async move {
            if desktop::set_launch(on, minimized).await {
                autostart.set(on);
            } else {
                store().toast(tx("settings.system.startup_failed"), true);
            }
        });
    };
    view! {
        <h2>{move || tx("settings.nav.system")}</h2>
        {switch(|| tx("settings.system.autostart"), "", move || autostart.get(), apply)}
        <div class="sub-setting" class:disabled=move || !autostart.get()>
            {switch(|| tx("settings.system.minimized"), || tx("settings.system.minimized_hint"), move || prefs.with(|p| p.start_minimized), move |on| {
                prefs.update(|p| p.start_minimized = on);
                s.save_prefs();
                if autostart.get_untracked() { apply(true); }
            })}
        </div>
        {switch(|| tx("settings.system.tray"), || tx("settings.system.tray_hint"),
            move || prefs.with(|p| p.close_to_tray), move |on| {
                prefs.update(|p| p.close_to_tray = on);
                s.save_prefs();
                desktop::set_close_to_tray(on);
            })}
    }
}

#[component]
fn VoiceTab() -> impl IntoView {
    let s = store();
    let devices = RwSignal::from(crate::presets::devices());
    crate::presets::refresh_devices();
    let prefs = s.prefs;
    let set = move |f: Box<dyn FnOnce(&mut crate::store::VoicePrefs)>| {
        voice::update_prefs(f);
    };
    let recording = RwSignal::new(false);
    let previewing = RwSignal::new(false);
    let preview_el = NodeRef::<leptos::html::Video>::new();
    // The server's own camera limit (0 = none) caps the slider.
    let server_cap = move || s.info.with(|i| i.as_ref().map(|i| i.camera_kbps).unwrap_or(0));
    let cam_max = move || if server_cap() > 0 { server_cap() } else { 8000 };
    let start_preview = move || {
        previewing.set(true);
        // The <video> mounts on the next frame.
        request_animation_frame(move || {
            let Some(el) = preview_el.get_untracked() else { return };
            let id = prefs.with_untracked(|p| p.camera.clone());
            spawn_local(async move {
                match voice::camera_preview(&el, &id).await {
                    // Permission granted: real device names are available now.
                    Ok(_) => devices.set(voice::devices().await),
                    Err(_) => {
                        previewing.set(false);
                        store().toast(tx("settings.voice.camera_failed"), true);
                    }
                }
            });
        });
    };
    // Camera quality: saved per device, applied to a camera that's on, and to the preview.
    let set_cam = move |f: Box<dyn FnOnce(&mut crate::store::CameraQuality)>| {
        prefs.update(|p| f(&mut p.cam));
        s.save_prefs();
        voice::apply_camera_quality();
        if previewing.get_untracked() {
            start_preview();
        }
    };
    let stop_preview = move || {
        voice::camera_preview_stop();
        previewing.set(false);
    };
    on_cleanup(voice::camera_preview_stop);
    let opts = move |kind: &'static str, current: String| {
        let list: Vec<voice::Device> = devices.get().into_iter().filter(|d| d.kind == kind).collect();
        let mut out = vec![view! { <option value="" selected=current.is_empty()>{move || tx("settings.common.default")}</option> }.into_any()];
        out.extend(list.into_iter().filter(|d| d.id != "default" && !d.id.is_empty()).map(|d| {
            let sel = d.id == current;
            view! { <option value=d.id.clone() selected=sel>{d.label.clone()}</option> }.into_any()
        }));
        out
    };
    view! {
        <h2>{move || tx("settings.nav.voice")}</h2>
        <super::presets::PresetsSection/>
        <h3>{move || tx("settings.nav.devices")}</h3>
        <div class="row gap">
            <label class="grow">{move || tx("settings.voice.input")}
                <select on:change=move |e| { let v = event_target_value(&e); set(Box::new(move |p| p.input = v)) }>
                    {move || opts("audioinput", prefs.with(|p| p.input.clone()))}
                </select>
            </label>
            <label class="grow">{move || tx("settings.voice.output")}
                <select on:change=move |e| { let v = event_target_value(&e); set(Box::new(move |p| p.output = v)) }>
                    {move || opts("audiooutput", prefs.with(|p| p.output.clone()))}
                </select>
            </label>
        </div>
        <p class="muted small">{move || tx("settings.voice.names_hint")}</p>
        <h3>{move || tx("settings.voice.camera")}</h3>
        <div class="row gap camera-row">
            <label class="grow">{move || tx("settings.voice.device")}
                <select on:change=move |e| {
                    let v = event_target_value(&e);
                    set(Box::new(move |p| p.camera = v));
                    if previewing.get_untracked() { start_preview(); }
                }>
                    {move || opts("videoinput", prefs.with(|p| p.camera.clone()))}
                </select>
            </label>
            <button class="btn" on:click=move |_| if previewing.get_untracked() { stop_preview() } else { start_preview() }>
                {move || if previewing.get() { tx("settings.voice.stop_preview") } else { tx("settings.voice.test_camera") }}
            </button>
        </div>
        <Show when=move || previewing.get()>
            <video class="camera-preview" node_ref=preview_el autoplay=true playsinline=true prop:muted=true></video>
        </Show>
        <h3>{move || tx("settings.voice.camera_quality")}</h3>
        <div class="golive-grid">
            <span class="golive-label">{move || tx("settings.voice.resolution")}</span>
            <div class="seg">
                {[(360, "360p"), (480, "480p"), (720, "720p"), (1080, "1080p")].into_iter().map(|(h, label)| view! {
                    <button class:active=move || prefs.with(|p| p.cam.height == h) on:click=move |_| set_cam(Box::new(move |c| c.height = h))>{label}</button>
                }).collect_view()}
            </div>
            <span class="golive-label">{move || tx("settings.voice.frame_rate")}</span>
            <div class="seg">
                {[15, 30, 60].into_iter().map(|f| view! {
                    <button class:active=move || prefs.with(|p| p.cam.fps == f) on:click=move |_| set_cam(Box::new(move |c| c.fps = f))>{format!("{f} fps")}</button>
                }).collect_view()}
            </div>
            <span class="golive-label">{move || tx("settings.voice.bitrate")}</span>
            <div class="slider-row">
                <input type="range" min="0" step="250" max=move || cam_max().to_string() prop:value=move || prefs.with(|p| p.cam.kbps.min(cam_max())).to_string()
                    on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(0); set_cam(Box::new(move |c| c.kbps = v)) }/>
                <span class="slider-value wide">{move || match prefs.with(|p| p.cam.kbps.min(cam_max())) {
                    0 => tx("settings.voice.auto"),
                    k if k >= 1000 => format!("{:.2} Mbit/s", f64::from(k) / 1000.0).replace('.', &tx("num.decimal")),
                    k => format!("{k} kbit/s"),
                }}</span>
            </div>
        </div>
        <p class="muted small">{move || match server_cap() {
            0 => tx("settings.voice.cam_hint"),
            k => i18n::text("settings.voice.cam_hint_cap", &[("mbps", &format!("{:.1}", f64::from(k) / 1000.0).replace('.', &tx("num.decimal")))]),
        }}</p>
        <h3>{move || tx("settings.voice.shares")}</h3>
        {switch(|| tx("settings.voice.auto_watch"), || tx("settings.voice.auto_watch_hint"),
            move || s.settings.with(|x| x.auto_watch), move |on| s.update_settings(|x| x.auto_watch = on))}
        {switch(|| tx("settings.voice.stream_alerts"), || tx("settings.voice.stream_alerts_hint"),
            move || s.settings.with(|x| x.stream_alerts), move |on| s.update_settings(|x| x.stream_alerts = on))}
        <h3>{move || tx("settings.voice.soundboard")}</h3>
        {switch(|| tx("settings.voice.hear_sounds"), "",
            move || s.settings.with(|x| x.soundboard_on), move |on| s.update_settings(|x| x.soundboard_on = on))}
        <div class="switch-label">{move || tx("sounds.volume")}</div>
        {slider((0, 100, 1), "%", move || s.settings.with(|x| i32::from(x.soundboard_volume)),
            move |v| s.settings.update(|x| x.soundboard_volume = v as u16), move || s.save_settings())}
        <h3>{move || tx("settings.voice.input_mode")}</h3>
        <label class="check"><input type="radio" name="mode" prop:checked=move || !prefs.with(|p| p.push_to_talk)
            on:change=move |_| set(Box::new(|p| p.push_to_talk = false))/>{move || tx("settings.voice.activity")}</label>
        <label class="check"><input type="radio" name="mode" prop:checked=move || prefs.with(|p| p.push_to_talk)
            on:change=move |_| set(Box::new(|p| p.push_to_talk = true))/>{move || tx("settings.voice.ptt")}</label>
        <Show when=move || prefs.with(|p| p.push_to_talk)>
            <div class="row gap">
                <span>{move || tx("settings.voice.shortcut")}</span>
                <button class="btn keybind" class:recording=move || recording.get()
                    on:click=move |_| recording.set(true)
                    on:keydown=move |e| {
                        if recording.get_untracked() {
                            e.prevent_default();
                            e.stop_propagation();
                            let code = e.code();
                            recording.set(false);
                            set(Box::new(move |p| p.ptt_key = code));
                        }
                    }>
                    {move || if recording.get() { tx("settings.voice.press_key") } else { prefs.with(|p| p.ptt_key.clone()) }}
                </button>
                <span class="muted small">{move || tx(if desktop::is_tauri() { "settings.voice.ptt_bg" } else { "settings.voice.ptt_browser" })}</span>
            </div>
        </Show>
        <h3>{move || tx("settings.voice.noise")}</h3>
        <div class="seg">
            {[("off", "settings.voice.noise_off", false, false), ("standard", "settings.voice.noise_standard", true, false), ("strong", "settings.voice.noise_strong", true, true)].into_iter()
                .map(|(mode, label, on, ai)| view! {
                    <button class:active=move || prefs.with(|p| voice::noise_mode(p) == mode)
                        on:click=move |_| set(Box::new(move |p| { p.noise_suppression = on; p.noise_ai = ai; }))>{move || tx(label)}</button>
                }).collect_view()}
        </div>
        <p class="muted small">{move || match prefs.with(voice::noise_mode) {
            "strong" => tx("settings.voice.noise_strong_hint"),
            "standard" => tx("settings.voice.noise_standard_hint"),
            _ => tx("settings.voice.noise_off_hint"),
        }}</p>
        <p class="muted small">{move || tx("settings.voice.always_on")}</p>
    }
}

#[component]
fn DevicesTab() -> impl IntoView {
    let s = store();
    let list = RwSignal::new(None::<Vec<SessionInfo>>);
    let load = move || spawn_local(async move {
        match api::get::<Vec<SessionInfo>>("/api/me/sessions").await {
            Ok(v) => list.set(Some(v)),
            Err(e) => s.error(e),
        }
    });
    load();
    view! {
        <h2>{move || tx("settings.nav.devices")}</h2>
        <p class="muted">{move || tx("settings.devices.hint")}</p>
        {move || list.get().map(|v| v.into_iter().map(|d| {
            let id = d.id;
            view! {
                <div class="device">
                    <Icon name=if d.device.contains("Desktop") { "screen" } else { "link" }/>
                    <div class="grow">
                        <div>{d.device.clone()} {d.current.then(|| view! { <span class="tag">{move || upper(&tx("settings.devices.this"), i18n::current())}</span> })}</div>
                        <div class="muted small">{move || i18n::text("settings.devices.line", &[("seen", &util::timestamp(d.last_seen)), ("since", &util::day_label(d.created_at))])}</div>
                    </div>
                    {(!d.current).then(|| view! {
                        <button class="btn small danger" on:click=move |_| spawn_local(async move {
                            match api::act("DELETE", &format!("/api/me/sessions/{id}")).await {
                                Ok(()) => load(),
                                Err(e) => store().error(e),
                            }
                        })>{move || tx("settings.nav.sign_out")}</button>
                    })}
                </div>
            }
        }).collect_view())}
    }
}

#[component]
pub fn SpaceSettings(space: Id) -> impl IntoView {
    let s = store();
    // Sounds needs a server that has them (0.15+): an admin on an older one holds the bit but gets 405s.
    let can = move |p: u64| s.can(Some(space), p) && (p != perm::MANAGE_SOUNDS || crate::soundboard::on_server());
    let tabs = [("overview", "settings.space.overview", perm::MANAGE_SPACE), ("roles", "settings.space.roles", perm::MANAGE_ROLES), ("members", "settings.space.members", 0),
        ("sounds", "settings.space.sounds", perm::MANAGE_SOUNDS), ("invites", "settings.space.invites", 0), ("bans", "settings.space.bans", perm::BAN_MEMBERS)];
    let asked = SPACE_TAB.take().filter(|t| tabs.iter().any(|(id, _, need)| id == t && can(*need)));
    let tab = RwSignal::new(asked.unwrap_or(if can(perm::MANAGE_SPACE) { "overview" } else if can(perm::MANAGE_ROLES) { "roles" } else { "members" }));
    let owner = move || s.space(space).is_some_and(|sp| sp.owner_id == s.me_id());
    view! {
        <div class="settings">
            <nav class="settings-nav">
                <div class="settings-group ellipsis">{move || s.space(space).map(|sp| upper(&sp.name, crate::i18n::current())).unwrap_or_default()}</div>
                {tabs.into_iter().map(|(id, label, need)| view! {
                    <Show when=move || can(need)>
                        <button class:active=move || tab.get() == id on:click=move |_| tab.set(id)>{move || tx(label)}</button>
                    </Show>
                }).collect_view()}
                <Show when=owner>
                    <div class="settings-sep"></div>
                    <button class="danger" on:click=move |_| {
                        let name = s.space(space).map(|sp| sp.name).unwrap_or_default();
                        s.confirm(&i18n::text("settings.space.delete_title", &[("name", &name)]), &tx("settings.space.delete_body"), &tx("settings.space.delete"), move || {
                            spawn_local(async move {
                                if let Err(e) = api::act("DELETE", &format!("/api/spaces/{space}")).await { store().error(e); }
                            });
                        });
                    }>{move || tx("settings.space.delete")}</button>
                </Show>
            </nav>
            <section class="settings-body scroll">
                <button class="settings-close icon-btn" title=move || tx("settings.close") on:click=|_| store().modal.set(None)><Icon name="x"/></button>
                {move || match tab.get() {
                    "members" => view! { <SpaceMembers space=space/> }.into_any(),
                    "roles" => view! { <SpaceRoles space=space/> }.into_any(),
                    "invites" => view! { <SpaceInvites space=space/> }.into_any(),
                    "bans" => view! { <SpaceBans space=space/> }.into_any(),
                    "sounds" => view! { <super::soundboard::SpaceSounds space=space/> }.into_any(),
                    _ => view! { <SpaceOverview space=space/> }.into_any(),
                }}
            </section>
        </div>
    }
}

#[component]
fn SpaceOverview(space: Id) -> impl IntoView {
    let s = store();
    let name = RwSignal::new(s.space(space).map(|sp| sp.name).unwrap_or_default());
    let save = move |body: UpdateSpace| spawn_local(async move {
        match api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}"), &body).await {
            Ok(()) => store().toast(tx("settings.common.saved"), false),
            Err(e) => store().error(e),
        }
    });
    let pick_icon = move |e: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let Some(f) = input.files().and_then(|l| l.get(0)) else { return };
        spawn_local(async move {
            match api::upload(&f, &f.name(), None).await {
                Ok(a) => save(UpdateSpace { icon: Some(a.id), ..Default::default() }),
                Err(e) => store().error(e),
            }
        });
    };
    view! {
        <h2>{move || tx("settings.space.overview")}</h2>
        <div class="profile-edit">
            <div class="avatar-edit">
                <div class="space-icon-big">
                    {move || match s.space(space).and_then(|sp| sp.icon) {
                        Some(i) => view! { <img src=api::url(&i) alt=""/> }.into_any(),
                        None => view! { <span>{util::initials(&s.space(space).map(|sp| sp.name).unwrap_or_default())}</span> }.into_any(),
                    }}
                </div>
                <label class="btn small">{move || tx("settings.space.upload_icon")}<input type="file" accept="image/*" class="hidden" on:change=pick_icon/></label>
                <button class="btn link small" on:click=move |_| save(UpdateSpace { icon: Some(0), ..Default::default() })>{move || tx("settings.common.remove")}</button>
            </div>
            <form class="form grow" on:submit=move |e| { e.prevent_default(); save(UpdateSpace { name: Some(name.get_untracked()), ..Default::default() }); }>
                <label>{move || tx("settings.space.name")}<input required=true maxlength="100" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/></label>
                <button class="btn primary" type="submit">{move || tx("settings.common.save")}</button>
            </form>
        </div>
        <h3>{move || tx("settings.space.daily")}</h3>
        <p class="muted small">{move || tx("settings.space.daily_hint")}</p>
        <select on:change=move |e| save(UpdateSpace { game_channel_id: Some(event_target_value(&e).parse().unwrap_or(0)), ..Default::default() })>
            {move || {
                let sp = s.space(space);
                let cur = sp.as_ref().and_then(|sp| sp.game_channel_id);
                let texts: Vec<Channel> = sp.map(|sp| sp.channels.into_iter().filter(|c| c.kind == ChannelKind::Text).collect()).unwrap_or_default();
                view! {
                    <option value="0" selected=cur.is_none()>{move || tx("settings.space.daily_off")}</option>
                    {texts.into_iter().map(|c| view! { <option value=c.id.to_string() selected=cur == Some(c.id)>{format!("#{}", c.name)}</option> }).collect_view()}
                }
            }}
        </select>
    }
}

#[component]
fn SpaceMembers(space: Id) -> impl IntoView {
    let s = store();
    let q = RwSignal::new(String::new());
    let members = move || {
        let query = fold(&q.get());
        let mut v: Vec<Member> = s.space(space).map(|sp| sp.members).unwrap_or_default();
        v.retain(|m| fold(&s.name(m.user_id, Some(space))).contains(&query) || s.user(m.user_id).is_some_and(|u| u.username.contains(&query)));
        v.sort_by_cached_key(|m| (std::cmp::Reverse(s.rank(space, m.user_id)), util::name_key(&s.name(m.user_id, Some(space)))));
        v
    };
    view! {
        <h2>{move || i18n::text("settings.space.members_title", &[("count", &s.space(space).map(|sp| sp.members.len()).unwrap_or(0).to_string())])}</h2>
        <input class="wide-input" placeholder=move || tx("settings.space.search_members") prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e))/>
        <div class="member-table">
            <For each=members key=|m| (m.user_id, m.nickname.clone()) let:m>
                {
                    let u = m.user_id;
                    view! {
                        <div class="member-line" on:contextmenu=move |e| s.open_menu(&e, super::menu::user_menu(u, Some(space)))>
                            <Avatar user=u size=32 status=true space=Some(space)/>
                            <div class="grow">
                                <div>{move || s.name(u, Some(space))}</div>
                                <div class="muted small">{move || s.user(u).map(|x| x.username).unwrap_or_default()}{let at = m.joined_at; move || format!(" · {}", i18n::text("settings.space.joined", &[("when", &util::day_label(at))]))}</div>
                            </div>
                            {move || (s.space(space).map(|sp| sp.owner_id) == Some(u)).then(|| view! { <span class="role-chip owner-chip">"👑 "{move || tx("settings.space.owner")}</span> })}
                            <super::members::RoleChips space=space user=u/>
                            <button class="icon-btn" title=move || tx("settings.space.actions") on:click=move |e| s.open_menu(&e, super::menu::user_menu(u, Some(space)))><Icon name="more"/></button>
                        </div>
                    }
                }
            </For>
        </div>
    }
}

#[component]
fn SpaceInvites(space: Id) -> impl IntoView {
    let s = store();
    let list = RwSignal::new(None::<Vec<Invite>>);
    let load = move || spawn_local(async move {
        match api::get::<Vec<Invite>>(&format!("/api/spaces/{space}/invites")).await {
            Ok(v) => list.set(Some(v)),
            Err(e) => s.error(e),
        }
    });
    load();
    view! {
        <h2>{move || tx("settings.space.invites")}</h2>
        <button class="btn primary" on:click=move |_| s.modal.set(Some(Modal::Invite(space)))>{move || tx("settings.space.create_invite")}</button>
        {move || list.get().map(|v| if v.is_empty() {
            view! { <p class="muted">{move || tx("settings.space.no_invites")}</p> }.into_any()
        } else {
            v.into_iter().map(|i| {
                let code = i.code.clone();
                view! {
                    <div class="device">
                        <Icon name="link"/>
                        <div class="grow">
                            <div class="mono">{i.code.clone()}</div>
                            <div class="muted small">
                                {let i = i.clone(); move || i18n::text("settings.space.invite_line", &[
                                    ("name", &s.name(i.creator_id, Some(space))),
                                    ("uses", &format!("{}{}", i.uses, i.max_uses.map(|m| format!("/{m}")).unwrap_or_default())),
                                    ("expiry", &i.expires_at.map(|e| i18n::text("settings.space.invite_expires", &[("when", &util::timestamp(e))])).unwrap_or_else(|| tx("settings.space.invite_never")))])}
                            </div>
                        </div>
                        <button class="btn small danger" on:click=move |_| {
                            let c = code.clone();
                            spawn_local(async move {
                                match api::act("DELETE", &format!("/api/invites/{}", api::enc(&c))).await {
                                    Ok(()) => load(),
                                    Err(e) => store().error(e),
                                }
                            });
                        }>{move || tx("settings.space.revoke")}</button>
                    </div>
                }
            }).collect_view().into_any()
        })}
    }
}

#[component]
fn SpaceBans(space: Id) -> impl IntoView {
    let s = store();
    let list = RwSignal::new(None::<Vec<Ban>>);
    let load = move || spawn_local(async move {
        match api::get::<Vec<Ban>>(&format!("/api/spaces/{space}/bans")).await {
            Ok(v) => list.set(Some(v)),
            Err(e) => s.error(e),
        }
    });
    load();
    view! {
        <h2>{move || tx("settings.space.bans")}</h2>
        {move || list.get().map(|v| if v.is_empty() {
            view! { <p class="muted">{move || tx("settings.space.no_bans")}</p> }.into_any()
        } else {
            v.into_iter().map(|b| {
                let u = b.user_id;
                view! {
                    <div class="device">
                        <Avatar user=u size=32/>
                        <div class="grow">
                            <div>{s.name(u, None)}</div>
                            <div class="muted small">{move || format!("{} · {}", if b.reason.is_empty() { tx("settings.space.no_reason") } else { b.reason.clone() }, util::day_label(b.created_at))}</div>
                        </div>
                        <button class="btn small" on:click=move |_| spawn_local(async move {
                            match api::act("DELETE", &format!("/api/spaces/{space}/bans/{u}")).await {
                                Ok(()) => load(),
                                Err(e) => store().error(e),
                            }
                        })>{move || tx("settings.space.unban")}</button>
                    </div>
                }
            }).collect_view().into_any()
        })}
    }
}

// ---------------------------------------------------------------- roles

/// Swatches for role colours.
const ROLE_COLORS: [&str; 20] = [
    "#1abc9c", "#2ecc71", "#3498db", "#9b59b6", "#e91e63", "#f1c40f", "#e67e22", "#e74c3c", "#95a5a6", "#607d8b",
    "#11806a", "#1f8b4c", "#206694", "#71368a", "#ad1457", "#c27c0e", "#a84300", "#992d22", "#979c9f", "#546e7a",
];

/// Quick picks for a role's icon (any emoji can be typed).
const ROLE_EMOJI: [&str; 14] = ["🛡️", "👑", "⭐", "🔧", "🛠️", "🎨", "💡", "🎮", "🎬", "📅", "🧪", "🎵", "📣", "🤝"];

/// The Roles tab: @everyone, then the roles highest first, drag to reorder; a role opens its editor.
#[component]
fn SpaceRoles(space: Id) -> impl IntoView {
    let s = store();
    // None: the list; Some(None): @everyone; Some(Some(id)): that role.
    let editing = RwSignal::new(None::<Option<Id>>);
    let q = RwSignal::new(String::new());
    let dragging = RwSignal::new(None::<Id>);
    let roles = move || s.space(space).map(|sp| sp.roles).unwrap_or_default();
    let members_with = move |role: Id| s.space(space).map_or(0, |sp| sp.members.iter().filter(|m| m.roles.contains(&role)).count());
    let my_rank = move || s.rank(space, s.me_id());
    let can_manage = move || s.can(Some(space), perm::MANAGE_ROLES);
    let create = move |_| {
        spawn_local(async move {
            let body = CreateRole { name: tx("settings.roles.new_name"), ..Default::default() };
            match api::call::<_, RoleDef>("POST", &format!("/api/spaces/{space}/roles"), &body).await {
                Ok(r) => editing.set(Some(Some(r.id))),
                Err(e) => store().error(e),
            }
        });
    };
    // Dropping a role on another takes that one's place.
    let drop_on = move |target: Id| {
        let Some(src) = dragging.get_untracked() else { return };
        dragging.set(None);
        let mut ids: Vec<Id> = roles().iter().map(|r| r.id).collect();
        let (Some(from), Some(to)) = (ids.iter().position(|&x| x == src), ids.iter().position(|&x| x == target)) else { return };
        if from == to {
            return;
        }
        let id = ids.remove(from);
        ids.insert(to, id);
        spawn_local(async move {
            if let Err(e) = api::call::<_, ()>("PUT", &format!("/api/spaces/{space}/roles"), &ReorderRoles { ids }).await {
                store().error(e);
            }
        });
    };
    let delete = move |r: RoleDef| {
        let id = r.id;
        s.confirm(&i18n::text("settings.roles.delete_title", &[("name", &r.name)]), &tx("settings.roles.delete_body"), &tx("settings.roles.delete"), move || {
            spawn_local(async move {
                if let Err(e) = api::act("DELETE", &format!("/api/spaces/{space}/roles/{id}")).await {
                    store().error(e);
                }
            });
        });
    };
    view! {
        {move || match editing.get() {
            Some(role) => view! { <RoleEditor space=space role=role editing=editing/> }.into_any(),
            None => view! {
                <h2>{move || tx("settings.space.roles")}</h2>
                <p class="muted">{move || tx("settings.roles.hint")}</p>
                <button class="default-perms" on:click=move |_| editing.set(Some(None))>
                    <Icon name="members"/>
                    <div class="grow">
                        <div class="switch-label">{move || tx("settings.roles.default_perms")}</div>
                        <div class="muted small">{move || tx("settings.roles.everyone_hint")}</div>
                    </div>
                    <span class="chev-right"><Icon name="chevron" size=18/></span>
                </button>
                <div class="row gap roles-tools">
                    <input class="wide-input grow" placeholder=move || tx("settings.roles.search") prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e))/>
                    <Show when=can_manage><button class="btn primary" on:click=create>{move || tx("settings.roles.create")}</button></Show>
                </div>
                <p class="muted small">{move || tx("settings.roles.order_hint")}</p>
                <div class="roles-table">
                    <div class="roles-head">
                        <span class="grow">{move || i18n::text("settings.roles.count", &[("count", &roles().len().to_string())])}</span>
                        <span class="roles-count">{move || tx("settings.space.members")}</span>
                        <span class="roles-actions"></span>
                    </div>
                    {move || {
                        let query = fold(&q.get());
                        roles().into_iter().filter(|r| fold(&r.name).contains(&query)).map(|r| {
                            let id = r.id;
                            let locked = !can_manage() || r.position >= my_rank();
                            let r2 = r.clone();
                            view! {
                                <div class="role-row" class:dragging=move || dragging.get() == Some(id) draggable=if locked { "false" } else { "true" }
                                    on:dragstart=move |_| dragging.set(Some(id))
                                    on:dragend=move |_| dragging.set(None)
                                    on:dragover=move |e| if dragging.get_untracked().is_some() && !locked { e.prevent_default() }
                                    on:drop=move |e| { e.prevent_default(); drop_on(id) }
                                    on:click=move |_| editing.set(Some(Some(id)))>
                                    <span class="role-grip" class:hidden=locked><Icon name="grip" size=16/></span>
                                    <span class="role-shield" style:color=super::members::role_swatch(&r.color)>
                                        {if r.emoji.is_empty() { view! { <Icon name="shield" size=18/> }.into_any() } else { view! { <span>{r.emoji.clone()}</span> }.into_any() }}
                                    </span>
                                    <span class="grow ellipsis role-name">{r.name.clone()}
                                        {locked.then(|| view! { <span class="role-lock" title=move || tx("settings.roles.above_you")><Icon name="lock" size=14/></span> })}
                                    </span>
                                    <span class="roles-count">{members_with(id)}" "<Icon name="members" size=14/></span>
                                    <span class="roles-actions">
                                        <button class="icon-btn" title=move || tx(if locked { "settings.roles.view" } else { "settings.roles.edit" }) on:click=move |e| { e.stop_propagation(); editing.set(Some(Some(id))) }>
                                            <Icon name=if locked { "search" } else { "edit" } size=16/>
                                        </button>
                                        {(!locked).then(|| {
                                            let r3 = r2.clone();
                                            view! {
                                                <button class="icon-btn danger" title=move || tx("settings.roles.delete") on:click=move |e| { e.stop_propagation(); delete(r3.clone()) }>
                                                    <Icon name="trash" size=16/>
                                                </button>
                                            }
                                        })}
                                    </span>
                                </div>
                            }
                        }).collect_view()
                    }}
                </div>
            }.into_any(),
        }}
    }
}

/// Edit one role (display, permissions, members) or the @everyone permissions. Changes wait for Save.
#[component]
fn RoleEditor(space: Id, role: Option<Id>, editing: RwSignal<Option<Option<Id>>>) -> impl IntoView {
    let s = store();
    let current = move || role.and_then(|id| s.space(space).and_then(|sp| sp.roles.into_iter().find(|r| r.id == id)));
    let everyone = move || s.space(space).map_or(0, |sp| sp.everyone_permissions);
    let tab = RwSignal::new(if role.is_some() { "display" } else { "permissions" });
    let name = RwSignal::new(String::new());
    let color = RwSignal::new(String::new());
    let emoji = RwSignal::new(String::new());
    let hoist = RwSignal::new(false);
    let perms = RwSignal::new(0u64);
    let reset = move || {
        match current() {
            Some(r) => {
                name.set(r.name);
                color.set(r.color);
                emoji.set(r.emoji);
                hoist.set(r.hoist);
                perms.set(r.permissions);
            }
            None => perms.set(everyone()),
        }
    };
    reset();
    // The role was deleted (by someone else): back to the list.
    Effect::new(move |_| {
        if role.is_some() && current().is_none() {
            editing.set(None);
        }
    });
    let locked = move || !s.can(Some(space), perm::MANAGE_ROLES) || current().is_some_and(|r| r.position >= s.rank(space, s.me_id()));
    let mine = move || s.perms(Some(space));
    let dirty = move || match current() {
        Some(r) => r.name != name.get() || r.color != color.get() || r.emoji != emoji.get() || r.hoist != hoist.get() || r.permissions != perms.get(),
        None => role.is_none() && everyone() != perms.get(),
    };
    let saving = RwSignal::new(false);
    let save = move |_| {
        saving.set(true);
        spawn_local(async move {
            let r = match role {
                Some(id) => {
                    let body = UpdateRole {
                        name: Some(name.get_untracked()),
                        color: Some(color.get_untracked()),
                        emoji: Some(emoji.get_untracked()),
                        permissions: Some(perms.get_untracked()),
                        hoist: Some(hoist.get_untracked()),
                    };
                    api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}/roles/{id}"), &body).await
                }
                None => {
                    let body = UpdateSpace { everyone_permissions: Some(perms.get_untracked()), ..Default::default() };
                    api::call::<_, ()>("PATCH", &format!("/api/spaces/{space}"), &body).await
                }
            };
            saving.set(false);
            match r {
                Ok(()) => store().toast(tx("settings.common.saved"), false),
                Err(e) => store().error(e),
            }
        });
    };
    let holders = move || {
        let Some(id) = role else { return vec![] };
        s.space(space).map(|sp| sp.members.into_iter().filter(|m| m.roles.contains(&id)).map(|m| m.user_id).collect()).unwrap_or_default()
    };
    let others = move || {
        let Some(id) = role else { return vec![] };
        let mut v: Vec<Id> = s.space(space).map(|sp| sp.members.into_iter().filter(|m| !m.roles.contains(&id)).map(|m| m.user_id).collect()).unwrap_or_default();
        v.sort_by_cached_key(|&u| util::name_key(&s.name(u, Some(space))));
        v
    };
    let set_member = move |user: Id, add: bool| {
        let Some(id) = role else { return };
        spawn_local(async move {
            let path = format!("/api/spaces/{space}/members/{user}/roles/{id}");
            if let Err(e) = api::act(if add { "PUT" } else { "DELETE" }, &path).await {
                store().error(e);
            }
        });
    };
    let tab_btn = move |id: &'static str, label: &'static str| view! {
        <button class:active=move || tab.get() == id on:click=move |_| tab.set(id)>{move || tx(label)}</button>
    };
    view! {
        <div class="role-editor">
            <button class="btn link back-link" on:click=move |_| editing.set(None)><Icon name="arrow-left" size=16/>" "{move || tx("settings.roles.back")}</button>
            <h2>{move || match role {
                None => "@everyone".to_string(),
                Some(_) => i18n::text("settings.roles.edit_title", &[("name", &name.get())]),
            }}</h2>
            {move || locked().then(|| view! { <p class="muted small"><Icon name="lock" size=14/>" "{move || tx("settings.roles.locked")}</p> })}
            <div class="tabs editor-tabs">
                {role.is_some().then(|| tab_btn("display", "settings.roles.tab_display"))}
                {tab_btn("permissions", "settings.roles.tab_perms")}
                {role.is_some().then(|| view! { <button class:active=move || tab.get() == "members" on:click=move |_| tab.set("members")>{move || i18n::text("settings.roles.tab_members", &[("count", &holders().len().to_string())])}</button> })}
            </div>
            <fieldset class="plain" disabled=locked>
            {move || match tab.get() {
                "display" => view! {
                    <label>{move || tx("settings.roles.name")}<input class="wide-input" maxlength="100" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e))/></label>
                    <h3>{move || tx("settings.roles.colour")}</h3>
                    <p class="muted small">{move || tx("settings.roles.colour_hint")}</p>
                    <div class="tile-row">
                        <button class="accent-dot no-colour" title=move || tx("settings.roles.no_colour") class:active=move || color.get().is_empty() on:click=move |_| color.set(String::new())></button>
                        {ROLE_COLORS.into_iter().map(|c| view! {
                            <button class="accent-dot" title=c style:background=c class:active=move || color.get() == c on:click=move |_| color.set(c.into())></button>
                        }).collect_view()}
                        <input type="color" class="colour-input" title=move || tx("settings.roles.any_colour") prop:value=move || super::members::role_swatch(&color.get())
                            on:input=move |e| color.set(event_target_value(&e))/>
                    </div>
                    <h3>{move || tx("settings.roles.icon")}</h3>
                    <div class="tile-row">
                        <input class="wide-input emoji-input" maxlength="8" placeholder=move || tx("settings.roles.icon_none") prop:value=move || emoji.get() on:input=move |e| emoji.set(event_target_value(&e))/>
                        {ROLE_EMOJI.into_iter().map(|e| view! {
                            <button class="emoji-pick" class:active=move || emoji.get() == e on:click=move |_| emoji.set(if emoji.get_untracked() == e { String::new() } else { e.into() })>{e}</button>
                        }).collect_view()}
                    </div>
                    {switch(|| tx("settings.roles.hoist"), || tx("settings.roles.hoist_hint"), move || hoist.get(), move |on| hoist.set(on))}
                }.into_any(),
                "members" => view! {
                    <div class="row gap">
                        <select class="grow" on:change=move |e| {
                            if let Ok(u) = event_target_value(&e).parse::<Id>() { set_member(u, true); }
                            reset_picker(&e);
                        }>
                            <option value="" selected=true>{move || tx("settings.roles.add_member")}</option>
                            {move || others().into_iter().map(|u| view! { <option value=u.to_string()>{s.name(u, Some(space))}</option> }).collect_view()}
                        </select>
                    </div>
                    {move || holders().into_iter().map(|u| view! {
                        <div class="member-line">
                            <Avatar user=u size=32 space=Some(space)/>
                            <div class="grow">{move || s.name(u, Some(space))}</div>
                            <button class="icon-btn" title=move || tx("settings.roles.remove_member") on:click=move |_| set_member(u, false)><Icon name="x" size=16/></button>
                        </div>
                    }).collect_view()}
                    {move || holders().is_empty().then(|| view! { <p class="muted">{move || tx("settings.roles.nobody")}</p> })}
                }.into_any(),
                _ => {
                    let groups = ["General", "Membership", "Text", "Voice", "Advanced"];
                    view! {
                        {role.is_none().then(|| view! { <p class="muted small">{move || tx("settings.roles.everyone_perms_hint")}</p> })}
                        {groups.into_iter().map(|g| view! {
                            <h3>{move || tx(&format!("settings.group.{}", g.to_lowercase()))}</h3>
                            {perm::LIST.into_iter().filter(|(.., group)| *group == g).filter(|(f, ..)| role.is_some() || *f != perm::ADMINISTRATOR).map(|(f, ..)| view! {
                                <label class="switch-row" class:off-limits=move || f & !mine() != 0>
                                    <div class="grow">
                                        <div class="switch-label">{move || tx(&format!("perm.{}", perm::key(f)))}</div>
                                        <div class="muted small">{move || tx(&format!("settings.perm.{}_hint", perm::key(f)))}</div>
                                    </div>
                                    <input type="checkbox" class="switch" prop:checked=move || perms.get() & f != 0
                                        disabled=move || f & !mine() != 0
                                        on:change=move |e| { let on = event_target_checked(&e); perms.update(|p| if on { *p |= f } else { *p &= !f }); }/>
                                </label>
                            }).collect_view()}
                        }).collect_view()}
                    }.into_any()
                }
            }}
            </fieldset>
            <Show when=move || dirty() && tab.get() != "members">
                <div class="save-bar">
                    <span class="grow">{move || tx("settings.roles.unsaved")}</span>
                    <button class="btn link" on:click=move |_| reset()>{move || tx("settings.roles.reset")}</button>
                    <button class="btn primary" disabled=move || saving.get() on:click=save>{move || tx("settings.roles.save")}</button>
                </div>
            </Show>
        </div>
    }
}

// ---------------------------------------------------------------- channel permissions

/// A channel's (or category's) permissions: make it private and pick who sees it, or set any channel permission
/// to allow / inherit / deny for @everyone, a role or a member. Changes apply at once.
#[component]
pub fn ChannelPermissions(channel: Id) -> impl IntoView {
    let s = store();
    let Some(space) = s.channel(channel).and_then(|c| c.space_id) else {
        return view! { <p class="muted">{move || tx("settings.chan.no_dm_perms")}</p> }.into_any();
    };
    let category = s.channel(channel).is_some_and(|c| c.kind == ChannelKind::Category);
    let sp = move || s.space(space);
    let ch = move || s.channel(channel);
    let selected = RwSignal::new(space);
    let extra = RwSignal::new(Vec::<Id>::new());
    let mine = move || s.chan_perms(channel);
    let ow = move |target: Id| ch().and_then(|c| c.overwrites.into_iter().find(|o| o.id == target));
    let kind_of = move |target: Id| {
        if target == space || sp().is_some_and(|x| x.roles.iter().any(|r| r.id == target)) { OverwriteKind::Role } else { OverwriteKind::Member }
    };
    let label = move |target: Id| -> String {
        if target == space {
            "@everyone".into()
        } else if let Some(r) = sp().and_then(|x| x.roles.into_iter().find(|r| r.id == target)) {
            r.name
        } else {
            s.name(target, Some(space))
        }
    };
    // Sent one after another: making it private keeps your own access first, or you'd be locked out mid-way.
    let send = move |changes: Vec<(Id, u64, u64)>| {
        spawn_local(async move {
            for (target, allow, deny) in changes {
                let body = SetOverwrite { kind: Some(kind_of(target)), allow, deny };
                if let Err(e) = api::call::<_, ()>("PUT", &format!("/api/channels/{channel}/permissions/{target}"), &body).await {
                    store().error(e);
                    return;
                }
            }
        });
    };
    let bits = move |target: Id| ow(target).map_or((0, 0), |o| (o.allow, o.deny));
    let private = move || s.is_private(channel);
    let set_private = move |on: bool| {
        let (a, d) = bits(space);
        let mut changes = vec![];
        if on && !s.can(Some(space), perm::ADMINISTRATOR) {
            let me = s.me_id();
            let (ma, md) = bits(me);
            changes.push((me, ma | perm::VIEW_CHANNEL, md & !perm::VIEW_CHANNEL));
        }
        changes.push((space, a & !perm::VIEW_CHANNEL, if on { d | perm::VIEW_CHANNEL } else { d & !perm::VIEW_CHANNEL }));
        send(changes);
    };
    let let_in = move |target: Id, on: bool| {
        let (a, d) = bits(target);
        send(vec![(target, if on { a | perm::VIEW_CHANNEL } else { a & !perm::VIEW_CHANNEL }, d & !perm::VIEW_CHANNEL)]);
    };
    // Targets with an override, @everyone first, roles by rank, then members.
    let targets = move || {
        let Some(x) = sp() else { return vec![] };
        let set: Vec<Id> = ch().map(|c| c.overwrites.iter().map(|o| o.id).collect()).unwrap_or_default();
        let mut out = vec![space];
        out.extend(x.roles.iter().map(|r| r.id).filter(|r| set.contains(r) || extra.with(|e| e.contains(r))));
        out.extend(x.members.iter().map(|m| m.user_id).filter(|u| set.contains(u) || extra.with(|e| e.contains(u))));
        out
    };
    let addable = move |exclude: Vec<Id>| -> Vec<(Id, String)> {
        let Some(x) = sp() else { return vec![] };
        let mut v: Vec<(Id, String)> = x.roles.iter().filter(|r| !exclude.contains(&r.id)).map(|r| (r.id, i18n::text("settings.chan.role_opt", &[("name", &r.name)]))).collect();
        let mut people: Vec<(Id, String)> = x.members.iter().map(|m| m.user_id).filter(|u| !exclude.contains(u)).map(|u| (u, s.name(u, Some(space)))).collect();
        people.sort_by_cached_key(|(_, n)| util::name_key(n));
        v.extend(people);
        v
    };
    let allowed_in = move || targets().into_iter().filter(|&t| t != space && bits(t).0 & perm::VIEW_CHANNEL != 0).collect::<Vec<_>>();
    view! {
        <div class="settings">
            <nav class="settings-nav">
                <div class="settings-group ellipsis">{move || ch().map(|c| upper(&if category { c.name.clone() } else { format!("#{}", c.name) }, crate::i18n::current())).unwrap_or_default()}</div>
                <div class="settings-group">{move || upper(&tx("settings.chan.targets"), i18n::current())}</div>
                {move || targets().into_iter().map(|t| view! {
                    <button class:active=move || selected.get() == t on:click=move |_| selected.set(t)>
                        {if kind_of(t) == OverwriteKind::Role { view! { <Icon name="shield" size=14/> }.into_any() } else { view! { <Icon name="members" size=14/> }.into_any() }}
                        " "{label(t)}
                    </button>
                }).collect_view()}
                <select class="add-target" on:change=move |e| {
                    if let Ok(t) = event_target_value(&e).parse::<Id>() {
                        extra.update(|x| x.push(t));
                        selected.set(t);
                    }
                    reset_picker(&e);
                }>
                    <option value="" selected=true>{move || tx("settings.chan.add_target")}</option>
                    {move || addable(targets()).into_iter().map(|(id, n)| view! { <option value=id.to_string()>{n}</option> }).collect_view()}
                </select>
            </nav>
            <section class="settings-body scroll">
                <button class="settings-close icon-btn" title=move || tx("settings.close") on:click=|_| store().modal.set(None)><Icon name="x"/></button>
                <h2>{move || tx("settings.roles.tab_perms")}</h2>
                <p class="muted">{move || tx(if category { "settings.chan.category_hint" } else { "settings.chan.channel_hint" })}</p>
                {switch(move || tx(if category { "settings.chan.private_category" } else { "settings.chan.private_channel" }),
                    || tx("settings.chan.private_hint"),
                    private, set_private)}
                <Show when=private>
                    <h3>{move || tx("settings.chan.who_sees")}</h3>
                    <div class="role-chips">
                        {move || allowed_in().into_iter().map(|t| view! {
                            <span class="role-chip">
                                {if kind_of(t) == OverwriteKind::Role { view! { <Icon name="shield" size=12/> }.into_any() } else { view! { <Icon name="members" size=12/> }.into_any() }}
                                <span>{label(t)}</span>
                                <button class="chip-x" title=move || tx("settings.chan.take_away") on:click=move |_| let_in(t, false)>"×"</button>
                            </span>
                        }).collect_view()}
                        {move || allowed_in().is_empty().then(|| view! { <span class="muted small">{move || tx("settings.chan.nobody_yet")}</span> })}
                    </div>
                    <select class="wide-input add-viewer" on:change=move |e| {
                        if let Ok(t) = event_target_value(&e).parse::<Id>() { let_in(t, true); }
                        reset_picker(&e);
                    }>
                        <option value="" selected=true>{move || tx("settings.chan.let_in")}</option>
                        {move || addable(allowed_in()).into_iter().map(|(id, n)| view! { <option value=id.to_string()>{n}</option> }).collect_view()}
                    </select>
                </Show>
                <h3>{move || i18n::text("settings.chan.advanced", &[("name", &label(selected.get()))])}</h3>
                <p class="muted small">{move || tx("settings.chan.legend")}</p>
                {perm::LIST.into_iter().filter(|(f, ..)| f & perm::CHANNEL != 0).map(|(f, ..)| {
                    let state = move || {
                        let (a, d) = bits(selected.get());
                        if a & f != 0 { 1 } else if d & f != 0 { -1 } else { 0 }
                    };
                    let pick = move |v: i8| {
                        let t = selected.get_untracked();
                        let (a, d) = bits(t);
                        let (a, d) = (a & !f, d & !f);
                        send(vec![(t, if v == 1 { a | f } else { a }, if v == -1 { d | f } else { d })]);
                    };
                    let off_limits = move || f & !mine() != 0;
                    view! {
                        <div class="perm-row" class:off-limits=off_limits>
                            <div class="grow">
                                <div class="switch-label">{move || tx(&format!("perm.{}", perm::key(f)))}</div>
                                <div class="muted small">{move || tx(&format!("settings.perm.{}_hint", perm::key(f)))}</div>
                            </div>
                            <div class="tri">
                                <button class="deny" title=move || tx("settings.chan.deny") class:active=move || state() == -1 disabled=off_limits on:click=move |_| pick(-1)><Icon name="x" size=16/></button>
                                <button class="inherit" title=move || tx("settings.chan.inherit") class:active=move || state() == 0 disabled=off_limits on:click=move |_| pick(0)>"/"</button>
                                <button class="allow" title=move || tx("settings.chan.allow") class:active=move || state() == 1 disabled=off_limits on:click=move |_| pick(1)><Icon name="check" size=16/></button>
                            </div>
                        </div>
                    }
                }).collect_view()}
            </section>
        </div>
    }
    .into_any()
}

/// "Add …" pickers go back to their prompt after a choice (the list under them changes).
fn reset_picker(e: &leptos::ev::Event) {
    event_target::<web_sys::HtmlSelectElement>(e).set_value("");
}

/// A report's outcome as the server records it (`dismissed`, `deleted`, `suspended`), in the language shown; anything else stays as is.
fn resolution_label(raw: &str) -> String {
    let key = format!("settings.reports.res_{raw}");
    laklak_proto::i18n::text("en", &key, &[]).map_or_else(|| raw.to_string(), |_| i18n::text(&key, &[]))
}
