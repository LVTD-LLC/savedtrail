pub(crate) mod markdown_view;

use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use maud::html;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Search {
    pub q: String,
    pub source: String,
    pub limit: Option<u32>,
    pub page: Option<u32>,
}

#[derive(Deserialize, Serialize)]
#[cfg_attr(feature = "api", derive(utoipa::ToSchema))]
pub struct Origin {
    pub source: String,
    pub saved_at: String,
    pub homepage: Option<String>,
    pub language: Option<String>,
    pub license: Option<String>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "api", derive(utoipa::ToSchema))]
pub struct Item {
    #[serde(skip)]
    #[cfg_attr(feature = "api", schema(ignore))]
    pub bookmark_id: Uuid,
    #[serde(skip)]
    #[cfg_attr(feature = "api", schema(ignore))]
    show_content: bool,
    /// Text imported from the saved item, independent of the owner's notes.
    pub content: String,
    /// The part of the notes, description or imported text that best matches `q`.
    /// Empty without `q`, or when only the title, link or tags matched.
    pub passage: String,
    pub x_status: Option<String>,
    pub x_media: Vec<String>,
    pub context: String,
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[cfg_attr(feature="api",schema(value_type=Option<String>,format=DateTime))]
    pub published_at: Option<time::OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[cfg_attr(feature="api",schema(value_type=String,format=DateTime))]
    pub updated_at: time::OffsetDateTime,
    #[cfg_attr(feature="api",schema(value_type=Vec<Origin>))]
    pub origins: sqlx::types::Json<Vec<Origin>>,
    pub title: String,
    pub url: String,
    pub source: String,
    #[serde(with = "time::serde::rfc3339")]
    #[cfg_attr(feature="api",schema(value_type=String,format=DateTime))]
    pub saved_at: time::OffsetDateTime,
}

pub struct Results {
    pub items: Vec<Item>,
    pub page: u32,
    pub next_page: Option<u32>,
}

impl Search {
    fn link(&self, source: &str, page: u32) -> String {
        let mut url = reqwest::Url::parse("https://savedtrail.com/library").expect("static URL");
        {
            let mut query = url.query_pairs_mut();
            if !self.q.is_empty() {
                query.append_pair("q", &self.q);
            }
            if !source.is_empty() {
                query.append_pair("source", source);
            }
            if let Some(size) = self.limit {
                query.append_pair("limit", &size.to_string());
            }
            if page > 1 {
                query.append_pair("page", &page.to_string());
            }
        }
        match url.query() {
            Some(q) if !q.is_empty() => format!("/library?{q}"),
            _ => "/library".into(),
        }
    }
}

// Keep saved video links private to the website, including annotated links
// retained when the import was retired.
pub(crate) const YOUTUBE_URL: &str =
    r"^https?://([^. /]+\.)*(youtube\.com|youtu\.be|youtube-nocookie\.com)\.?(:[0-9]+)?(/|$)";

enum Audience {
    Website,
    #[cfg(feature = "api")]
    ConnectedApp,
}

#[cfg(feature = "api")]
pub(crate) async fn search_for_app(
    state: &SharedState,
    owner: Uuid,
    query: &Search,
    default_limit: u32,
) -> Result<Results, AppError> {
    lookup(state, owner, query, default_limit, None, Audience::ConnectedApp).await
}

pub(crate) async fn search(
    state: &SharedState,
    owner: Uuid,
    query: &Search,
    default_limit: u32,
) -> Result<Results, AppError> {
    lookup(state, owner, query, default_limit, None, Audience::Website).await
}

