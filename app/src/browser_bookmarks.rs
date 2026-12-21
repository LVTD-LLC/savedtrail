//! Chrome bookmarks sent in batches by the extension. The browser owns the
//! bookmark tree; the server only merges links, folder names and save dates.

use crate::{AppError, SharedState, library};
use app_auth::CurrentUser;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

const BATCH: usize = 50;

#[derive(Deserialize)]
pub struct Batch {
    items: Vec<Entry>,
}

#[derive(Deserialize)]
pub struct Entry {
    /// Chrome's bookmark node ID, unique within one browser profile.
    id: String,
    url: String,
    title: String,
    #[serde(default)]
    folders: Vec<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    saved_at: Option<OffsetDateTime>,
}

#[derive(Serialize)]
pub struct Saved {
    /// Links stored or already present.
    saved: usize,
    /// New to the library.
    added: u64,
    /// Entries that are not a savable HTTP(S) bookmark.
    skipped: usize,
}

pub struct Summary {
    pub links: i64,
    pub last_sync: Option<OffsetDateTime>,
}

/// What the Integrations page shows. The extension is the only writer.
pub async fn summary(state: &SharedState, user: Uuid) -> Result<Summary, sqlx::Error> {
    sqlx::query_as!(
        Summary,
        r#"SELECT count(DISTINCT url) AS "links!", max(refreshed_at) AS last_sync
        FROM save_origins WHERE user_id=$1 AND source='Chrome'"#,
        user
    )
    .fetch_one(&state.pool)
    .await
}

/// One invalid bookmark must not block the rest of a browser's history, so
/// unusable entries are counted and skipped instead of failing the batch.
pub async fn capture(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Json(batch): Json<Batch>,
) -> Result<Json<Saved>, AppError> {
    if batch.items.is_empty() || batch.items.len() > BATCH {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, format!("Send 1–{BATCH} bookmarks at a time.")));
    }
    let now = OffsetDateTime::now_utc();
    let received = batch.items.len();
    let mut seen = std::collections::HashSet::new();
    let (mut urls, mut titles, mut ids, mut dates, mut tags) = (vec![], vec![], vec![], vec![], vec![]);
    for entry in &batch.items {
        let id_ok = (1..=64).contains(&entry.id.len()) && entry.id.bytes().all(|b| b.is_ascii_alphanumeric());
        let Ok((url, title, _)) = library::validate_bookmark(&entry.url, &entry.title, None) else { continue };
        if !id_ok || !seen.insert((url.to_string(), entry.id.as_str())) {
            continue;
        }
        // Folder names become tags, like Raindrop collection paths.
        let path: Vec<String> = entry
            .folders
            .iter()
            .map(|name| name.replace(['\n', '\r', '\0'], " ").trim().to_owned())
            .filter(|name| !name.is_empty() && name.len() <= 200)
            .take(16)
            .collect();
        urls.push(url.to_string());
        titles.push(title.to_owned());
        ids.push(entry.id.clone());
        dates.push(entry.saved_at.filter(|date| *date >= OffsetDateTime::UNIX_EPOCH && *date <= now).unwrap_or(now));
        tags.push(path.join("\n"));
    }
    if urls.is_empty() {
        return Ok(Json(Saved { saved: 0, added: 0, skipped: received }));
    }
    let mut tx = state.pool.begin().await?;
    // The same URL can sit in several folders. The update only sees links
    // that existed before this statement; new ones get their tags on insert.
    // Renaming a bookmark in Chrome renames a link that only Chrome supplied.
    let added = sqlx::query_scalar!(
        r#"WITH incoming AS (
            SELECT url, (array_agg(title ORDER BY ord))[1] AS title, min(saved_at) AS saved_at,
                array_remove(string_to_array(string_agg(tags,E'\n' ORDER BY ord),E'\n'),'') AS tags
            FROM UNNEST($2::text[],$3::text[],$4::timestamptz[],$5::text[])
                WITH ORDINALITY AS t(url,title,saved_at,tags,ord)
            GROUP BY url
        ), added AS (
            INSERT INTO saved_items(user_id,url,title,source,saved_at,tags,author)
            SELECT $1,url,title,'Chrome',saved_at,bookmark_tags(tags),capture_author(url) FROM incoming
            ON CONFLICT(user_id,url) DO NOTHING RETURNING url
        ), merged AS (
            UPDATE saved_items i SET tags=bookmark_tags(i.tags || n.tags),
                saved_at=LEAST(i.saved_at,n.saved_at),
                title=CASE WHEN i.source='Chrome' THEN n.title ELSE i.title END
            FROM incoming n WHERE i.user_id=$1 AND i.url=n.url
                AND (NOT i.tags @> n.tags OR i.saved_at>n.saved_at OR (i.source='Chrome' AND i.title<>n.title))
        )
        SELECT count(*) AS "added!" FROM added"#,
        user.id,
        &urls,
        &titles,
        &dates,
        &tags
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO save_origins(user_id,url,source,external_id,saved_at)
        SELECT $1,url,'Chrome',external_id,saved_at
        FROM UNNEST($2::text[],$3::text[],$4::timestamptz[]) AS t(url,external_id,saved_at)
        ON CONFLICT(user_id,url,source,external_id) DO UPDATE SET
            saved_at=LEAST(save_origins.saved_at,excluded.saved_at),refreshed_at=now()",
        user.id,
        &urls,
        &ids,
        &dates
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Saved { saved: urls.len(), added: added.unsigned_abs(), skipped: received - urls.len() }))
}
