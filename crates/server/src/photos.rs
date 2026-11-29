//! Profile photos (#31): up to `MAX_PHOTOS` images on your account profile, in your order. Not part of `User`:
//! the profile card fetches them, so people someone blocked can be shown none.

use axum::Json;
use axum::extract::{Path, State};
use laklak_proto::{Id, MAX_PHOTO_BYTES, MAX_PHOTOS, Photo};

use crate::auth::Auth;
use crate::{R, St, auth, bad, db, not_found};

/// `viewer` may see `user`'s profile: themself, or they share a space or a DM (as `db::user_audience`).
pub async fn can_see(st: &St, viewer: Id, user: Id) -> R<bool> {
    if viewer == user {
        return Ok(true);
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM members m1 JOIN members m2 ON m2.space_id = m1.space_id
                       WHERE m1.user_id = ?1 AND m2.user_id = ?2)
             OR EXISTS(SELECT 1 FROM dm_members d1 JOIN dm_members d2 ON d2.channel_id = d1.channel_id
                       WHERE d1.user_id = ?1 AND d2.user_id = ?2)",
    )
    .bind(viewer)
    .bind(user)
    .fetch_one(&st.db)
    .await?)
}

/// `GET /api/users/{id}/photos`: someone's photos, in their order; none for people they blocked.
pub async fn list(State(st): State<St>, auth: Auth, Path(user): Path<Id>) -> R<Json<Vec<Photo>>> {
    if !can_see(&st, auth.user, user).await? {
        return Err(not_found("user_not_found", "user"));
    }
    let blocked: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM blocks WHERE user_id = ? AND blocked_id = ?)")
        .bind(user)
        .bind(auth.user)
        .fetch_one(&st.db)
        .await?;
    if blocked {
        return Ok(Json(vec![]));
    }
    let rows: Vec<(Id, String, String, Option<String>)> = sqlx::query_as(
        "SELECT u.id, u.token, u.filename, u.url FROM profile_photos p JOIN uploads u ON u.id = p.upload_id
         WHERE p.user_id = ? ORDER BY p.position",
    )
    .bind(user)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(rows.into_iter().map(|(id, token, filename, url)| Photo { id, url: url.unwrap_or_else(|| db::file_url(&token, &filename)) }).collect()))
}

/// Which uploads `me` may list as photos: theirs, not in a message, and unused (not an avatar or space picture, not
/// released to the GC, e.g. a photo an admin removed) unless already one of their photos.
macro_rules! can_list {
    () => {
        "owner_id = ?2 AND message_id IS NULL
         AND ((used = 0 AND created_at > 0) OR id IN (SELECT upload_id FROM profile_photos WHERE user_id = ?2))"
    };
}

/// Check `ids` as `me`'s new photo list, writing nothing. Returns it without duplicates, for `set`.
pub async fn check(st: &St, me: Id, ids: &[Id]) -> R<Vec<Id>> {
    let mut new: Vec<Id> = vec![];
    for &id in ids {
        if !new.contains(&id) {
            new.push(id);
        }
    }
    if new.len() > MAX_PHOTOS {
        return Err(bad("photos_too_many", format!("at most {MAX_PHOTOS} photos")).arg("max", MAX_PHOTOS));
    }
    for &id in &new {
        let row: Option<(String, i64, Option<i64>)> =
            sqlx::query_as(concat!("SELECT content_type, size, width FROM uploads WHERE id = ?1 AND ", can_list!()))
                .bind(id)
                .bind(me)
                .fetch_optional(&st.db)
                .await?;
        let Some((content_type, size, width)) = row else {
            return Err(bad("upload_unknown", "unknown upload"));
        };
        if width.is_none() {
            return Err(bad("upload_not_image", "that upload is not an image"));
        }
        if !matches!(content_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif") {
            return Err(bad("photo_type", "photos are JPG, PNG, WebP or GIF"));
        }
        if size as u64 > MAX_PHOTO_BYTES {
            return Err(bad("photo_too_large", "a photo is at most 8 MB").arg("max", MAX_PHOTO_BYTES / (1024 * 1024)));
        }
    }
    Ok(new)
}

/// Replace `me`'s photos with a list from `check` (in order); released ones go to the GC. Each upload is claimed
/// inside the transaction, so one a message took since `check` is refused and nothing changes.
pub async fn set(st: &St, me: Id, new: &[Id]) -> R<()> {
    let mut tx = st.db.begin().await?;
    for &id in new {
        let claimed = sqlx::query(concat!("UPDATE uploads SET used = 1 WHERE id = ?1 AND ", can_list!()))
            .bind(id)
            .bind(me)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if claimed != 1 {
            return Err(bad("upload_unknown", "unknown upload"));
        }
    }
    let old: Vec<Id> = sqlx::query_scalar("SELECT upload_id FROM profile_photos WHERE user_id = ?")
        .bind(me)
        .fetch_all(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM profile_photos WHERE user_id = ?").bind(me).execute(&mut *tx).await?;
    for (position, &id) in new.iter().enumerate() {
        sqlx::query("INSERT INTO profile_photos (upload_id, user_id, position) VALUES (?, ?, ?)")
            .bind(id)
            .bind(me)
            .bind(position as i64)
            .execute(&mut *tx)
            .await?;
    }
    for id in old.into_iter().filter(|id| !new.contains(id)) {
        // As `auth::release_upload`, inside the transaction.
        sqlx::query("UPDATE uploads SET used = 0, created_at = 0 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Take one photo off `user`'s profile (a resolved report) and let the GC have it.
pub async fn remove(st: &St, user: Id, photo: Id) -> R<()> {
    let gone = sqlx::query("DELETE FROM profile_photos WHERE user_id = ? AND upload_id = ?")
        .bind(user)
        .bind(photo)
        .execute(&st.db)
        .await?
        .rows_affected();
    if gone > 0 {
        auth::release_upload(st, Some(photo)).await?;
    }
    Ok(())
}