async fn lookup(
    state: &SharedState,
    owner: Uuid,
    query: &Search,
    default_limit: u32,
    id: Option<Uuid>,
    audience: Audience,
) -> Result<Results, AppError> {
    let website = matches!(audience, Audience::Website);
    let limit = query.limit.unwrap_or(default_limit);
    let page = query.page.unwrap_or(1);
    let source = query.source.to_ascii_lowercase();
    let terms: Vec<String> = query.q.split_whitespace().map(str::to_owned).collect();
    if !(1..=100).contains(&limit)
        || page == 0
        || page == u32::MAX
        || query.q.len() > 1024
        || terms.len() > 32
        || !matches!(source.as_str(), "" | "manual" | "github" | "raindrop" | "x" | "reddit" | "chrome")
    {
        return Err(AppError::Status(
            StatusCode::BAD_REQUEST,
            "Use up to 32 words (1024 bytes), a supported source, limit 1–100 and page starting at 1.".into(),
        ));
    }
    let offset = i64::from(page - 1) * i64::from(limit);
    // A search is ranked: pick the page's bookmarks first, then load them by id.
    let ranked = if id.is_none() && !terms.is_empty() {
        Some(rank(state, owner, &query.q, &terms, &source, website).await?)
    } else {
        None
    };
    let chosen: Option<Vec<Uuid>> = ranked
        .as_ref()
        .map(|ranked| ranked.order.iter().skip(offset as usize).take(limit as usize + 1).copied().collect());
    let (filter, skip): (&[String], i64) = if chosen.is_some() { (&[], 0) } else { (&terms, offset) };
    let mut items = sqlx::query_as!(
        Item,
        r#"
        SELECT bookmark_id,title,url,source,saved_at,context,author,description,tags,published_at,updated_at,
          '' AS "passage!",
          CASE WHEN $6::uuid IS NULL THEN true ELSE
              (SELECT show_bookmark_content FROM users WHERE id=$1) END AS "show_content!",
          x.status AS "x_status?", COALESCE(x.media,'{}') AS "x_media!",
          CASE WHEN $6::uuid IS NULL THEN left(i.content,10000) ELSE i.content END AS "content!",
          COALESCE((SELECT jsonb_agg(jsonb_build_object(
            'source',o.source,'saved_at',o.saved_at,
            'homepage',o.homepage,'language',o.language,'license',o.license) ORDER BY o.saved_at DESC,o.source,o.external_id)
            FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url)), '[]') AS "origins!: _"
        FROM saved_items i LEFT JOIN x_posts x USING(user_id,url)
        WHERE user_id = $1 AND (x.status IS NULL OR x.status='ready')
          AND ($7 OR url !~* $8)
          AND ($9::uuid[] IS NULL OR bookmark_id = ANY($9))
          AND ($6 IS NULL OR bookmark_id=$6) AND ($2 = '' OR lower(source) = $2 OR EXISTS (
          SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url) AND lower(o.source)=$2
        ))
          AND NOT EXISTS (
            SELECT FROM unnest($3::text[]) AS term
            WHERE strpos(lower(concat_ws(' ',title,url,source,context,saved_at::date,author,description,
                published_at::date,array_to_string(tags,' '))), lower(term)) = 0
            AND strpos(lower(content), lower(term)) = 0
            AND NOT EXISTS (
              SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url)
              AND strpos(lower(concat_ws(' ',o.source,o.saved_at::date,o.homepage,o.language,o.license)),lower(term)) > 0
            )
          )
        ORDER BY saved_at DESC, url LIMIT $4 OFFSET $5
        "#,
        owner,
        source,
        filter,
        i64::from(limit) + 1,
        skip,
        id,
        website,
        YOUTUBE_URL,
        chosen.as_deref()
    )
    .fetch_all(&state.pool)
    .await?;
    if let (Some(ranked), Some(chosen)) = (&ranked, &chosen) {
        // A bookmark deleted since ranking is simply absent; the rest keep their order.
        items.sort_by_key(|item| chosen.iter().position(|id| *id == item.bookmark_id));
        let more = chosen.len() > limit as usize;
        items.retain(|item| !more || item.bookmark_id != chosen[limit as usize]);
        explain(state, owner, &query.q, ranked, &mut items).await?;
        return Ok(Results { items, page, next_page: more.then_some(page + 1) });
    }
    let next_page = (items.len() > limit as usize).then_some(page + 1);
    items.truncate(limit as usize);
    Ok(Results { items, page, next_page })
}

/// Sources whose imported text is Markdown (READMEs, Reddit posts, captured pages).
pub(crate) fn is_markdown(source: &str) -> bool {
    matches!(source, "GitHub" | "Reddit" | "Manual")
}

/// Bookmarks matching a search, best first, with the passage that matched by meaning.
struct Ranked {
    order: Vec<Uuid>,
    /// Bookmark and the ordinal of its nearest passage.
    nearest: Vec<(Uuid, i32)>,
}

/// Results past this many are not reachable by paging; refine the search instead.
const MAX_RANKED: i64 = 1000;

/// Rank every bookmark the audience may see. Three signals are fused
/// (`search::fuse`): all words present anywhere (the previous behaviour),
/// how many of the words are present and how prominently, and closeness in meaning
/// when embeddings are configured.
async fn rank(
    state: &SharedState,
    owner: Uuid,
    q: &str,
    terms: &[String],
    source: &str,
    website: bool,
) -> Result<Ranked, AppError> {
    #[cfg(feature = "qdrant")]
    let (nearest, strengths): (Vec<(Uuid, i32)>, Vec<f32>) = crate::search::semantic::nearest(state, owner, q)
        .await
        .into_iter()
        .map(|found| ((found.bookmark_id, found.ordinal), found.strength))
        .unzip();
    #[cfg(not(feature = "qdrant"))]
    let (nearest, strengths): (Vec<(Uuid, i32)>, Vec<f32>) = (Vec::new(), Vec::new());
    let nearest_ids: Vec<Uuid> = nearest.iter().map(|found| found.0).collect();
    // Filler ("that … I saw a few months ago") must not pull in bookmarks that share only those words.
    let about = crate::search::terms(q).join(" ");
    let about = if about.is_empty() { q } else { about.as_str() };
    let candidates = sqlx::query_as!(
        crate::search::Candidate,
        r#"
        WITH wanted AS (
            -- Any of the words: "open source alternative" also finds pages with two of the three.
            SELECT NULLIF(replace(plainto_tsquery('english', $3)::text, ' & ', ' | '), '')::tsquery AS any_word,
              ARRAY(SELECT quote_literal(lexeme)::tsquery FROM unnest(to_tsvector('english', $3))) AS words
        )
        SELECT bookmark_id AS id, exact AS "exact!", rank AS "rank!" FROM (
            SELECT i.bookmark_id, i.saved_at, i.url,
              NOT EXISTS (
                SELECT FROM unnest($4::text[]) AS term
                WHERE strpos(lower(concat_ws(' ',title,url,source,context,saved_at::date,author,description,
                    published_at::date,array_to_string(tags,' '))), lower(term)) = 0
                AND strpos(lower(content), lower(term)) = 0
                AND NOT EXISTS (
                  SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url)
                  AND strpos(lower(concat_ws(' ',o.source,o.saved_at::date,o.homepage,o.language,o.license)),lower(term)) > 0
                )
              ) AS exact,
              -- How many of the words are present, then how prominently (0 to 1).
              CASE WHEN i.search_document @@ w.any_word THEN (
                  (SELECT count(*) FROM unnest(w.words) AS word WHERE i.search_document @@ word)
                  + ts_rank_cd(i.search_document, w.any_word, 33))::real ELSE 0 END AS rank
            FROM saved_items i LEFT JOIN x_posts x USING(user_id,url) CROSS JOIN wanted w
            WHERE i.user_id = $1 AND (x.status IS NULL OR x.status='ready')
              AND ($6 OR i.url !~* $7)
              AND ($2 = '' OR lower(i.source) = $2 OR EXISTS (
                SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url) AND lower(o.source)=$2
              ))
        ) found
        WHERE exact OR rank > 0 OR bookmark_id = ANY($5)
        ORDER BY (bookmark_id = ANY($5)) DESC, exact DESC, rank DESC, saved_at DESC, url LIMIT $8
        "#,
        owner,
        source,
        about,
        terms,
        &nearest_ids,
        website,
        YOUTUBE_URL,
        MAX_RANKED
    )
    .fetch_all(&state.pool)
    .await?;
    let semantic: Vec<(Uuid, f32)> = nearest_ids.iter().copied().zip(strengths).collect();
    Ok(Ranked { order: crate::search::fuse(&candidates, &semantic), nearest })
}

