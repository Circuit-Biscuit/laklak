//! Reports, blocks and suspended accounts.
//!
//! Anyone can report a message to the server's admins; the report keeps a copy of the message as it was. Admins
//! dismiss it, delete the message or suspend the author (signed out everywhere, can't sign in again until
//! unsuspended). Blocking someone stops their direct messages and rings to you; the apps also hide their messages.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use laklak_proto::{
    ChannelKind, Event, Id, Report, ReportAction, ReportList, ReportReq, ResolveReport, SetSuspended,
};

use crate::auth::Auth;
use crate::{ApiErr, R, St, auth, bad, db, forbidden, messages, not_found, now_ms, photos, voice};

/// Reports a person may file in an hour.
const REPORTS_PER_HOUR: i64 = 20;
/// Resolved reports, with their copy of the message, go after this long.
const KEEP_RESOLVED: Duration = Duration::from_secs(90 * 24 * 3600);

async fn require_admin(st: &St, user: Id) -> R<()> {
    let admin: bool = sqlx::query_scalar("SELECT admin FROM users WHERE id = ?").bind(user).fetch_one(&st.db).await?;
    if !admin {
        return Err(forbidden("admin_only", "only server admins can do that"));
    }
    Ok(())
}

pub async fn open_reports(st: &St) -> R<u32> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reports WHERE resolved_at IS NULL").fetch_one(&st.db).await?;
    Ok(n as u32)
}

async fn notify_admins(st: &St) -> R<()> {
    let admins: Vec<Id> = sqlx::query_scalar("SELECT id FROM users WHERE admin = 1").fetch_all(&st.db).await?;
    st.hub.send(&admins, &Event::ReportsChanged { open: open_reports(st).await? });
    Ok(())
}

