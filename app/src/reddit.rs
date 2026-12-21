//! Reddit saved posts and comments sent in batches by the extension. Chrome
//! reads the signed-in listing; the server never contacts Reddit and stores
//! no Reddit credentials.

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
    /// Reddit's fullname: `t3_` for a post, `t1_` for a comment.
    id: String,
    url: String,
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    subreddit: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    saved_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    published_at: Option<OffsetDateTime>,
}

#[derive(Serialize)]
pub struct Saved {
    /// Items stored or already present.
    saved: usize,
    /// New to the library.
    added: u64,
    /// Entries that are not a valid Reddit post or comment.
    skipped: usize,
}

pub struct Summary {
    pub items: i64,
    pub last_import: Option<OffsetDateTime>,
}

/// What the Integrations page shows. The extension is the only writer.
pub async fn summary(state: &SharedState, user: Uuid) -> Result<Summary, sqlx::Error> {
    sqlx::query_as!(
        Summary,
        r#"SELECT count(DISTINCT url) AS "items!", max(refreshed_at) AS last_import
        FROM save_origins WHERE user_id=$1 AND source='Reddit'"#,
        user
    )
    .fetch_one(&state.pool)
    .await
}

fn base36(id: &str) -> bool {
    (1..=13).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

fn name(value: &str, max: usize) -> bool {
    (1..=max).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Accept only the canonical permalink of the same post or comment, so a
/// batch cannot file an unrelated address under Reddit.
fn valid_link(url: &str, id: &str) -> bool {
    let Some((kind, key)) = id.split_once('_') else { return false };
    let Some(path) = url.strip_prefix("https://www.reddit.com/") else { return false };
    if !base36(key) || path.contains(['?', '#']) {
        return false;
    }
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    let place = parts.len() >= 4 && matches!(parts[0], "r" | "user") && name(parts[1], 30) && parts[2] == "comments";
    match kind {
        "t3" => place && parts.len() <= 5 && parts[3] == key,
        "t1" => place && parts.len() == 6 && base36(parts[3]) && parts[5] == key,
        _ => false,
    }
}

/// One invalid entry must not block the rest of a listing, so unusable
/// entries are counted and skipped instead of failing the batch.
pub async fn capture(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Json(batch): Json<Batch>,
) -> Result<Json<Saved>, AppError> {
    if batch.items.is_empty() || batch.items.len() > BATCH {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, format!("Send 1–{BATCH} saved items at a time.")));
    }
    let now = OffsetDateTime::now_utc();
    let past = |date: &OffsetDateTime| *date >= OffsetDateTime::UNIX_EPOCH && *date <= now;
    let received = batch.items.len();
    let mut seen = std::collections::HashSet::new();
    let (mut urls, mut titles, mut ids, mut dates) = (vec![], vec![], vec![], vec![]);
    let (mut tags, mut authors, mut contents, mut published) = (vec![], vec![], vec![], vec![]);
    for entry in &batch.items {
        let content = entry.content.trim();
        let Ok((url, title, _)) = library::validate_bookmark(&entry.url, &entry.title, None) else { continue };
        if !valid_link(url.as_str(), &entry.id)
            || content.contains('\0')
            || content.chars().count() > 10_000
            || !seen.insert(url.to_string())
        {
            continue;
        }
        urls.push(url.to_string());
        titles.push(title.to_owned());
        ids.push(entry.id.clone());
        dates.push(entry.saved_at.filter(past).unwrap_or(now));
        // A post on someone's profile has no community to file it under.
        let community = name(&entry.subreddit, 21) && !entry.subreddit.starts_with("u_");
        tags.push(if community { format!("r/{}", entry.subreddit) } else { String::new() });
        authors.push(if name(&entry.author, 20) { format!("u/{}", entry.author) } else { String::new() });
        contents.push(content.to_owned());
        published.push(entry.published_at.filter(past));
    }
    if urls.is_empty() {
        return Ok(Json(Saved { saved: 0, added: 0, skipped: received }));
    }
    let mut tx = state.pool.begin().await?;
    // The update only sees links that existed before this statement. A
    // repeat import refreshes Reddit's own text but keeps the last copy of a
    // post that was since removed, and never replaces another source's text.
    let added = sqlx::query_scalar!(
        r#"WITH incoming AS (
            SELECT * FROM UNNEST($2::text[],$3::text[],$4::timestamptz[],$5::text[],$6::text[],$7::text[],$8::timestamptz[])
                AS t(url,title,saved_at,tag,author,content,published_at)
        ), added AS (
            INSERT INTO saved_items(user_id,url,title,source,saved_at,tags,author,content,published_at)
            SELECT $1,url,title,'Reddit',saved_at,bookmark_tags(ARRAY[tag]),author,content,published_at FROM incoming
            ON CONFLICT(user_id,url) DO NOTHING RETURNING url
        ), merged AS (
            UPDATE saved_items i SET tags=bookmark_tags(i.tags || n.tag),
                saved_at=LEAST(i.saved_at,n.saved_at),
                author=COALESCE(NULLIF(i.author,''),n.author),
                published_at=COALESCE(i.published_at,n.published_at),
                title=CASE WHEN i.source='Reddit' THEN n.title ELSE i.title END,
                content=CASE WHEN n.content<>'' AND (i.source='Reddit' OR i.content='') THEN n.content ELSE i.content END
            FROM incoming n WHERE i.user_id=$1 AND i.url=n.url
        )
        SELECT count(*) AS "added!" FROM added"#,
        user.id,
        &urls,
        &titles,
        &dates,
        &tags,
        &authors,
        &contents,
        &published as &[Option<OffsetDateTime>]
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO save_origins(user_id,url,source,external_id,saved_at)
        SELECT $1,url,'Reddit',external_id,saved_at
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

#[cfg(test)]
mod tests {
    use super::valid_link;

    #[test]
    fn only_the_permalink_of_the_same_post_or_comment_is_accepted() {
        for (url, id) in [
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/", "t3_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/", "t3_1abc2d"),
            ("https://www.reddit.com/user/some-one/comments/1abc2d/my_post/", "t3_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/k9xyz1/", "t1_k9xyz1"),
        ] {
            assert!(valid_link(url, id), "{url}");
        }
        for (url, id) in [
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/", "t3_other"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/", "t1_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/k9xyz1/", "t3_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/k9xyz1/", "t1_other"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/why_rust/?token=1", "t3_1abc2d"),
            ("https://www.reddit.com.example/r/rust/comments/1abc2d/", "t3_1abc2d"),
            ("https://old.reddit.com/r/rust/comments/1abc2d/", "t3_1abc2d"),
            ("https://www.reddit.com/r/rust/wiki/1abc2d/", "t3_1abc2d"),
            ("https://www.reddit.com/message/rust/comments/1abc2d/", "t3_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1ABC/", "t3_1ABC"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/", "t5_1abc2d"),
            ("https://www.reddit.com/r/rust/comments/1abc2d/", "1abc2d"),
        ] {
            assert!(!valid_link(url, id), "{url} {id}");
        }
    }
}