/// Fill in the passage that explains each result on the page.
async fn explain(
    state: &SharedState,
    owner: Uuid,
    q: &str,
    ranked: &Ranked,
    items: &mut [Item],
) -> Result<(), AppError> {
    let ids: Vec<Uuid> = items.iter().map(|item| item.bookmark_id).collect();
    let (near_ids, near_ordinals): (Vec<Uuid>, Vec<i32>) =
        ranked.nearest.iter().filter(|found| ids.contains(&found.0)).copied().unzip();
    // Whole text, not the list preview: the matching part can be far into a long page.
    let texts = sqlx::query!(
        r#"SELECT i.bookmark_id AS "bookmark_id!", i.source AS "source!", i.context AS "context!",
             i.description AS "description!",
             left(i.content, 200000) AS "content!",
             p.body AS "nearest?"
           FROM saved_items i
           LEFT JOIN unnest($3::uuid[], $4::int[]) AS n(bookmark_id, ordinal) ON n.bookmark_id = i.bookmark_id
           LEFT JOIN saved_passages p
             ON (p.bookmark_id, p.ordinal) = (n.bookmark_id, n.ordinal) AND p.user_id = i.user_id
           WHERE i.user_id = $1 AND i.bookmark_id = ANY($2)"#,
        owner,
        &ids,
        &near_ids,
        &near_ordinals
    )
    .fetch_all(&state.pool)
    .await?;
    let terms = crate::search::terms(q);
    for mut text in texts {
        // Passages are read as plain sentences, wherever the reader renders Markdown.
        if is_markdown(&text.source) {
            text.content = markdown_view::plain(&text.content);
            text.nearest = text.nearest.as_deref().map(markdown_view::plain);
        }
        if let Some(item) = items.iter_mut().find(|item| item.bookmark_id == text.bookmark_id) {
            item.passage = crate::search::explain(
                &[&text.context, &text.content, &text.description],
                text.nearest.as_deref(),
                &terms,
            );
            // A bookmark with no text of its own is stored under its title, which is already shown.
            if item.passage == item.title {
                item.passage.clear();
            }
        }
    }
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct BookmarkForm {
    edit: bool,
    tags: String,
    context: String,
    title: String,
    url: String,
}

pub(crate) fn validate_bookmark<'a>(
    url: &str,
    title: &'a str,
    context: Option<&'a str>,
) -> Result<(reqwest::Url, &'a str, &'a str), AppError> {
    let url = reqwest::Url::parse(url.trim())
        .ok()
        .filter(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.host().is_some()
                && u.as_str().len() <= 1800
                && u.username().is_empty()
                && u.password().is_none()
        })
        .ok_or_else(|| {
            AppError::Status(StatusCode::BAD_REQUEST, "Enter a valid HTTP or HTTPS link under 1800 bytes.".into())
        })?;
    let title = title.trim();
    if title.is_empty() || title.len() > 500 || title.contains('\0') {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Enter a title under 500 bytes.".into()));
    }
    Ok((url, title, checked_context(context.unwrap_or_default())?))
}

#[derive(Deserialize)]
pub struct Capture {
    url: String,
    title: String,
    context: Option<String>,
    content: Option<String>,
    #[serde(default)]
    page_markdown: bool,
    #[serde(default, with = "time::serde::rfc3339::option")]
    saved_at: Option<time::OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    published_at: Option<time::OffsetDateTime>,
    edit_title: Option<String>,
    edit_context: Option<String>,
}

#[derive(Serialize)]
pub struct Details {
    pub(crate) title: String,
    pub(crate) context: String,
}