/// Report a message you can see (not your own) to the server's admins.
pub async fn report(
    State(st): State<St>,
    auth: Auth,
    Path((ch, mid)): Path<(Id, Id)>,
    Json(req): Json<ReportReq>,
) -> R<StatusCode> {
    db::access(&st.db, auth.user, ch).await?;
    let (author, content): (Id, String) =
        sqlx::query_as("SELECT author_id, content FROM messages WHERE id = ? AND channel_id = ?")
            .bind(mid)
            .bind(ch)
            .fetch_optional(&st.db)
            .await?
            .ok_or_else(|| not_found("message_not_found", "message"))?;
    if author == auth.user {
        return Err(bad("report_own_message", "that's your own message"));
    }
    file_report(&st, auth.user, author, ch, mid, &content, &req.reason, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Report someone's profile photo (not your own) to the server's admins.
pub async fn report_photo(
    State(st): State<St>,
    auth: Auth,
    Path((user, photo)): Path<(Id, Id)>,
    Json(req): Json<ReportReq>,
) -> R<StatusCode> {
    if !photos::can_see(&st, auth.user, user).await? {
        return Err(not_found("user_not_found", "user"));
    }
    if user == auth.user {
        return Err(bad("report_own_photo", "that's your own photo"));
    }
    let listed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM profile_photos WHERE user_id = ? AND upload_id = ?)")
        .bind(user)
        .bind(photo)
        .fetch_one(&st.db)
        .await?;
    if !listed {
        return Err(not_found("photo_not_found", "photo"));
    }
    file_report(&st, auth.user, user, 0, photo, "", &req.reason, true).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// File a report of `item` (a message, or a profile photo's upload id) once per reporter, and tell the admins.
#[allow(clippy::too_many_arguments)]
async fn file_report(
    st: &St,
    reporter: Id,
    author: Id,
    channel: Id,
    item: Id,
    content: &str,
    reason: &str,
    photo: bool,
) -> R<()> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 1000 {
        return Err(bad("report_reason_invalid", "say what's wrong with it, in up to 1,000 characters"));
    }
    let recent: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM reports WHERE reporter_id = ? AND created_at > ?")
        .bind(reporter)
        .bind(now_ms() - 3600 * 1000)
        .fetch_one(&st.db)
        .await?;
    if recent >= REPORTS_PER_HOUR {
        return Err(ApiErr::new(StatusCode::TOO_MANY_REQUESTS, "reports_rate_limit", "that's a lot of reports: try again in an hour"));
    }
    let added = sqlx::query(
        "INSERT OR IGNORE INTO reports (id, reporter_id, author_id, channel_id, message_id, content, reason, created_at, photo)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(st.id())
    .bind(reporter)
    .bind(author)
    .bind(channel)
    .bind(item)
    .bind(content)
    .bind(reason)
    .bind(now_ms())
    .bind(photo)
    .execute(&st.db)
    .await?
    .rows_affected();
    if added == 1 {
        tracing::info!("user {reporter} reported {} {item} by user {author}", if photo { "photo" } else { "message" });
        notify_admins(st).await?;
    }
    Ok(())
}

/// Server admins: open reports first (oldest first), then the latest 50 resolved ones, and who's suspended.
pub async fn list(State(st): State<St>, auth: Auth) -> R<Json<ReportList>> {
    require_admin(&st, auth.user).await?;
    sqlx::query("DELETE FROM reports WHERE resolved_at < ?")
        .bind(now_ms() - KEEP_RESOLVED.as_millis() as i64)
        .execute(&st.db)
        .await?;
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Id,
        reporter_id: Option<Id>,
        author_id: Option<Id>,
        channel_id: Id,
        message_id: Id,
        message_exists: bool,
        content: String,
        reason: String,
        created_at: i64,
        resolved_at: Option<i64>,
        resolved_by: Option<Id>,
        resolution: Option<String>,
        photo: bool,
        token: Option<String>,
        filename: Option<String>,
        url: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT r.id, r.reporter_id, r.author_id, r.channel_id, r.message_id,
                CASE WHEN r.photo = 1 THEN p.upload_id IS NOT NULL
                     ELSE EXISTS(SELECT 1 FROM messages m WHERE m.id = r.message_id) END AS message_exists,
                r.content, r.reason, r.created_at, r.resolved_at, r.resolved_by, r.resolution, r.photo,
                u.token, u.filename, u.url
         FROM reports r
         LEFT JOIN profile_photos p ON r.photo = 1 AND p.upload_id = r.message_id
         LEFT JOIN uploads u ON u.id = p.upload_id
         WHERE r.resolved_at IS NULL OR r.id IN (SELECT id FROM reports WHERE resolved_at IS NOT NULL ORDER BY resolved_at DESC LIMIT 50)
         ORDER BY r.resolved_at IS NOT NULL, CASE WHEN r.resolved_at IS NULL THEN r.created_at ELSE -r.resolved_at END",
    )
    .fetch_all(&st.db)
    .await?;
    let reports: Vec<Report> = rows
        .into_iter()
        .map(|r| Report {
            photo_url: match (r.token, r.filename) {
                (Some(token), Some(filename)) => Some(r.url.unwrap_or_else(|| db::file_url(&token, &filename))),
                _ => None,
            },
            id: r.id,
            reporter_id: r.reporter_id,
            author_id: r.author_id,
            channel_id: r.channel_id,
            message_id: r.message_id,
            message_exists: r.message_exists,
            content: r.content,
            reason: r.reason,
            created_at: r.created_at,
            resolved_at: r.resolved_at,
            resolved_by: r.resolved_by,
            resolution: r.resolution,
            photo: r.photo,
        })
        .collect();
    let mut ids: Vec<Id> =
        reports.iter().flat_map(|r| [r.reporter_id, r.author_id, r.resolved_by]).flatten().collect();
    ids.sort_unstable();
    ids.dedup();
    let suspended: Vec<Id> = sqlx::query_scalar("SELECT id FROM users WHERE suspended = 1").fetch_all(&st.db).await?;
    Ok(Json(ReportList {
        reports,
        users: db::users(&st.db, &ids).await?,
        suspended: db::users(&st.db, &suspended).await?,
    }))
}

/// Server admins: dismiss a report, delete its message, or suspend its author.
pub async fn resolve(
    State(st): State<St>,
    auth: Auth,
    Path(id): Path<Id>,
    Json(req): Json<ResolveReport>,
) -> R<StatusCode> {
    require_admin(&st, auth.user).await?;
    let (author, ch, mid, photo): (Option<Id>, Id, Id, bool) =
        sqlx::query_as("SELECT author_id, channel_id, message_id, photo FROM reports WHERE id = ?")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or_else(|| not_found("report_not_found", "report"))?;
    let resolution = match req.action {
        ReportAction::Dismiss => "dismissed",
        ReportAction::Delete if photo => {
            if let Some(a) = author {
                photos::remove(&st, a, mid).await?;
            }
            "photo_removed"
        }
        ReportAction::Delete => {
            if let Ok(channel) = db::channel(&st.db, ch).await {
                messages::purge(&st, &channel, &[mid]).await?;
            }
            "deleted"
        }
        ReportAction::Suspend => {
            let author = author.ok_or_else(|| not_found("author_not_found", "author"))?;
            suspend(&st, auth.user, author, true).await?;
            "suspended"
        }
    };
    // Other reports of the same message are settled by this one too.
    sqlx::query(
        "UPDATE reports SET resolved_at = ?, resolved_by = ?, resolution = ? WHERE message_id = ? AND resolved_at IS NULL",
    )
    .bind(now_ms())
    .bind(auth.user)
    .bind(resolution)
    .bind(mid)
    .execute(&st.db)
    .await?;
    tracing::info!("server admin {} resolved the report on message {mid}: {resolution}", auth.user);
    notify_admins(&st).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Server admins: suspend an account (signed out everywhere, out of any call, can't sign in) or lift it.
pub async fn set_suspended(
    State(st): State<St>,
    auth: Auth,
    Path(user): Path<Id>,
    Json(req): Json<SetSuspended>,
) -> R<StatusCode> {
    require_admin(&st, auth.user).await?;
    suspend(&st, auth.user, user, req.suspended).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suspend(st: &St, admin: Id, user: Id, on: bool) -> R<()> {
    let (username, is_admin): (String, bool) = sqlx::query_as("SELECT username, admin FROM users WHERE id = ?")
        .bind(user)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| not_found("user_not_found", "user"))?;
    if on && is_admin {
        return Err(forbidden("admin_suspend_blocked", "server admins can't be suspended (take their admin rights away first)"));
    }
    sqlx::query("UPDATE users SET suspended = ? WHERE id = ?").bind(on).bind(user).execute(&st.db).await?;
    if on {
        voice::disconnect(st, user).await?;
        auth::end_sessions(st, user, 0, true).await?;
    }
    tracing::info!("server admin {admin} {} {username}", if on { "suspended" } else { "lifted the suspension of" });
    Ok(())
}

/// Block someone: no new DMs or messages in a DM with you, no rings; your apps hide their messages.
pub async fn block(State(st): State<St>, auth: Auth, Path(user): Path<Id>) -> R<StatusCode> {
    if user == auth.user {
        return Err(bad("block_self", "you can't block yourself"));
    }
    db::user(&st.db, user).await?;
    sqlx::query("INSERT OR IGNORE INTO blocks (user_id, blocked_id, created_at) VALUES (?, ?, ?)")
        .bind(auth.user)
        .bind(user)
        .bind(now_ms())
        .execute(&st.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn unblock(State(st): State<St>, auth: Auth, Path(user): Path<Id>) -> R<StatusCode> {
    sqlx::query("DELETE FROM blocks WHERE user_id = ? AND blocked_id = ?")
        .bind(auth.user)
        .bind(user)
        .execute(&st.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn blocked_by(st: &St, user: Id) -> R<Vec<Id>> {
    Ok(sqlx::query_scalar("SELECT blocked_id FROM blocks WHERE user_id = ?").bind(user).fetch_all(&st.db).await?)
}

/// Either of the two blocked the other.
pub async fn between(st: &St, a: Id, b: Id) -> R<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM blocks WHERE (user_id = ? AND blocked_id = ?) OR (user_id = ? AND blocked_id = ?))",
    )
    .bind(a)
    .bind(b)
    .bind(b)
    .bind(a)
    .fetch_one(&st.db)
    .await?)
}

/// Why `to`'s privacy settings (synced from their apps) keep `from` out, if they do. `existing`: their 1:1 DM
/// already has messages. Missing settings keys mean today's rules.
pub async fn refusal(st: &St, from: Id, to: Id, call: bool, existing: bool) -> R<Option<String>> {
    let (name, dm_from, calls_from, blocked): (String, String, String, String) = sqlx::query_as(
        "SELECT display_name,
                CASE json_type(settings, '$.dm_from') WHEN 'text' THEN json_extract(settings, '$.dm_from') ELSE 'spaces' END,
                CASE json_type(settings, '$.calls_from') WHEN 'text' THEN json_extract(settings, '$.calls_from') ELSE 'same' END,
                CASE json_type(settings, '$.dm_blocked_spaces') WHEN 'array' THEN json_extract(settings, '$.dm_blocked_spaces') ELSE '[]' END
         FROM users WHERE id = ?",
    )
    .bind(to)
    .fetch_one(&st.db)
    .await?;
    if call && calls_from == "nobody" {
        return Ok(Some(format!("{name} isn't taking calls.")));
    }
    if existing {
        return Ok(None);
    }
    if dm_from == "nobody" {
        return Ok(Some(format!("{name} isn't taking messages.")));
    }
    // With no spaces listed, `create_dm`'s audience check is already today's rule.
    if blocked != "[]" {
        let shares: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM members a JOIN members b ON b.space_id = a.space_id
                           WHERE a.user_id = ?1 AND b.user_id = ?2
                             AND a.space_id NOT IN (SELECT value FROM json_each(?3)))
                 OR EXISTS(SELECT 1 FROM dm_members a JOIN dm_members b ON b.channel_id = a.channel_id
                           JOIN channels c ON c.id = a.channel_id
                           WHERE a.user_id = ?1 AND b.user_id = ?2 AND c.last_message_id IS NOT NULL)",
        )
        .bind(from)
        .bind(to)
        .bind(&blocked)
        .fetch_one(&st.db)
        .await?;
        if !shares {
            return Ok(Some(format!("{name} only accepts messages from people in their spaces.")));
        }
    }
    Ok(None)
}

pub fn closed(code: &'static str, line: String) -> ApiErr {
    forbidden(code, line)
}

/// A one-to-one DM where either side blocked the other, or the other's privacy settings refuse you, takes no
/// messages (group DMs stay open).
pub async fn check_dm(st: &St, me: Id, ch: &laklak_proto::Channel) -> R<()> {
    if ch.kind == ChannelKind::Dm
        && let Some(&other) = ch.recipients.iter().find(|&&u| u != me)
    {
        if between(st, me, other).await? {
            return Err(forbidden("dm_blocked", "you can't message this person"));
        }
        if let Some(line) = refusal(st, me, other, false, ch.last_message_id.is_some()).await? {
            return Err(closed("dm_closed", line));
        }
    }
    Ok(())
}
