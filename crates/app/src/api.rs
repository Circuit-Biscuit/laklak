//! REST client over `fetch`. The server URL and token live here, outside the reactive graph.

use std::cell::RefCell;

use laklak_proto::{ApiError, Attachment};
use serde::{Serialize, de::DeserializeOwned};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, Response};

thread_local! {
    static CONF: RefCell<(String, Option<String>)> = const { RefCell::new((String::new(), None)) };
}

/// Server base URL without trailing slash; "" means the page's own origin.
pub fn set_server(base: &str) {
    CONF.with(|c| c.borrow_mut().0 = base.trim().trim_end_matches('/').to_string());
}

/// Where the web app was served from (works under a sub-path like `/laklak/`); empty in the desktop app,
/// which asks for a server address instead.
pub fn default_server() -> String {
    if crate::desktop::is_tauri() {
        return String::new();
    }
    crate::util::window()
        .document()
        .and_then(|d| d.base_uri().ok().flatten())
        .map(|b| b.trim_end_matches('/').to_string())
        .unwrap_or_default()
}

pub fn server() -> String {
    CONF.with(|c| c.borrow().0.clone())
}

pub fn set_token(token: Option<String>) {
    CONF.with(|c| c.borrow_mut().1 = token);
}

pub fn token() -> Option<String> {
    CONF.with(|c| c.borrow().1.clone())
}

/// Absolute URL for a server path such as `/files/...` (avatars, attachments).
pub fn url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") || path.starts_with("blob:") {
        path.to_string()
    } else {
        format!("{}{}", server(), path)
    }
}