/// A second capture must not replace the owner's notes with page text.
/// Only explicit edits change the title or context. Keep the more complete
/// source text if a later capture only sees a collapsed post. A fresh
/// page extraction can remove noise or private links from a longer snapshot.
pub async fn capture(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Capture>,
) -> Result<axum::Json<Details>, AppError> {
    let (url, title, context) = validate_bookmark(
        &input.url,
        input.edit_title.as_deref().unwrap_or(&input.title),
        input.edit_context.as_deref().or(input.context.as_deref()),
    )?;
    let content = input.content.as_deref().unwrap_or_default().trim();
    if content.contains('\0') || content.chars().count() > 10_000 {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Use up to 10000 characters of content.".into()));
    }
    if input
        .saved_at
        .is_some_and(|date| date < time::OffsetDateTime::UNIX_EPOCH || date > time::OffsetDateTime::now_utc())
    {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Use a past save date.".into()));
    }
    // A repeat backfill can correct an import-time timestamp. A later
    // capture or an edit without a date must never move a bookmark forward.
    let item = sqlx::query_as!(
        Details,
        "INSERT INTO saved_items(user_id,url,title,source,context,content,saved_at,author,published_at)
         VALUES ($1,$2,$3,capture_source($2),$4,$7,COALESCE($8,now()),capture_author($2),$9)
         ON CONFLICT(user_id,url) DO UPDATE SET
         source=CASE WHEN EXCLUDED.source='X' THEN 'X' ELSE saved_items.source END,
         author=COALESCE(NULLIF(saved_items.author,''),EXCLUDED.author),
         published_at=COALESCE(saved_items.published_at,EXCLUDED.published_at),
         saved_at=LEAST(saved_items.saved_at, EXCLUDED.saved_at),
         title=CASE WHEN $5 THEN EXCLUDED.title ELSE saved_items.title END,
         context=CASE WHEN $6 THEN EXCLUDED.context ELSE saved_items.context END,
         content=CASE WHEN ($10 AND saved_items.source='Manual' AND EXCLUDED.source='Manual' AND EXCLUDED.content<>'')
                        OR char_length(EXCLUDED.content) >= char_length(saved_items.content)
                      THEN EXCLUDED.content ELSE saved_items.content END
         RETURNING title, context",
        user.id,
        url.as_str(),
        title,
        context,
        input.edit_title.is_some(),
        input.edit_context.is_some(),
        content,
        input.saved_at,
        input.published_at,
        input.page_markdown
    )
    .fetch_one(&state.pool)
    .await?;
    Ok(axum::Json(item))
}

pub async fn save(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<BookmarkForm>,
) -> Result<Response, AppError> {
    match input.store(&state, user.id).await {
        Ok(()) => Ok(Redirect::to("/library").into_response()),
        Err(AppError::Status(StatusCode::BAD_REQUEST, message)) => {
            let body = html! {
                section class="workspace" {
                    h1 { "Bookmark" }
                    p class="alert" role="alert" { (message) }
                    (bookmark_form(&input.url, (!input.edit).then_some(input.title.as_str()), &input.tags, &input.context))
                    a href="/library" { "Back to library" }
                }
            };
            Ok(crate::routes::html(
                StatusCode::UNPROCESSABLE_ENTITY,
                views::layout(&state, views::Page { title: "Bookmark", path: "/library", user: Some(&user), body }),
            ))
        }
        Err(err) => Err(err),
    }
}

impl BookmarkForm {
    async fn store(&self, state: &SharedState, owner: Uuid) -> Result<(), AppError> {
        if self.tags.contains('\0') || self.url.contains('\0') {
            return Err(AppError::Status(
                StatusCode::BAD_REQUEST,
                "Check the link and tags for invalid characters.".into(),
            ));
        }
        // One per line keeps commas and slashes in imported names intact.
        let tags: Vec<_> = self.tags.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
        if self.edit {
            let context = checked_context(&self.context)?;
            let changed = sqlx::query!(
                "UPDATE saved_items SET context=$3,tags=bookmark_tags($4) WHERE user_id=$1 AND url=$2",
                owner,
                self.url,
                context,
                &tags as &[&str]
            )
            .execute(&state.pool)
            .await?;
            if changed.rows_affected() == 0 {
                return Err(AppError::Status(StatusCode::NOT_FOUND, "Bookmark not found.".into()));
            }
            return Ok(());
        }
        let (url, title, context) = validate_bookmark(&self.url, &self.title, Some(&self.context))?;
        sqlx::query!(
            "INSERT INTO saved_items(user_id,url,title,source,context,tags,author)
         VALUES ($1,$2,$3,capture_source($2),$4,bookmark_tags($5),capture_author($2))
        ON CONFLICT(user_id,url) DO UPDATE SET title=EXCLUDED.title,
        source=CASE WHEN EXCLUDED.source='X' THEN 'X' ELSE saved_items.source END,
        tags=bookmark_tags(saved_items.tags || EXCLUDED.tags),
        author=COALESCE(NULLIF(saved_items.author,''),EXCLUDED.author),
        context=COALESCE(NULLIF(EXCLUDED.context,''),saved_items.context)",
            owner,
            url.as_str(),
            title,
            context,
            &tags as &[&str]
        )
        .execute(&state.pool)
        .await?;
        Ok(())
    }
}

fn checked_context(value: &str) -> Result<&str, AppError> {
    if value.contains('\0') || value.chars().count() > 4000 {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Use up to 4000 characters of context.".into()));
    }
    Ok(value.trim())
}

