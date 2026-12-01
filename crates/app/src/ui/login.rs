//! Sign-in: pick a server, then Nextcloud, an existing Laklak account, or a new one.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use leptos::task::spawn_local;
use laklak_proto::*;

use super::icons::{Icon, Wordmark};
use super::settings::own_name;
use crate::i18n::{self, t, t_string, use_i18n};
use crate::{api, desktop, gateway, util};

/// An error held in a signal: "i18n:key" is one of ours, translated when drawn so a language switch re-renders it;
/// anything else is server text and shown as is.
fn shown(e: &str) -> String {
    match e.strip_prefix("i18n:") {
        Some(key) => i18n::text(key, &[]),
        None => e.to_string(),
    }
}

fn device_name() -> String {
    let ua = util::window().navigator().user_agent().unwrap_or_default();
    let os = if ua.contains("Android") {
        "Android"
    } else if ua.contains("iPhone") || ua.contains("iPad") {
        "iOS"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Mac") {
        "macOS"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        "Unknown OS"
    };
    let app = match (desktop::is_tauri(), ua.contains("Android")) {
        (true, true) => "Laklak for Android",
        (true, false) => "Laklak Desktop",
        _ => "Laklak Web",
    };
    format!("{app} on {os}")
}

/// Signed in: remember it, accept a pending invite (`accept`: sign-up already used it; Nextcloud sign-ins skip the
/// sign-up form), go online. `invite` is the link or code as given: an Invite to voice link's `?channel=` (or the
/// address bar's) opens that channel.
fn finish(auth: AuthResp, on_done: Callback<()>, invite: String, accept: bool) {
    util::storage_set("laklak.token", &auth.token);
    util::storage_set("laklak.server", &api::server());
    api::set_token(Some(auth.token));
    desktop::request_notification_permission();
    spawn_local(async move {
        let code = invite_code(&invite);
        if !code.is_empty() {
            // An Invite to voice link: the address becomes that channel's, which opens once ready.
            let channel = util::invite_channel(&invite)
                .or_else(|| util::window().location().search().ok().and_then(|q| util::invite_channel(&q)));
            let mut space = None;
            if accept
                && let Ok(sp) = api::call::<_, Space>("POST", &format!("/api/invites/{}", api::enc(&code)), &serde_json::json!({})).await
            {
                util::storage_set("laklak.space", &sp.id.to_string());
                space = Some(sp.id);
            }
            let mut to = format!("{}/", api::default_server());
            if let Some(ch) = channel {
                // Only the channel counts when it opens (`util::take_channel_path`).
                to = format!("{to}channels/{}/{ch}", space.map_or("@me".to_string(), |s| s.to_string()));
            }
            let _ = util::window().history().map(|h| h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&to)));
        }
        gateway::connect();
        on_done.run(());
    });
}

/// "https://chat.example.com/invite/AbC123" or just "AbC123".
fn invite_code(s: &str) -> String {
    s.trim().split('?').next().unwrap_or("").trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
}

/// What people put in "Server address": the address with or without `https://`, or a link they got from that server.
/// An invite link also fills in the invite (people paste the link they were sent), keeping an Invite to voice link's
/// `?channel=` for `finish`; a channel link gives its server.
fn server_address(input: &str) -> (String, Option<String>) {
    let s = input.trim();
    let s = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    if let Some((base, rest)) = s.split_once("/invite/") {
        let code = invite_code(rest);
        let invite = match rest.split_once('?') {
            Some((_, query)) if !code.is_empty() => format!("{code}?{query}"),
            _ => code,
        };
        return (base.trim_end_matches('/').into(), (!invite.is_empty()).then_some(invite));
    }
    let base = s.split_once("/channels/").map_or(s.as_str(), |(b, _)| b);
    (base.trim_end_matches('/').into(), None)
}