/// WebSocket URL of the gateway. With `identify` the token goes in the first frame instead (servers that say
/// `gateway_identify`), so it never shows up in a URL or a proxy's log.
pub fn gateway_url(identify: bool) -> String {
    let base = server();
    let base = if base.is_empty() { crate::util::window().location().origin().unwrap_or_default() } else { base };
    let ws = base.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
    if identify { format!("{ws}/gateway") } else { format!("{ws}/gateway?token={}", token().unwrap_or_default()) }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub status: u16,
    pub message: String,
    /// The server's `ApiError::code`, for errors the app acts on (`totp_required`).
    pub code: Option<String>,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn js_err(e: JsValue) -> Error {
    // The browser's own (English) text only goes to the console.
    web_sys::console::warn_1(&e);
    Error { status: 0, message: error_text(crate::i18n::current(), 0, None), code: None }
}

async fn send(method: &str, path: &str, body: Option<JsValue>, headers: &[(&str, &str)]) -> Result<Response, Error> {
    let init = RequestInit::new();
    init.set_method(method);
    let h = Headers::new().map_err(js_err)?;
    if let Some(t) = token() {
        h.set("Authorization", &format!("Bearer {t}")).map_err(js_err)?;
    }
    for (k, v) in headers {
        h.set(k, v).map_err(js_err)?;
    }
    init.set_headers(&h);
    if let Some(b) = body {
        init.set_body(&b);
    }
    let req = Request::new_with_str_and_init(&url(path), &init).map_err(js_err)?;
    let resp: Response = JsFuture::from(crate::util::window().fetch_with_request(&req))
        .await
        .map_err(js_err)?
        .unchecked_into();
    if resp.ok() {
        return Ok(resp);
    }
    let status = resp.status();
    let text = match resp.text() {
        Ok(p) => JsFuture::from(p).await.ok().and_then(|v| v.as_string()).unwrap_or_default(),
        Err(_) => String::new(),
    };
    let parsed = serde_json::from_str::<ApiError>(&text).ok();
    let code = parsed.as_ref().and_then(|e| e.code.clone());
    let message = error_text(crate::i18n::current(), status, parsed.as_ref());
    if status == 401 && token().is_some() {
        crate::store::session_expired();
    }
    Err(Error { status, message, code })
}

/// What to show for a failed request: the server's code translated, else its English text, else a fallback by status.
/// Stored as a string, so it stays in the language it had when the request failed.
pub fn error_text(lang: &str, status: u16, parsed: Option<&ApiError>) -> String {
    let t = |key: &str, args: &[(&str, &str)]| laklak_proto::i18n::text(lang, key, args);
    if let Some(e) = parsed {
        let args: Vec<(&str, &str)> = e.args.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let args = laklak_proto::i18n::fill_keys(lang, &args);
        let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if let Some(s) = e.code.as_ref().and_then(|c| t(&format!("error.{c}"), &args)) {
            return s;
        }
        if !e.error.is_empty() {
            return e.error.clone();
        }
    }
    let key = match status {
        0 => "error.network",
        401 => "error.session_ended",
        413 => "error.too_large",
        429 => "error.slow_down",
        _ => "error.server_status",
    };
    t(key, &[("status", &status.to_string())]).unwrap_or_default()
}

async fn parse<R: DeserializeOwned>(resp: Response) -> Result<R, Error> {
    let text = JsFuture::from(resp.text().map_err(js_err)?).await.map_err(js_err)?.as_string().unwrap_or_default();
    let text = if text.is_empty() { "null" } else { &text };
    serde_json::from_str(text).map_err(|e| {
        web_sys::console::warn_1(&format!("bad response body: {e}").into());
        Error { status: 0, message: error_text(crate::i18n::current(), 0, None), code: None }
    })
}

pub async fn get<R: DeserializeOwned>(path: &str) -> Result<R, Error> {
    parse(send("GET", path, None, &[]).await?).await
}

pub async fn call<B: Serialize, R: DeserializeOwned>(method: &str, path: &str, body: &B) -> Result<R, Error> {
    let json = serde_json::to_string(body).unwrap_or_default();
    parse(send(method, path, Some(json.into()), &[("Content-Type", "application/json")]).await?).await
}

/// Body-less request whose reply we don't need (PUT reaction, DELETE ...).
pub async fn act(method: &str, path: &str) -> Result<(), Error> {
    send(method, path, None, &[]).await.map(|_| ())
}

/// Upload a file. `channel` tells the server which Nextcloud folder it belongs in.
pub async fn upload(blob: &web_sys::Blob, filename: &str, channel: Option<laklak_proto::Id>) -> Result<Attachment, Error> {
    let ty = blob.type_();
    let ty = if ty.is_empty() { "application/octet-stream".to_string() } else { ty };
    let name = js_sys::encode_uri_component(filename).as_string().unwrap_or_default();
    let ch = channel.map(|c| c.to_string()).unwrap_or_default();
    let mut headers = vec![("Content-Type", ty.as_str()), ("X-Filename", name.as_str())];
    if channel.is_some() {
        headers.push(("X-Channel-Id", ch.as_str()));
    }
    parse(send("POST", "/api/uploads", Some(blob.into()), &headers).await?).await
}

pub fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(code: &str, error: &str, args: &[(&str, &str)]) -> ApiError {
        ApiError {
            error: error.into(),
            retry_after_ms: None,
            code: Some(code.into()),
            args: args.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }

    #[test]
    fn known_code_translated() {
        let e = err("totp_wrong", "That code is wrong.", &[]);
        assert_eq!(error_text("tr", 400, Some(&e)), laklak_proto::i18n::text("tr", "error.totp_wrong", &[]).unwrap());
        assert_ne!(error_text("tr", 400, Some(&e)), "That code is wrong.");
    }

    #[test]
    fn unknown_code_falls_back() {
        assert_eq!(error_text("tr", 400, Some(&err("brand_new_thing", "Some English", &[]))), "Some English");
    }

    #[test]
    fn network_and_empty_error() {
        assert_eq!(error_text("tr", 0, None), laklak_proto::i18n::text("tr", "error.network", &[]).unwrap());
        assert_ne!(error_text("tr", 0, None), "");
        assert_eq!(error_text("en", 500, Some(&err("brand_new_thing", "", &[]))), "Server error (500)");
    }

    #[test]
    fn no_body_401() {
        assert_eq!(error_text("tr", 401, None), laklak_proto::i18n::text("tr", "error.session_ended", &[]).unwrap());
        assert_eq!(error_text("en", 502, None), "Server error (502)");
    }

    #[test]
    fn args_filled() {
        assert_eq!(error_text("en", 400, Some(&err("about_too_long", "x", &[("max", "9")]))), "About me can be at most 9 characters.");
        let tr = error_text("tr", 400, Some(&err("field_empty", "x", &[("what_key", "field.space_name")])));
        assert_eq!(tr, laklak_proto::i18n::text("tr", "error.field_empty", &[("what", &laklak_proto::i18n::text("tr", "field.space_name", &[]).unwrap())]).unwrap());
    }
}