fn bookmark_form(url: &str, title: Option<&str>, tags: &str, context: &str) -> maud::Markup {
    html! {
        form class="form" method="post" action="/library" {
            @if let Some(title) = title {
                label { "URL" input required type="url" name="url" value=(url) maxlength="1800" placeholder="https://"; }
                label { "Title" input required name="title" value=(title) maxlength="500" placeholder="Link title"; }
            } @else {
                input type="hidden" name="edit" value="true";
                input type="hidden" name="url" value=(url);
            }
            label { "Tags (one per line)" textarea name="tags" rows="2" placeholder="Add tags" { (tags) } }
            label { "Your context" textarea name="context" maxlength="4000" placeholder="When, where or why did you save this?" { (context) } }
            button class="btn btn-primary" { @if title.is_some() { "Save link" } @else { "Save changes" } }
        }
    }
}

/// A passage with the query's words marked.
fn marked(passage: &str, terms: &[String]) -> maud::Markup {
    let mut parts: Vec<(&str, bool)> = Vec::new();
    let mut at = 0;
    for (start, end) in crate::search::occurrences(passage, terms) {
        parts.push((&passage[at..start], false));
        parts.push((&passage[start..end], true));
        at = end;
    }
    parts.push((&passage[at..], false));
    html! {
        @for (text, hit) in parts {
            @if hit { mark { (text) } } @else { (text) }
        }
    }
}