#[component]
pub fn Login(on_done: Callback<()>) -> impl IntoView {
    let i18n = use_i18n();
    let in_app = desktop::is_tauri();
    let server = RwSignal::new(util::storage_get("laklak.server").unwrap_or_else(api::default_server));
    let editing_server = RwSignal::new(in_app && server.get_untracked().is_empty());
    let info = RwSignal::new(None::<ServerInfo>);
    let info_error = RwSignal::new(None::<String>);
    let mode_register = RwSignal::new(false);
    let username = RwSignal::new(String::new());
    let display = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let invite = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let nc_waiting = RwSignal::new(None::<NcLoginStart>);
    let show_local = RwSignal::new(false);
    let show_pw = RwSignal::new(false);
    let email = RwSignal::new(String::new());
    // Forgot password: 0 = not now, 1 = ask for a code, 2 = enter the code and a new password.
    let forgot = RwSignal::new(0u8);
    let code = RwSignal::new(String::new());
    let new_pw = RwSignal::new(String::new());
    let show_new = RwSignal::new(false);
    // Open sign-up confirms the e-mail address: `Some` once the server e-mailed a code (the field shows).
    let email_code = RwSignal::new(None::<String>);
    let email_code_ref = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if email_code.with(Option::is_some)
            && let Some(el) = email_code_ref.get()
        {
            let _ = el.focus();
        }
    });
    // The account has two-factor sign-in on: the server asked for the authenticator code.
    let totp_needed = RwSignal::new(false);
    let totp = RwSignal::new(String::new());
    let totp_ref = NodeRef::<leptos::html::Input>::new();
    // The field appears after the password was sent: put the cursor in it.
    Effect::new(move |_| {
        if totp_needed.get()
            && let Some(el) = totp_ref.get()
        {
            let _ = el.focus();
        }
    });
    let totp_field = move || {
        view! {
            <Show when=move || totp_needed.get()>
                <label><span>{t!(i18n, login.code_label)}" " <span class="muted">{t!(i18n, login.code_hint)}</span></span>
                    <input required=true node_ref=totp_ref autocomplete="one-time-code" autocapitalize="none" spellcheck="false"
                        maxlength="20" placeholder="123 456"
                        prop:value=move || totp.get() on:input=move |e| totp.set(event_target_value(&e))/>
                </label>
            </Show>
        }
    };
    // A 401 that asks for the code: show the field (no error yet); anything else is an error.
    let auth_error = move |e: api::Error| {
        if e.code.as_deref() == Some("totp_required") {
            totp_needed.set(true);
            error.set(None);
        } else if e.code.as_deref() == Some("email_code_sent") {
            email_code.set(Some(String::new()));
            error.set(None);
        } else {
            error.set(Some(e.message));
        }
    };
    let email_reset = move || info.get().is_some_and(|i| i.email_reset);
    // New accounts confirm their address (not the first: it sets the server up).
    let email_confirm = move || info.get().is_some_and(|i| i.email_confirm && !i.first_run);
    // Came with an invite to a server that lets invited people make a Laklak account.
    let can_join_without_nc = move || {
        !invite.get().is_empty() && info.get().is_some_and(|i| i.registration != Registration::Closed)
    };

    // Accept an invite link from the address bar (web: /invite/CODE).
    let path = util::window().location().pathname().unwrap_or_default();
    if let Some(code) = path.split("/invite/").nth(1).filter(|c| !c.is_empty()) {
        invite.set(code.to_string());
        mode_register.set(true);
    }

    let load_info = move || {
        let base = server.get_untracked();
        api::set_server(&base);
        info.set(None);
        info_error.set(None);
        spawn_local(async move {
            match api::get::<ServerInfo>("/api/info").await {
                Ok(i) => {
                    if i.first_run {
                        mode_register.set(true);
                    }
                    info.set(Some(i));
                    editing_server.set(false);
                }
                Err(e) => {
                    info_error.set(Some(if e.status == 0 { "i18n:login.err_no_server".to_string() } else { e.message }));
                    editing_server.set(true);
                }
            }
        });
    };
    if !editing_server.get_untracked() {
        load_info();
    }

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        error.set(None);
        busy.set(true);
        let register = mode_register.get_untracked();
        spawn_local(async move {
            let r: Result<AuthResp, api::Error> = if register {
                let body = RegisterReq {
                    username: laklak_proto::username_key(&username.get_untracked()),
                    password: password.get_untracked(),
                    display_name: Some(display.get_untracked()).filter(|d| !d.trim().is_empty()),
                    invite: Some(invite_code(&invite.get_untracked())).filter(|c| !c.is_empty()),
                    device: Some(device_name()),
                    email: Some(email.get_untracked()).filter(|e| !e.trim().is_empty()),
                    email_code: email_code.get_untracked().filter(|c| !c.trim().is_empty()),
                    lang: Some(i18n::current().into()),
                };
                api::call("POST", "/api/auth/register", &body).await
            } else {
                let body = LoginReq {
                    username: laklak_proto::username_key(&username.get_untracked()),
                    password: password.get_untracked(),
                    device: Some(device_name()),
                    totp: Some(totp.get_untracked()).filter(|t| totp_needed.get_untracked() && !t.trim().is_empty()),
                };
                api::call("POST", "/api/auth/login", &body).await
            };
            busy.set(false);
            match r {
                Ok(auth) => {
                    // Sign-up already used the invite; a sign-in still has to accept it.
                    finish(auth, on_done, invite.get_untracked(), !register);
                }
                Err(e) => auth_error(e),
            }
        });
    };

    let forgot_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        error.set(None);
        busy.set(true);
        let step = forgot.get_untracked();
        spawn_local(async move {
            let login = username.get_untracked().trim().to_string();
            if step == 1 {
                let r = api::call::<_, ()>("POST", "/api/auth/forgot", &ForgotPassword { login, lang: Some(i18n::current().into()) }).await;
                busy.set(false);
                match r {
                    Ok(()) => {
                        code.set(String::new());
                        forgot.set(2);
                    }
                    Err(e) => error.set(Some(e.message)),
                }
            } else {
                let body = ResetWithCode {
                    login,
                    code: code.get_untracked(),
                    new_password: new_pw.get_untracked(),
                    device: Some(device_name()),
                    totp: Some(totp.get_untracked()).filter(|t| totp_needed.get_untracked() && !t.trim().is_empty()),
                };
                let r = api::call::<_, AuthResp>("POST", "/api/auth/reset", &body).await;
                busy.set(false);
                match r {
                    Ok(auth) => {
                        forgot.set(0);
                        finish(auth, on_done, invite.get_untracked(), true);
                    }
                    Err(e) => auth_error(e),
                }
            }
        });
    };
    let open_forgot = move |e: leptos::ev::MouseEvent| {
        e.prevent_default();
        error.set(None);
        forgot.set(1);
    };
    let back = move |e: leptos::ev::MouseEvent| {
        e.prevent_default();
        error.set(None);
        forgot.set(0);
    };

    let nextcloud = move |_| {
        error.set(None);
        busy.set(true);
        spawn_local(async move {
            match api::call::<_, NcLoginStart>("POST", "/api/auth/nextcloud", &serde_json::json!({})).await {
                Ok(start) => {
                    desktop::open_url(&start.login_url);
                    let flow = start.flow.clone();
                    nc_waiting.set(Some(start));
                    busy.set(false);
                    // Poll until approved, cancelled, or the 20-minute flow expires.
                    for _ in 0..600 {
                        gloo_timers::future::TimeoutFuture::new(2000).await;
                        if nc_waiting.get_untracked().is_none_or(|w| w.flow != flow) {
                            return;
                        }
                        let body = NcLoginPoll { flow: flow.clone(), device: Some(device_name()) };
                        match api::call::<_, Option<AuthResp>>("POST", "/api/auth/nextcloud/poll", &body).await {
                            Ok(Some(auth)) => {
                                nc_waiting.set(None);
                                finish(auth, on_done, invite.get_untracked(), true);
                                return;
                            }
                            Ok(None) => {}
                            Err(e) if e.status != 0 => {
                                nc_waiting.set(None);
                                error.set(Some(e.message));
                                return;
                            }
                            Err(_) => {}
                        }
                    }
                    nc_waiting.set(None);
                    error.set(Some("i18n:login.err_nc_expired".into()));
                }
                Err(e) => {
                    busy.set(false);
                    error.set(Some(e.message));
                }
            }
        });
    };

    view! {
        <div class="login">
            <div class="login-card">
                <div class="login-brand"><Wordmark/></div>
                <Show when=move || editing_server.get() fallback=move || view! {
                    <div class="login-server">
                        <div>
                            <div class="login-title">
                                {move || info.get().map(|i| if mode_register.get() && i.first_run {
                                    i18n::text("login.title_setup", &[("name", &i.name)])
                                } else if mode_register.get() {
                                    i18n::text("login.title_join", &[("name", &i.name)])
                                } else {
                                    i18n::text("login.title_welcome", &[("name", &i.name)])
                                })}
                            </div>
                            <div class="login-sub">
                                {move || {
                                    let s = server.get();
                                    if s.is_empty() { util::window().location().host().unwrap_or_default() } else { s.replace("https://", "").replace("http://", "") }
                                }}
                                " · "
                                <a href="#" on:click=move |e| { e.prevent_default(); editing_server.set(true); }>{t!(i18n, login.change_server)}</a>
                            </div>
                        </div>
                    </div>
                }>
                    <form class="form" on:submit=move |e| {
                        e.prevent_default();
                        let (base, code) = server_address(&server.get_untracked());
                        server.set(base);
                        if let Some(code) = code {
                            invite.set(code);
                            mode_register.set(true);
                        }
                        load_info();
                    }>
                        <div class="login-title">{t!(i18n, login.connect_title)}</div>
                        <label>{t!(i18n, login.server_address)}
                            <input type="text" inputmode="url" autocapitalize="off" autocomplete="url" spellcheck="false"
                                placeholder=move || t_string!(i18n, login.server_placeholder) required=true autofocus=true
                                prop:value=move || server.get()
                                on:input=move |e| server.set(event_target_value(&e))/>
                        </label>
                        {move || info_error.get().map(|e| view! { <div class="form-error">{move || shown(&e)}</div> })}
                        <button class="btn primary wide" type="submit">{t!(i18n, login.next)}</button>
                    </form>
                </Show>

                <Show when=move || info.get().is_some() && !editing_server.get()>
                    {move || nc_waiting.get().map(|w| {
                        let url = w.login_url.clone();
                        view! {
                            <div class="nc-wait">
                                <div class="spinner"></div>
                                <div>{t!(i18n, login.nc_wait)}</div>
                                <div class="row">
                                    <button class="btn" on:click=move |_| desktop::open_url(&url)>{t!(i18n, login.open_again)}</button>
                                    <button class="btn link" on:click=move |_| nc_waiting.set(None)>{t!(i18n, login.cancel)}</button>
                                </div>
                            </div>
                        }
                    })}
                    <Show when=move || nc_waiting.get().is_none()>
                        {move || info.get().and_then(|i| i.nextcloud).map(|nc| {
                            let host = nc.replace("https://", "").replace("http://", "");
                            view! {
                                <button class="btn nextcloud wide" disabled=move || busy.get() on:click=nextcloud>
                                    <Icon name="cloud"/>{t!(i18n, login.nc_sign_in)}
                                </button>
                                <div class="login-hint">{move || i18n::text("login.nc_hint", &[("host", &host)])}</div>
                                // Someone arriving with an invite and no Nextcloud account goes straight to sign-up.
                                <button class="btn link" on:click=move |_| {
                                    let open = !show_local.get_untracked();
                                    show_local.set(open);
                                    if open && can_join_without_nc() { mode_register.set(true); }
                                }>
                                    {move || if show_local.get() {
                                        t_string!(i18n, login.hide_local)
                                    } else if can_join_without_nc() {
                                        t_string!(i18n, login.no_nc)
                                    } else {
                                        t_string!(i18n, login.use_local)
                                    }}
                                </button>
                            }
                        })}
                        <Show when=move || forgot.get() != 0 && (show_local.get() || info.get().is_some_and(|i| i.nextcloud.is_none()))>
                            <form class="form" on:submit=forgot_submit>
                                <div class="login-title small">{t!(i18n, login.reset_title)}</div>
                                <Show when=email_reset fallback=move || view! {
                                    <p class="login-hint left">{t!(i18n, login.no_mail)}</p>
                                }>
                                    <Show when=move || forgot.get() == 1 fallback=move || view! {
                                        <p class="login-hint left">{t!(i18n, login.code_sent)}</p>
                                        <label>{t!(i18n, login.mail_code)}
                                            <input required=true autocomplete="one-time-code" autocapitalize="characters" spellcheck="false" placeholder="XXXX-XXXX"
                                                prop:value=move || code.get() on:input=move |e| code.set(event_target_value(&e))/>
                                        </label>
                                        <label>{t!(i18n, login.new_password)}
                                            <div class="pw">
                                                <input type=super::pw_type(show_new) required=true minlength="8" autocomplete="new-password"
                                                    prop:value=move || new_pw.get() on:input=move |e| new_pw.set(event_target_value(&e))/>
                                                <super::Reveal shown=show_new/>
                                            </div>
                                        </label>
                                        {totp_field}
                                        {move || error.get().map(|e| view! { <div class="form-error">{move || shown(&e)}</div> })}
                                        <button class="btn primary wide" type="submit" disabled=move || busy.get()>{t!(i18n, login.set_password)}</button>
                                        <a href="#" class="small" on:click=move |e| { e.prevent_default(); error.set(None); forgot.set(1); }>{t!(i18n, login.new_code)}</a>
                                    }>
                                        <p class="login-hint left">{t!(i18n, login.will_mail)}</p>
                                        <label>{t!(i18n, login.username_or_email)}
                                            <input required=true autocomplete="username" autocapitalize="none" spellcheck="false"
                                                prop:value=move || username.get() on:input=move |e| username.set(event_target_value(&e))/>
                                        </label>
                                        {move || error.get().map(|e| view! { <div class="form-error">{move || shown(&e)}</div> })}
                                        <button class="btn primary wide" type="submit" disabled=move || busy.get()>{t!(i18n, login.mail_me)}</button>
                                    </Show>
                                </Show>
                                <a href="#" class="small" on:click=back>{t!(i18n, login.back)}</a>
                            </form>
                        </Show>
                        <Show when=move || forgot.get() == 0 && (show_local.get() || info.get().is_some_and(|i| i.nextcloud.is_none()))>
                            <form class="form" on:submit=submit>
                                <div class="tabs">
                                    <button type="button" class:active=move || !mode_register.get() on:click=move |_| mode_register.set(false)>{t!(i18n, login.sign_in)}</button>
                                    <button type="button" class:active=move || mode_register.get()
                                        disabled=move || info.get().is_some_and(|i| i.registration == Registration::Closed && !i.first_run)
                                        on:click=move |_| mode_register.set(true)>{t!(i18n, login.create_account)}</button>
                                </div>
                                // Accounts with an e-mail address can sign in with it too.
                                <label>{move || if !mode_register.get() && email_reset() { t_string!(i18n, login.username_or_email) } else { t_string!(i18n, login.username) }}
                                    <input autocomplete="username" autocapitalize="none" spellcheck="false" required=true minlength="2"
                                        maxlength=move || if mode_register.get() { "32" } else { "254" }
                                        prop:value=move || username.get() on:input=move |e| username.set(event_target_value(&e))/>
                                </label>
                                <Show when=move || mode_register.get()>
                                    <label><span>{t!(i18n, login.display_name)}" " <span class="muted">{t!(i18n, login.optional)}</span></span>
                                        <input maxlength="100" prop:value=move || display.get() on:input=move |e| display.set(event_target_value(&e))/>
                                    </label>
                                </Show>
                                <Show when=move || mode_register.get() && email_reset()>
                                    <label><span>{t!(i18n, login.email)}" " <span class="muted">{move || if email_confirm() {
                                        t_string!(i18n, login.email_confirm)
                                    } else {
                                        t_string!(i18n, login.email_optional)
                                    }}</span></span>
                                        <input type="email" maxlength="254" autocomplete="email" autocapitalize="none" spellcheck="false"
                                            required=email_confirm
                                            prop:value=move || email.get() on:input=move |e| { email.set(event_target_value(&e)); email_code.set(None); }/>
                                    </label>
                                </Show>
                                <label>{t!(i18n, login.password)}
                                    <div class="pw">
                                        <input type=super::pw_type(show_pw) required=true minlength=move || if mode_register.get() { "8" } else { "1" }
                                            autocomplete=move || if mode_register.get() { "new-password" } else { "current-password" }
                                            prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e))/>
                                        <super::Reveal shown=show_pw/>
                                    </div>
                                </label>
                                <Show when=move || mode_register.get() && email_code.with(Option::is_some)>
                                    <p class="login-hint left">{t!(i18n, login.mailed_code)}</p>
                                    <label><span>{t!(i18n, login.mail_code)}" " <span class="muted">{t!(i18n, login.mail_code_empty)}</span></span>
                                        <input node_ref=email_code_ref autocomplete="one-time-code" autocapitalize="characters" spellcheck="false" placeholder="XXXX-XXXX"
                                            prop:value=move || email_code.get().unwrap_or_default() on:input=move |e| email_code.set(Some(event_target_value(&e)))/>
                                    </label>
                                </Show>
                                <Show when=move || !mode_register.get()>
                                    {totp_field}
                                    <a href="#" class="forgot-link" on:click=open_forgot>{t!(i18n, login.forgot)}</a>
                                </Show>
                                <Show when=move || mode_register.get() && info.get().is_some_and(|i| i.registration == Registration::Invite && !i.first_run)>
                                    <label>{t!(i18n, login.invite)}
                                        <input required=true placeholder="https://…/invite/AbC123" prop:value=move || invite.get()
                                            on:input=move |e| invite.set(event_target_value(&e))/>
                                    </label>
                                </Show>
                                <Show when=move || mode_register.get() && info.get().is_some_and(|i| i.first_run)>
                                    <div class="login-hint">{t!(i18n, login.first_run)}</div>
                                </Show>
                                {move || error.get().map(|e| view! { <div class="form-error">{move || shown(&e)}</div> })}
                                <button class="btn primary wide" type="submit" disabled=move || busy.get()>
                                    {move || if busy.get() { t_string!(i18n, login.busy) } else if mode_register.get() { t_string!(i18n, login.create_account) } else { t_string!(i18n, login.sign_in) }}
                                </button>
                            </form>
                        </Show>
                        {move || (!show_local.get() && info.get().is_some_and(|i| i.nextcloud.is_some())).then(|| error.get().map(|e| view! { <div class="form-error">{move || shown(&e)}</div> }))}
                    </Show>
                </Show>
            </div>
            <LangSwitch/>
        </div>
    }
}

