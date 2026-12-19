//! Capture IDs in Chrome. Only the worker looks up public content, using
//! the numeric post ID, never a supplied URL, user credentials or notes.
use crate::{AppError, SharedState, library};
use app_auth::CurrentUser;
use app_core::jobs::{self, Context, Job, JobError};
use axum::{
    Json,
    extract::{Form, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use time::OffsetDateTime;
use tokio::{sync::Mutex, time::Instant};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    post_id: String,
    url: String,
    #[serde(default, with = "time::serde::rfc3339::option")]
    saved_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    published_at: Option<OffsetDateTime>,
    edit_title: Option<String>,
    edit_context: Option<String>,
}

fn handle(name: &str) -> bool {
    (1..=15).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn valid_link(url: &str, id: &str) -> bool {
    let Some((name, suffix)) = url.strip_prefix("https://x.com/").and_then(|s| s.split_once("/status/")) else {
        return false;
    };
    (name == "i/web" || handle(name))
        && suffix == id
        && !id.starts_with('0')
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

pub async fn capture(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Capture>,
) -> Result<Json<library::Details>, AppError> {
    if !valid_link(&input.url, &input.post_id) {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Invalid X post link.".into()));
    }
    let now = OffsetDateTime::now_utc();
    if [input.saved_at, input.published_at].into_iter().flatten().any(|d| d < OffsetDateTime::UNIX_EPOCH || d > now) {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Use a past date.".into()));
    }
    let placeholder = format!("X post {}", input.post_id);
    let (_, title, context) = library::validate_bookmark(
        &input.url,
        input.edit_title.as_deref().unwrap_or(&placeholder),
        input.edit_context.as_deref(),
    )?;
    let editing = input.edit_title.is_some() || input.edit_context.is_some();
    let mut tx = state.pool.begin().await?;
    // Stagger a backfill in the queue so new unrelated jobs can still run.
    // The per-process limiter also covers simultaneous captures and retries.
    let post = sqlx::query!(
        "INSERT INTO x_posts(user_id,post_id,url) VALUES ($1,$2,$3)
         ON CONFLICT(user_id,post_id) DO UPDATE SET
            status=CASE WHEN $4 OR x_posts.status='ready' THEN x_posts.status ELSE 'pending' END
         RETURNING id,url,status,
            (SELECT max(run_at) + interval '1 second' FROM jobs
             WHERE kind=$5 AND state='queued' AND attempts=0) AS next_slot",
        user.id,
        input.post_id,
        input.url,
        editing,
        FetchPost::KIND
    )
    .fetch_one(&mut *tx)
    .await?;
    let item = sqlx::query_as!(
        library::Details,
        "INSERT INTO saved_items(user_id,url,source,title,context,saved_at,published_at,author)
         VALUES ($1,$2,'X',$3,$4,COALESCE($5,now()),$6,capture_author($2))
         ON CONFLICT(user_id,url) DO UPDATE SET source='X',
            title=CASE WHEN $7 THEN EXCLUDED.title ELSE saved_items.title END,
            context=CASE WHEN $8 THEN EXCLUDED.context ELSE saved_items.context END,
            saved_at=LEAST(saved_items.saved_at,EXCLUDED.saved_at),
            published_at=COALESCE(saved_items.published_at,EXCLUDED.published_at)
         RETURNING title,context",
        user.id,
        post.url,
        title,
        context,
        input.saved_at,
        input.published_at,
        input.edit_title.is_some(),
        input.edit_context.is_some()
    )
    .fetch_one(&mut *tx)
    .await?;
    if post.status == "pending" {
        jobs::enqueue(
            &mut *tx,
            &FetchPost { id: post.id, article_only: false },
            jobs::Enqueue { dedupe_key: Some(post.id.to_string()), run_at: post.next_slot },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(item))
}

pub struct Client {
    http: reqwest::Client,
    endpoint: String,
    next: Mutex<Instant>,
}

impl Client {
    pub fn new(endpoint: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { http, endpoint: endpoint.into(), next: Mutex::new(Instant::now()) })
    }

    async fn fetch(&self, id: &str) -> anyhow::Result<Option<Post>> {
        // Space starts across concurrent jobs in this process. No open SQL transaction.
        {
            let mut next = self.next.lock().await;
            // Let the durable queue handle long cooldowns without tying up
            // all worker slots or running into the job timeout.
            anyhow::ensure!(*next <= Instant::now() + Duration::from_secs(2), "X post lookup cooling down");
            tokio::time::sleep_until(*next).await;
            *next = Instant::now() + Duration::from_secs(1);
        }
        let mut response = self
            .http
            .get(format!("{}/status/{id}", self.endpoint))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("X post lookup failed"))?;
        match response.status().as_u16() {
            404 | 410 => return Ok(None),
            429 => {
                let seconds = response
                    .headers()
                    .get("retry-after")
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(30)
                    .clamp(1, 300);
                let mut next = self.next.lock().await;
                *next = (*next).max(Instant::now() + Duration::from_secs(seconds));
                anyhow::bail!("X post lookup rate limited");
            }
            200 => (),
            _ => anyhow::bail!("X post service unavailable"),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| anyhow::anyhow!("Incomplete X response"))? {
            anyhow::ensure!(bytes.len() + chunk.len() <= 1024 * 1024, "Oversized X response");
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("Invalid X response"))?;
        if matches!(body["code"].as_u64(), Some(404 | 410)) {
            return Ok(None);
        }
        Ok(Some(parse(id, &body)?))
    }
}

struct Post {
    text: String,
    descriptions: String,
    article: String,
    author: String,
    published: Option<OffsetDateTime>,
    media: Vec<String>,
}

pub(crate) fn photo_url(link: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(link).ok()?;
    (url.scheme() == "https"
        && url.host_str() == Some("pbs.twimg.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none())
    .then_some(url)
}

// The browser sends only a bookmark and attachment index. Resolve the
// owner-scoped URL server-side, with redirects disabled on the shared client.
pub async fn photo(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    axum::extract::Path((id, index)): axum::extract::Path<(Uuid, usize)>,
) -> Result<Response, AppError> {
    let url = sqlx::query_scalar!(
        "SELECT x.media FROM x_posts x JOIN saved_items i USING(user_id,url)
         WHERE user_id=$1 AND i.bookmark_id=$2 AND x.status='ready'",
        user.id,
        id
    )
    .fetch_optional(&state.pool)
    .await?
    .and_then(|media| media.get(index).and_then(|link| photo_url(link)))
    .ok_or_else(|| AppError::Status(StatusCode::NOT_FOUND, "Photo not found.".into()))?;
    let unavailable = || AppError::Status(StatusCode::BAD_GATEWAY, "Photo unavailable.".into());
    let mut response = state.x_posts.http.get(url).send().await.map_err(|_| unavailable())?;
    if response.status() != StatusCode::OK {
        return Err(unavailable());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err(unavailable());
        }
        bytes.extend_from_slice(&chunk);
    }
    let (mime, _) = crate::image::image_type(&bytes).ok_or_else(unavailable)?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, max-age=3600"),
            (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin"),
        ],
        bytes,
    )
        .into_response())
}

const ARTICLE: &str = "X article: ";

pub(crate) fn missing_article(content: &str) -> bool {
    content.contains("x.com/i/article/") && !content.contains(ARTICLE)
}

// Older imports already have a valid post. Never take it offline or
// overwrite the owner's edits while requesting the missing article.
pub async fn refresh_article(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<axum::response::Redirect, AppError> {
    let row = sqlx::query!(
        "SELECT x.id,i.content FROM x_posts x JOIN saved_items i USING(user_id,url)
         WHERE user_id=$1 AND i.bookmark_id=$2 AND x.status='ready'",
        user.id,
        id
    )
    .fetch_optional(&state.pool)
    .await?
    .filter(|row| missing_article(&row.content))
    .ok_or_else(|| AppError::Status(StatusCode::NOT_FOUND, "No missing article.".into()))?;
    jobs::enqueue(
        &state.pool,
        &FetchPost { id: row.id, article_only: true },
        jobs::Enqueue { dedupe_key: Some(row.id.to_string()), run_at: None },
    )
    .await?;
    Ok(axum::response::Redirect::to(&format!("/library/items/{id}")))
}

// Read the native article from the same response, never follow tweet URLs.
fn article_text(article: &Value) -> String {
    let title = article["title"].as_str().unwrap_or_default().trim();
    let mut paragraphs = article["content"]["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if paragraphs.is_empty() {
        let preview = article["preview_text"].as_str().unwrap_or_default().trim();
        if preview.is_empty() {
            return String::new();
        }
        return format!("X article preview: {title}\n\n{preview}");
    }
    if !title.is_empty() && paragraphs.first() != Some(&title) {
        paragraphs.insert(0, title);
    }
    format!("{ARTICLE}{}", paragraphs.join("\n\n"))
}

fn parse(id: &str, body: &Value) -> anyhow::Result<Post> {
    let tweet = &body["tweet"];
    anyhow::ensure!(body["code"] == 200 && tweet["id"] == id && tweet["truncated"] != true, "Incomplete X post");
    let author = tweet["author"]["screen_name"].as_str().filter(|s| handle(s)).unwrap_or_default().to_owned();
    let published = tweet["created_timestamp"]
        .as_i64()
        .and_then(|s| OffsetDateTime::from_unix_timestamp(s).ok())
        .filter(|t| *t >= OffsetDateTime::UNIX_EPOCH && *t <= OffsetDateTime::now_utc());
    let text = tweet["text"].as_str().unwrap_or_default().trim().to_owned();
    let mut article = article_text(&tweet["article"]);
    if article.contains('\0') || article.len() > 256 * 1024 {
        article.clear();
    }
    let mut media = Vec::new();
    let mut descriptions = Vec::new();
    let attachments = &tweet["media"];
    let parts = attachments["all"].as_array().into_iter().flatten();
    let separate = ["photos", "videos"].into_iter().flat_map(|key| attachments[key].as_array().into_iter().flatten());
    for part in parts.chain(separate) {
        let Some(link) = part["url"].as_str().filter(|s| s.len() <= 2048) else { continue };
        let Ok(url) = reqwest::Url::parse(link) else { continue };
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some("pbs.twimg.com" | "video.twimg.com"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || media.contains(&url)
        {
            continue;
        }
        media.push(url);
        if let Some(alt) =
            part["altText"].as_str().or_else(|| part["alt_text"].as_str()).map(str::trim).filter(|s| !s.is_empty())
        {
            descriptions.push(format!("Image description: {alt}"));
        }
        if media.len() == 4 {
            break;
        }
    }
    let article_data = &tweet["article"];
    let images = std::iter::once(&article_data["cover_media"])
        .chain(article_data["media_entities"].as_array().into_iter().flatten());
    for image in images {
        if media.len() >= 16 {
            break;
        }
        if let Some(url) =
            image["media_info"]["original_img_url"].as_str().filter(|s| s.len() <= 2048).and_then(photo_url)
            && !media.contains(&url)
        {
            media.push(url);
        }
    }
    let descriptions = descriptions.join("\n\n");
    anyhow::ensure!(
        !text.contains('\0')
            && !descriptions.contains('\0')
            && text.len() + descriptions.len() <= 256 * 1024
            && (!text.is_empty() || !media.is_empty() || !article.is_empty()),
        "Invalid X content"
    );
    Ok(Post { text, article, descriptions, author, published, media: media.into_iter().map(String::from).collect() })
}

#[derive(Serialize, Deserialize)]
pub(crate) struct FetchPost {
    id: Uuid,
    #[serde(default)]
    article_only: bool,
}

impl Job for FetchPost {
    const KIND: &'static str = "fetch_x_post";
    const MAX_ATTEMPTS: u32 = 10;
    type State = SharedState;

    async fn run(self, state: SharedState, cx: Context) -> Result<(), JobError> {
        let Some(row) = sqlx::query!(
            "SELECT post_id,status FROM x_posts WHERE id=$1 AND status IN ('pending','failed','ready')",
            self.id
        )
        .fetch_optional(&cx.pool)
        .await?
        else {
            return Ok(());
        };
        if (row.status == "ready") != self.article_only {
            return Ok(());
        }
        let post = match state.x_posts.fetch(&row.post_id).await {
            Ok(Some(post)) => post,
            result => {
                if result.is_ok() || cx.attempt >= Self::MAX_ATTEMPTS {
                    let status = if result.is_ok() { "unavailable" } else { "failed" };
                    sqlx::query!(
                        "UPDATE x_posts SET status=$2 WHERE id=$1 AND status IN ('pending','failed')",
                        self.id,
                        status
                    )
                    .execute(&cx.pool)
                    .await?;
                }
                result?;
                return Ok(());
            }
        };
        if self.article_only {
            if post.article.starts_with(ARTICLE) {
                sqlx::query!(
                    "WITH enriched AS (UPDATE saved_items i SET content=concat_ws(E'\\n\\n',i.content,$2::text)
                     FROM x_posts x WHERE x.id=$1 AND (i.user_id,i.url)=(x.user_id,x.url)
                     AND strpos(i.content,'x.com/i/article/')>0 AND strpos(i.content,$3)=0 RETURNING x.id)
                     UPDATE x_posts SET media=media || ARRAY(SELECT link FROM unnest($4::text[]) link
                        WHERE NOT link=ANY(media)) WHERE id IN (SELECT id FROM enriched)",
                    self.id,
                    post.article,
                    ARTICLE,
                    &post.media
                )
                .execute(&cx.pool)
                .await?;
            }
            return Ok(());
        }
        let label = if post.author.is_empty() { "X".to_owned() } else { format!("X · @{}", post.author) };
        let summary = if !post.article.is_empty() {
            post.article.lines().next().unwrap_or_default()
        } else if post.text.is_empty() {
            "Media"
        } else {
            &post.text
        };
        let mut title = format!("{label} — {summary}");
        title.truncate(title.floor_char_boundary(500));
        // Compare just the post bodies before adding image descriptions.
        // Transitioning to ready in the same statement makes a replay a no-op.
        sqlx::query!(
            "WITH fetched AS (
                UPDATE x_posts SET status='ready',media=$2 WHERE id=$1 AND status IN ('pending','failed')
                RETURNING user_id,url,post_id
             )
             UPDATE saved_items i SET
                title=CASE WHEN i.title='X post ' || f.post_id THEN $3 ELSE i.title END,
                content=concat_ws(E'\\n\\n',
                    NULLIF(CASE WHEN char_length(i.content) <= char_length($4) THEN $4 ELSE i.content END,''),
                    NULLIF($7,''),NULLIF($8,'')),
                author=COALESCE(NULLIF($5,''),i.author),
                published_at=COALESCE(i.published_at,$6)
             FROM fetched f WHERE (i.user_id,i.url)=(f.user_id,f.url)",
            self.id,
            &post.media,
            title,
            post.text,
            post.author,
            post.published,
            post.descriptions,
            post.article
        )
        .execute(&cx.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_matching_canonical_links_are_accepted() {
        assert!(valid_link("https://x.com/i/web/status/42", "42"));
        for link in [
            "https://x.com/ann/status/43",
            "https://x.com/ann/status/42?ref=1",
            "https://x.com.evil.example/ann/status/42",
            "https://x.com/@a/status/42",
        ] {
            assert!(!valid_link(link, "42"));
        }
        for id in ["", "+42", "0", "042", "18446744073709551616"] {
            assert!(!valid_link(&format!("https://x.com/ann/status/{id}"), id));
        }
    }

    #[test]
    fn native_article_preserves_paragraphs_and_distinguishes_previews() {
        let tweet = json!({"code":200,"tweet":{"id":"42","text":"https://x.com/i/article/123",
        "article":{"title":"Field notes","preview_text":"Teaser","content":{"blocks":[
            {"text":" First "},{"text":" "},{"text":"Second"}
        ]}}}});
        let post = parse("42", &tweet).unwrap();
        assert_eq!(post.article, "X article: Field notes\n\nFirst\n\nSecond");
        assert!(missing_article(&post.text));
        assert!(!missing_article(&format!("{}\n\n{}", post.text, post.article)));
        assert_eq!(
            article_text(&json!({"preview_text":"Teaser","title":"Notes"})),
            "X article preview: Notes\n\nTeaser"
        );
    }

    #[test]
    fn article_images_use_only_the_photo_cdn() {
        let photo = "https://pbs.twimg.com/media/a.jpg";
        let image = json!({"media_info":{"original_img_url":photo}});
        let post=parse("42",&json!({"code":200,"tweet":{"id":"42","text":"Hello","article":{
            "cover_media":image,"media_entities":[image,{"media_info":{"original_img_url":"https://example.org/a.jpg"}}]
        }}})).unwrap();
        assert_eq!(post.media, [photo]);
        for bad in [
            "https://pbs.twimg.com.evil.example/a",
            "http://pbs.twimg.com/a",
            "https://user@pbs.twimg.com/a",
            "https://video.twimg.com/a",
        ] {
            assert!(photo_url(bad).is_none());
        }
    }

    #[test]
    fn media_only_posts_keep_distinct_trusted_attachments_and_descriptions() {
        let photo = json!({"url":"https://pbs.twimg.com/media/a.jpg", "alt_text":"A waterfall"});
        let video = json!({"url":"https://video.twimg.com/ext/a.mp4"});
        let body = json!({"code":200,"tweet":{"id":"42","media":{
            "all":[photo,video,{"url":"https://pbs.twimg.com.evil.example/image.jpg"},{"url":"javascript:alert(1)"}],
            "photos":[photo],"videos":[video]
        }}});
        let post = parse("42", &body).unwrap();
        assert_eq!(post.descriptions, "Image description: A waterfall");
        assert_eq!(post.media, ["https://pbs.twimg.com/media/a.jpg", "https://video.twimg.com/ext/a.mp4"]);
        assert!(parse("41", &body).is_err());
        assert!(parse("42", &json!({"code":200,"tweet":{"id":"42","text":"Short","truncated":true}})).is_err());
        assert!(parse("42", &json!({"code":200,"tweet":{"id":"42","text":""}})).is_err());
    }
}
