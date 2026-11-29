//! The language of text the server writes (e-mails, starter channel names, Daily Word posts).

use laklak_proto::{Id, i18n::normalize};
use sqlx::SqlitePool;

/// From a user's settings JSON: `lang` if set, else `ui_lang` (what their app showed), else the request's, else `en`.
pub fn pick(settings_json: &str, request: Option<&str>) -> &'static str {
    let v: serde_json::Value = serde_json::from_str(settings_json).unwrap_or_default();
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty());
    normalize(get("lang").or(get("ui_lang")).or(request).unwrap_or("en"))
}

/// Locale text with `{{ }}` args; English if the key is missing, empty if it's missing there too.
pub fn t(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    laklak_proto::i18n::text(lang, key, args).unwrap_or_default()
}

pub async fn user_lang(db: &SqlitePool, user: Id) -> &'static str {
    let s: Option<String> = sqlx::query_scalar("SELECT settings FROM users WHERE id = ?").bind(user).fetch_optional(db).await.ok().flatten();
    pick(s.as_deref().unwrap_or(""), None)
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn pick_cases() {
        assert_eq!(pick(r#"{"lang":"de"}"#, None), "de");
        assert_eq!(pick(r#"{"lang":"","ui_lang":"tr"}"#, Some("de")), "tr");
        assert_eq!(pick("{}", Some("tr-TR")), "tr");
        assert_eq!(pick("{}", None), "en");
        assert_eq!(pick("not json", None), "en");
    }
}