pub(crate) fn symbol(source: &str) -> maud::Markup {
    match source {
        "GitHub" => views::pages::github_logo(),
        "X" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {path fill-rule="evenodd" d="M2 3h6.5l4.8 6.5L19 3h2.6l-7.1 8.1L22 21h-6.5l-5.3-7L4 21H1.5l7.5-8.6ZM5.5 4.7l10.9 14.6h2.1L7.6 4.7Z" {}}}
        }
        "Raindrop" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" { path d="M12 1C10 5 4 10 4 15a8 8 0 0 0 16 0c0-5-6-10-8-14Z" {} }}
        }
        "Reddit" => html! {
            svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {
                path fill-rule="evenodd" d="M12 8c4.4 0 8 2.7 8 6s-3.6 6-8 6-8-2.7-8-6 3.6-6 8-6ZM9 12.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm6 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z" {}
                path fill="none" stroke="currentColor" stroke-width="1.6" d="m12 8 1-4.5 4 1" {}
                circle cx="18.5" cy="4.8" r="1.7" {}
                circle cx="4.6" cy="10.6" r="1.9" {}
                circle cx="19.4" cy="10.6" r="1.9" {}
            }
        },
        "Chrome" => html! {
            svg viewBox="0 0 24 24" aria-hidden="true" {
                path fill="#ea4335" d="M2.47 6.5A11 11 0 0 1 22 7.42H12L7.8 15.7Z" {}
                path fill="#34a853" d="M2.47 6.5 8 16h7l-4 6.95A11 11 0 0 1 2.47 6.5" {}
                path fill="#fbbc04" d="M22 7.42A11 11 0 0 1 11 22.95l6-10.4-5-5.13Z" {}
                circle cx="12" cy="12" r="4.6" fill="#4285f4" stroke="white" {}
            }
        },
        _ => {
            html! {svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" {path d="M5 3h14v18l-7-5-7 5z" {}}}
        }
    }
}
pub async fn detail(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<Response, AppError> {
    let item = lookup(&state, user.id, &Search::default(), 1, Some(id), Audience::Website)
        .await?
        .items
        .pop()
        .ok_or_else(|| AppError::Status(StatusCode::NOT_FOUND, "Bookmark not found.".into()))?;
    let url = reqwest::Url::parse(&item.url).ok();
    let host = url.as_ref().and_then(|u| u.host_str()).unwrap_or(&item.url);
    // Extension titles include a preview of the same post we display in full.
    let post_author = item.title.split_once(" — ").map(|(author, _)| author).filter(|author| {
        item.source == "X" && !item.content.is_empty() && (author.starts_with("X · @") || *author == "X")
    });
    let body = html! {
        article class="workspace bookmark-reader" {
            div class="reader-tools" {
                a href="/library" {"← Library"}
                a class="btn" href=(item.url) target="_blank" rel="noopener noreferrer" {"Open original ↗"}
            }
            header class="reader-head" {
                div class="reader-meta" {
                    (symbol(&item.source)) (item.source) " · " (views::short_date(item.saved_at))
                    @if host != item.source { " · " (host) }
                }
                h1 { (post_author.unwrap_or(&item.title)) }
                @if post_author.is_none() && !item.author.is_empty() { p { "By " (item.author) } }
                @if let Some(date) = item.published_at { p { "Published " time datetime=(date.date()) { (views::short_date(date)) } } }
                @if !item.description.is_empty() { p class="origin-note" { (item.description) } }
                @for tag in &item.tags { span class="bookmark-tag" {"#" (tag)} }
                @for origin in item.origins.iter() {
                    div class="reader-origin" {
                        @if origin.source!=item.source {strong {(origin.source)}}
                        @if let Some(language)=&origin.language { span {(language)} }
                        @if let Some(license)=&origin.license { span {(license)} }
                        @if let Some(site) = &origin.homepage { a href=(site) target="_blank" rel="noopener noreferrer nofollow" { (site) " ↗" } }
                    }
                }
            }
            @let has_text = !item.content.is_empty() && item.content!=item.title;
            @if has_text || !item.x_media.is_empty() {
                details class="reader-content" open[item.show_content] {
                    summary {
                        @if item.source=="GitHub" { "README" } @else { "Content" }
                        span class="reader-show" { "Show" }
                        span class="reader-hide" { "Hide" }
                    }
                    @if has_text {
                        @if matches!(item.source.as_str(), "GitHub" | "Reddit" | "Manual") {
                            div class="prose readme" { (markdown_view::render(&item.content, url.as_ref(), item.source == "GitHub")) }
                        } @else {
                            div class="origin-note" .reader-post[post_author.is_some()] { (item.content) }
                        }
                    }
                    @if item.x_status.as_deref()==Some("ready") && crate::x_posts::missing_article(&item.content) {
                        form method="post" action={"/library/items/" (id) "/article"} {
                            button class="btn" {"Fetch X article"}
                            p {"Refresh in a moment. Only public articles returned by FxTwitter can be added."}
                        }
                    }
                    @for (index, link) in item.x_media.iter().enumerate() {
                        @if crate::x_posts::photo_url(link).is_some() {
                            img class="post-photo" loading="lazy" decoding="async" alt={"X photo " (index+1)}
                                src={"/library/items/" (id) "/photos/" (index)} ;
                        } @else {
                            p { a href=(link) target="_blank" rel="noopener noreferrer" { "Open attachment " (index + 1) } }
                        }
                    }
                }
            }
            (bookmark_form(&item.url, None, &item.tags.join("\n"), &item.context))

        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(&state, views::Page { title: "Bookmark", path: "/library", user: Some(&user), body }),
    ))
}

pub async fn page(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    headers: axum::http::HeaderMap,
    Query(query): Query<Search>,
) -> Result<Response, AppError> {
    #[cfg(feature = "posthog")]
    crate::analytics::record_user(&user);
    #[cfg(feature = "api")]
    if let Some(resume) = crate::oauth_server::resume(&headers, state.cfg.secure_cookies()) {
        return Ok(resume);
    }
    #[cfg(not(feature = "api"))]
    let _ = headers;
    let results = search(&state, user.id, &query, 30).await?;
    let marks = crate::search::terms(&query.q);
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM saved_items LEFT JOIN x_posts x USING(user_id,url)
        WHERE user_id=$1 AND (x.status IS NULL OR x.status='ready')"#,
        user.id
    )
    .fetch_one(&state.pool)
    .await?;
    let body = html! {
        section class="workspace" {
            div class="work-head" {
                h1 { "Library" sup { (total) } }
                a class="btn btn-primary" href="/integrations" { span aria-hidden="true" { "+" } "Add integration" }
            }
            form class="lookup" role="search" method="get" action="/library" {
                svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" { circle cx="10" cy="10" r="7" {} path d="m15 15 6 6" {} }
                input type="search" name="q" aria-label="Search bookmarks" placeholder="Describe what you remember, or type a few words" value=(query.q) maxlength="1024";
                @if !query.source.is_empty(){input type="hidden" name="source" value=(query.source);}
                @if !query.q.is_empty(){a href=(Search::default().link(&query.source,1)) aria-label="Clear search" { "×" }}
                button type="submit" { "Search" }
            }
            div class="tools-row" {
                nav aria-label="Filter by source" {
                    @for (id,name) in [("","All"),("github","GitHub"),("raindrop","Raindrop"),("x","X"),("reddit","Reddit"),("chrome","Chrome"),("manual","Manual")] {
                        a href=(query.link(id,1)) aria-current=[query.source.eq_ignore_ascii_case(id).then_some("page")] { (name) }
                    }
                }
                details class="quick-save" {
                    summary { "+ Save link" }
                    (bookmark_form("", Some(""), "", ""))
                }
            }
            @if results.items.is_empty(){
                div class="blank" {
                    @if total==0 {
                        (symbol("Manual"))
                        h2 { "Your first bookmark goes here." }
                        p { "Save a link above or import bookmarks from Raindrop, GitHub and Reddit." }
                        a href="/integrations" { "Choose a source →" }
                    } @else {
                        h2 { "No bookmarks found." }
                        a href="/library" { "Clear search and filters" }
                    }
                }
            } @else {
                ul class="entries" {
                    @for item in &results.items {
                        li {
                            a href={ "/library/items/" (item.bookmark_id) } {
                                span class="origin" { (symbol(&item.source)) }
                                span class="entry-text" {
                                    strong { (item.title) }
                                    small { (item.url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')) }
                                    @if !item.context.is_empty(){span class="entry-context" {(item.context)}}
                                    @if !item.passage.is_empty() {
                                        span class="entry-preview entry-passage" {(marked(&item.passage, &marks))}
                                        @if item.source != "GitHub" && !item.description.is_empty() {small {(item.description)}}
                                    } @else if item.source == "GitHub" {
                                        @if !item.description.is_empty() {
                                            span class="entry-preview" {(item.description)}
                                        } @else {
                                            @let preview = markdown_view::preview(&item.content);
                                            @if !preview.is_empty() {span class="entry-preview" {(preview)}}
                                        }
                                    } @else {
                                        @if !item.content.is_empty() {
                                            @let preview = if matches!(item.source.as_str(), "Reddit" | "Manual") {
                                                markdown_view::preview(&item.content)
                                            } else {
                                                item.content.chars().take(280).collect::<String>()
                                            };
                                            @if !preview.is_empty() {span class="entry-preview" {(preview)}}
                                        }
                                        @if !item.description.is_empty() {small {(item.description)}}
                                    }
                                    @for tag in item.tags.iter().take(5) {span class="bookmark-tag" {"#" (tag)}}
                                    @for origin in item.origins.iter().take(3) {
                                        @if let Some(language)=&origin.language {span class="bookmark-tag" {(language)}}
                                    }
                                }
                                span class="entry-source" { (item.source) }
                                time datetime=(item.saved_at.date()) { (views::short_date(item.saved_at)) }
                                span class="out" aria-hidden="true" { "›" }
                            }
                        }
                    }
                }
            }
            @if results.page>1 || results.next_page.is_some(){
                nav class="pager" aria-label="Bookmark pages" {
                    @if results.page>1 {a href=(query.link(&query.source,results.page-1)) { "← Previous" }}
                    span { "Page " (results.page) }
                    @if let Some(next)=results.next_page {a href=(query.link(&query.source,next)) { "Next →" }}
                }
            }
            @if cfg!(feature="mcp"){a class="agent-jump" href="/integrations#agents" { "Search with your agent →" }}
        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(&state, views::Page { title: "Library", path: "/library", user: Some(&user), body }),
    ))
}

#[derive(Deserialize)]
pub struct Notice {
    github: Option<String>,
    raindrop: Option<String>,
}
pub async fn integrations(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Query(notice): Query<Notice>,
) -> Result<Response, AppError> {
    let x_connected = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT FROM x_posts WHERE user_id=$1 AND status='ready') AS "connected!""#,
        user.id
    )
    .fetch_one(&state.pool)
    .await?;
    let sources = crate::sync::statuses(&state, user.id).await?;
    let chrome = crate::browser_bookmarks::summary(&state, user.id).await?;
    let reddit = crate::reddit::summary(&state, user.id).await?;
    let raindrop = sources.iter().find(|row| row.source == "Raindrop");
    #[cfg(feature = "github")]
    let github_enabled = state.social_login.get("github").is_some();
    #[cfg(not(feature = "github"))]
    let github_enabled = false;
    let github = sources.iter().find(|row| row.source == "GitHub");
    let site = state.cfg.site_url.trim_end_matches('/');
    let body = html! {
        section class="workspace integrations" {
            div class="work-head" { h1 { "Integrations" } a href="/library" { "← Library" } }
            @if notice.github.as_deref() == Some("failed") { div class="alert" role="alert" { "GitHub connection didn’t finish. Try again in this browser." } }
            @match notice.raindrop.as_deref() {
                Some("failed") => div class="alert" role="alert" { "We couldn’t verify the Raindrop sign-in. Start again in this browser." },
                Some("denied") => div class="alert" role="alert" { "Raindrop did not grant access. Try connecting again." },
                Some("exchange") => div class="alert" role="alert" { "We couldn’t get an access token from Raindrop. Try connecting again." },
                Some("queued") => div class="alert" role="status" {"Raindrop refresh queued. Existing notes will be preserved."},
                Some("busy") => div class="alert" role="status" {"Refresh unavailable. Check your connection or wait five minutes after the last sync."},
                Some("connected") if raindrop.is_some() => div class="alert" role="status" { "Raindrop connected. Your bookmarks will appear in Library as they sync." },
                Some("disconnected") if raindrop.is_none() => div class="alert" role="status" { "Disconnected. Imported links remain in your library." },
                _ => {}
            }
            div class="sources" {
                section class="source" {
                    span class="source-icon raindrop" { (symbol("Raindrop")) }
                    div {
                        h2 { "Raindrop" }
                        p { @if let Some(row)=raindrop { (row.label()) } @else { "Sync bookmarks from all your collections daily." } }
                    }
                    div class="source-actions" {
                        @if raindrop.is_some() {
                            form method="post" action="/integrations/raindrop/refresh" {button class="btn" {"Refresh all bookmarks"}}
                            form method="post" action="/integrations/raindrop/disconnect" { button class="btn disconnect" aria-label="Disconnect Raindrop" { "Disconnect" } }
                        } @else if state.raindrop.is_some(){
                            form method="post" action="/integrations/raindrop/connect" {button class="btn btn-primary" aria-label="Connect Raindrop" { "Connect" }}
                        } @else {span { "Currently unavailable" }}
                    }
                }
                section class="source" {
                    span class="source-icon" { (symbol("GitHub")) }
                    div {
                        h2 { "GitHub stars" }
                        p { @if let Some(row)=github { "@" (row.github_login.as_deref().unwrap_or_default()) " · " (row.label()) } @else { "Sync public stars daily without changing how you sign in." } }
                    }
                    div class="source-actions" {
                        @if github.is_some(){
                            form method="post" action="/integrations/github/disconnect" { button class="btn disconnect" aria-label="Disconnect GitHub" { "Disconnect" } }
                        } @else if github_enabled {
                            form method="post" action="/integrations/github/connect" {
                                button class="btn btn-primary" aria-label="Connect GitHub" { "Connect" }
                            }
                        } @else { span { "Currently unavailable" } }
                    }
                }
                section class="source" {
                    span class="source-icon" { (symbol("Chrome")) }
                    div {
                        h2 { "Chrome extension" }
                        p { "Save pages and highlighted text from your toolbar. Use the Chrome profile where you’re signed in to " (views::SITE_NAME) "." }
                    }
                    div class="source-actions" {
                        a class="btn btn-primary" target="_blank" rel="noopener noreferrer"
                            href="https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid" { "Add to Chrome" }
                    }
                }
                section class="source" {
                    span class="source-icon" { (symbol("Chrome")) }
                    div {
                        h2 { "Chrome bookmarks" }
                        p { @if chrome.links > 0 {
                                (chrome.links) " links synced"
                                @if let Some(at)=chrome.last_sync { " · last update " (views::short_date(at)) }
                                ". Turn sync off from the extension."
                            } @else { "Sync your browser bookmarks with the Chrome extension. Folders become tags." } }
                    }
                    details {
                        summary { "How to sync bookmarks" }
                        ol class="import-steps" {
                            li { "Add the Chrome extension and sign in to " (views::SITE_NAME) " in the same Chrome profile." }
                            li { "Click " (views::SITE_NAME) " in the toolbar, choose " strong { "Turn on bookmark sync" }
                                " and allow access to bookmarks when Chrome asks." }
                            li { "Existing bookmarks import in the background. New, renamed and moved bookmarks follow while Chrome is open." }
                        }
                        p { "Only the address, title, folder names and date of each bookmark leave Chrome. Links that look private are skipped. Deleting a bookmark in Chrome keeps it in Library." }
                    }
                }
                section class="source" {
                    span class="source-icon" { (symbol("X")) }
                    div {
                        h2 { "X (Twitter) bookmarks" }
                        p { @if x_connected { "Connected via Chrome. Run the extension again for new bookmarks." }
                            @else { "Import with the Chrome extension. Run it again for new bookmarks." } }
                    }
                    div class="source-actions" {
                        a class="btn" href="https://x.com/i/history" target="_blank" rel="noopener noreferrer" { "Open X history ↗" }
                    }
                    details {
                        summary { "How to import bookmarks" }
                        ol class="import-steps" {
                            li { "Sign in to X, open History and select " strong { "Bookmarks" } ". Clear any text selection." }
                            li { "Click " (views::SITE_NAME) " in the toolbar, choose " strong { "Start background import" }
                                " and allow temporary access when Chrome asks." }
                            li { "Once you see " strong { "Importing X bookmarks" } ", you can close the X tab. Keep Chrome open and stay signed in to both accounts. Reopen the extension to check progress, pause or resume." }
                        }
                        p { (views::SITE_NAME) " sends post IDs to FxTwitter for public posts, X articles, image descriptions and attachment links. Only successfully imported posts appear in Library." }
                    }
                }
                section class="source" {
                    span class="source-icon" { (symbol("Reddit")) }
                    div {
                        h2 { "Reddit saved" }
                        p { @if reddit.items > 0 {
                                (reddit.items) " posts and comments imported"
                                @if let Some(at)=reddit.last_import { " · last import " (views::short_date(at)) }
                                ". Run the extension again for new saves."
                            } @else { "Import saved posts and comments with the Chrome extension. Run it again for new saves." } }
                    }
                    div class="source-actions" {
                        a class="btn" href="https://www.reddit.com/user/me/saved" target="_blank" rel="noopener noreferrer" { "Open Reddit saved ↗" }
                    }
                    details {
                        summary { "How to import saved items" }
                        ol class="import-steps" {
                            li { "Sign in to Reddit and open your profile’s " strong { "Saved" } " page." }
                            li { "Click " (views::SITE_NAME) " in the toolbar, choose " strong { "Start background import" }
                                " and allow temporary access to reddit.com when Chrome asks." }
                            li { "Once you see " strong { "Importing Reddit saved items" } ", you can close the Reddit tab. Keep Chrome open and stay signed in to both accounts." }
                        }
                        p { "Chrome reads the list with your Reddit sign-in. " (views::SITE_NAME) " receives each item’s link, title, text, author, community and date, and the top comments under each saved post, never your Reddit password or cookies. Reddit lists only your most recent saves, about 1,000. Items already in Library stay after they drop off that list." }
                    }
                }
            }
            @if cfg!(feature="api"){
                section id="agents" {
                    h2 { "Agent access" }
                    p { "Ask your agent to find a link by topic, domain or source. Agents and the API cannot access YouTube links." }
                    @if cfg!(feature="mcp"){
                        div class="connection" {
                            div { h3 { "MCP" } p { "Paste the setup prompt into your agent, then approve sign-in with SavedTrail." } }
                            div class="endpoint" {code { (site) "/mcp" } button class="btn" type="button" data-copy="mcp" aria-live="polite" { "Copy prompt" }
                                textarea id="setup-prompt" aria-label="Agent setup prompt" readonly hidden {
                                    "Connect SavedTrail to this agent as a remote MCP server named savedtrail using Streamable HTTP at " (site) "/mcp\n"
                                    "Preserve other servers. Start OAuth and give me the sign-in link to approve in my browser. "
                                    "Never ask me to paste a password or token. Verify that search_saved_items is available and report the result. "
                                    "If you cannot configure it directly, give me the steps for this client."
                                } }
                        }
                    }
                    div class="connection" {
                        div { h3 { "REST API" } p { "Send a bearer token with GET requests." } }
                        div class="endpoint" { code { (site) "/api/v1/items" } a class="btn" href="/settings#api-keys" { "API keys" } }
                    }
                    div class="example" {
                        strong { "Try asking" }
                        p { "“Which Rust repositories did I star on GitHub? Give me the links.”" }
                        @if cfg!(feature="docs"){ @if cfg!(feature="mcp"){ a href="/docs/mcp" { "MCP guide ↗" } } a href="/docs/api" { "API guide ↗" } }
                    }
                }
                script defer src=(state.asset_url("integrations.js")) {}
            }
        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(&state, views::Page { title: "Integrations", path: "/integrations", user: Some(&user), body }),
    ))
}