/// A small globe pill under the card: the language shown, opening a menu with the same four choices as Settings.
/// Signed out the choice only lives on this device; "Device language" goes back to the browser's.
#[component]
fn LangSwitch() -> impl IntoView {
    let i18n = use_i18n();
    let open = RwSignal::new(false);
    let menu = NodeRef::<leptos::html::Div>::new();
    let pill = NodeRef::<leptos::html::Button>::new();
    // Device language counts as chosen while the shown language is the one the browser asks for.
    let on = move |code: &str| if code.is_empty() { i18n::current() == i18n::device_lang() } else { i18n::current() == code && i18n::device_lang() != code };
    let close = move || {
        open.set(false);
        if let Some(p) = pill.get_untracked() {
            let _ = p.focus();
        }
    };
    let items = move || -> Vec<web_sys::HtmlElement> {
        let Some(m) = menu.get_untracked() else { return vec![] };
        let Ok(all) = m.query_selector_all("[role=menuitemradio]") else { return vec![] };
        (0..all.length()).filter_map(|i| all.item(i)?.dyn_into().ok()).collect()
    };
    Effect::new(move |_| {
        if open.get() {
            request_animation_frame(move || {
                let list = items();
                if let Some(b) = list.iter().find(|b| b.get_attribute("aria-checked").as_deref() == Some("true")).or(list.first()) {
                    let _ = b.focus();
                }
            });
        }
    });
    let key = move |e: web_sys::KeyboardEvent| {
        let step: isize = match e.key().as_str() {
            "Escape" => {
                e.stop_propagation();
                close();
                return;
            }
            "ArrowDown" => 1,
            "ArrowUp" => -1,
            _ => return,
        };
        e.prevent_default();
        let list = items();
        let active = util::window().document().and_then(|d| d.active_element());
        let here = list.iter().position(|b| active.as_ref().is_some_and(|a| a == b.as_ref() as &web_sys::Element)).unwrap_or(0) as isize;
        if let Some(next) = list.get((here + step).rem_euclid(list.len().max(1) as isize) as usize) {
            let _ = next.focus();
        }
    };
    view! {
        <div class="lang-switch" on:keydown=key>
            <Show when=move || open.get()>
                <div class="pm-backdrop" on:click=move |_| open.set(false)></div>
                <div class="lang-menu" role="menu" node_ref=menu aria-label=move || t_string!(i18n, lang.title)>
                    {["", "tr", "en", "de"].into_iter().map(|code| view! {
                        <button type="button" role="menuitemradio" class="lang-mi" class:on=move || on(code)
                            aria-checked=move || on(code).to_string()
                            on:click=move |_| { i18n::pick(code); close(); }>
                            <span class="grow">
                                {move || if code.is_empty() { t_string!(i18n, lang.device) } else { own_name(code) }}
                                {code.is_empty().then(|| view! { <span class="muted small">{move || format!(" · {}", own_name(i18n::device_lang()))}</span> })}
                                {(code == "de").then(|| view! { <span class="lang-beta">{t!(i18n, lang.beta)}</span> })}
                            </span>
                            {move || on(code).then(|| view! { <Icon name="check" size=16/> })}
                        </button>
                    }).collect_view()}
                </div>
            </Show>
            <button type="button" class="lang-pill" node_ref=pill aria-haspopup="menu" aria-expanded=move || open.get().to_string()
                aria-label=move || i18n::text("lang.label", &[("name", own_name(i18n::current()))])
                on:click=move |_| open.update(|o| *o = !*o)>
                <Icon name="globe" size=18/>{move || own_name(i18n::current())}<Icon name="chevron" size=14/>
            </button>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::{invite_code, server_address};

    #[test]
    fn server_addresses() {
        let s = |base: &str, code: Option<&str>| (base.to_string(), code.map(String::from));
        assert_eq!(server_address(" circuit-biscuit.com/natter/ "), s("https://circuit-biscuit.com/natter", None));
        assert_eq!(server_address("https://chat.example.com/natter/invite/PyRNxbSW"), s("https://chat.example.com/natter", Some("PyRNxbSW")));
        assert_eq!(server_address("chat.example.com/invite/abc/"), s("https://chat.example.com", Some("abc")));
        assert_eq!(server_address("chat.example.com/invite/abc?channel=22"), s("https://chat.example.com", Some("abc?channel=22")));
        assert_eq!(invite_code("abc?channel=22"), "abc");
        assert_eq!(server_address("http://localhost:8080/channels/1/2"), s("http://localhost:8080", None));
    }
}
