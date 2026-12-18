use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{Redirect, Response};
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
    pub tags: Vec<String>,
    /// Each entry is a full path, from the root to the leaf.
    pub collections: Vec<String>,
    pub note: String,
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
    /// Bounded excerpt, never the entire long transcript in a result list.
    pub transcript_excerpt: Option<String>,
    pub transcript_manual: Option<bool>,
    /// Text imported from the saved item, independent of the owner's notes.
    pub content: String,
    pub context: String,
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

// One search contract for the browser, REST and MCP. Match words across fields,
// in any order. Never interpret a user's punctuation as SQL wildcards.
pub async fn search(state: &SharedState, owner: Uuid, query: &Search, default_limit: u32) -> Result<Results, AppError> {
    lookup(state, owner, query, default_limit, None).await
}

async fn lookup(
    state: &SharedState,
    owner: Uuid,
    query: &Search,
    default_limit: u32,
    id: Option<Uuid>,
) -> Result<Results, AppError> {
    let limit = query.limit.unwrap_or(default_limit);
    let page = query.page.unwrap_or(1);
    let source = query.source.to_ascii_lowercase();
    let terms: Vec<String> = query.q.split_whitespace().map(str::to_owned).collect();
    if !(1..=100).contains(&limit)
        || page == 0
        || page == u32::MAX
        || query.q.len() > 1024
        || terms.len() > 32
        || !matches!(source.as_str(), "" | "manual" | "github" | "raindrop" | "youtube" | "x")
    {
        return Err(AppError::Status(
            StatusCode::BAD_REQUEST,
            "Use up to 32 words (1024 bytes), source github, raindrop, youtube, x or manual, limit 1–100 and page starting at 1."
                .into(),
        ));
    }
    let offset = i64::from(page - 1) * i64::from(limit);
    let mut items = sqlx::query_as!(
        Item,
        r#"
        SELECT bookmark_id,title, url, source, saved_at, context,
          concat_ws(E'\n\n', nullif(i.content,''),
              (SELECT string_agg(CASE WHEN $6::uuid IS NULL THEN left(o.content,10000) ELSE o.content END,
                 E'\n\n' ORDER BY o.source,o.external_id)
               FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url) AND o.content<>''),
              (SELECT t.body FROM youtube_transcripts t WHERE $6 IS NOT NULL AND (t.user_id,t.url)=(i.user_id,i.url))
          ) AS "content!",
          (SELECT substring(t.body FROM greatest(1,coalesce((SELECT min(nullif(strpos(lower(t.body),lower(word)),0))
             FROM unnest($3::text[]) word),1)-100) FOR 360)
             FROM youtube_transcripts t WHERE (t.user_id,t.url)=(i.user_id,i.url)) AS transcript_excerpt,
          (SELECT t.manual FROM youtube_transcripts t WHERE (t.user_id,t.url)=(i.user_id,i.url)) AS transcript_manual,
          COALESCE((SELECT jsonb_agg(jsonb_build_object(
            'source',o.source,'saved_at',o.saved_at,'tags',o.tags,
            'homepage',o.homepage,'language',o.language,'license',o.license,
            'collections',o.collections,'note',o.note) ORDER BY o.saved_at DESC,o.source,o.external_id)
            FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url)), '[]') AS "origins!: _"
        FROM saved_items i
        WHERE user_id = $1 AND ($6 IS NULL OR bookmark_id=$6) AND ($2 = '' OR lower(source) = $2 OR EXISTS (
          SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url) AND lower(o.source)=$2
        ))
          AND NOT EXISTS (
            SELECT FROM unnest($3::text[]) AS term
            WHERE strpos(lower(title || ' ' || url || ' ' || source || ' ' || context || ' ' || saved_at::date::text), lower(term)) = 0
            AND strpos(lower(content), lower(term)) = 0
            AND NOT EXISTS (SELECT FROM youtube_transcripts t WHERE (t.user_id,t.url)=(i.user_id,i.url)
               AND strpos(lower(t.body),lower(term))>0)
            AND NOT EXISTS (
              SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url)
              AND strpos(lower(concat_ws(' ',o.source,o.saved_at::date,o.note,o.content,o.homepage,o.language,o.license,
                  array_to_string(o.tags,' '),array_to_string(o.collections,' '))),lower(term)) > 0
            )
          )
        ORDER BY saved_at DESC, url LIMIT $4 OFFSET $5
        "#,
        owner,
        source,
        &terms,
        i64::from(limit) + 1,
        offset,
        id
    )
    .fetch_all(&state.pool)
    .await?;
    if id.is_none() {
        for item in &mut items {
            if let Some(excerpt) = &item.transcript_excerpt {
                if !item.content.is_empty() {
                    item.content.push_str("\n\n");
                }
                item.content.push_str(excerpt);
            }
        }
    }
    let next_page = (items.len() > limit as usize).then_some(page + 1);
    items.truncate(limit as usize);
    Ok(Results { items, page, next_page })
}

#[derive(Deserialize)]
pub struct Bookmark {
    context: Option<String>,
    title: String,
    url: String,
}

fn validate_bookmark<'a>(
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
    if title.is_empty() || title.len() > 500 {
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
    #[serde(default, with = "time::serde::rfc3339::option")]
    saved_at: Option<time::OffsetDateTime>,
    edit_title: Option<String>,
    edit_context: Option<String>,
}

#[derive(Serialize)]
pub struct Details {
    title: String,
    context: String,
}

/// A second capture must not replace the owner's notes with page text.
/// Only explicit edits change the title or context. Keep the more complete
/// source text if a later capture only sees a collapsed post.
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
        "INSERT INTO saved_items(user_id,url,title,source,context,content,saved_at)
         VALUES ($1,$2,$3,capture_source($2),$4,$7,COALESCE($8,now()))
         ON CONFLICT(user_id,url) DO UPDATE SET
         source=CASE WHEN EXCLUDED.source='X' THEN 'X' ELSE saved_items.source END,
         saved_at=LEAST(saved_items.saved_at, EXCLUDED.saved_at),
         title=CASE WHEN $5 THEN EXCLUDED.title ELSE saved_items.title END,
         context=CASE WHEN $6 THEN EXCLUDED.context ELSE saved_items.context END,
         content=CASE WHEN char_length(EXCLUDED.content) >= char_length(saved_items.content)
                      THEN EXCLUDED.content ELSE saved_items.content END
         RETURNING title, context",
        user.id,
        url.as_str(),
        title,
        context,
        input.edit_title.is_some(),
        input.edit_context.is_some(),
        content,
        input.saved_at
    )
    .fetch_one(&state.pool)
    .await?;
    Ok(axum::Json(item))
}

pub async fn save(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Bookmark>,
) -> Result<Redirect, AppError> {
    let (url, title, context) = validate_bookmark(&input.url, &input.title, input.context.as_deref())?;
    sqlx::query!(
        "INSERT INTO saved_items(user_id,url,title,source,context) VALUES ($1,$2,$3,capture_source($2),$4)
        ON CONFLICT(user_id,url) DO UPDATE SET title=EXCLUDED.title,
        source=CASE WHEN saved_items.source='YouTube' OR EXCLUDED.source='X'
                    THEN EXCLUDED.source ELSE saved_items.source END,
        context=COALESCE(NULLIF(EXCLUDED.context,''),saved_items.context)",
        user.id,
        url.as_str(),
        title,
        context
    )
    .execute(&state.pool)
    .await?;
    Ok(Redirect::to("/library"))
}

fn checked_context(value: &str) -> Result<&str, AppError> {
    if value.contains('\0') || value.chars().count() > 4000 {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Use up to 4000 characters of context.".into()));
    }
    Ok(value.trim())
}

#[derive(Deserialize)]
pub struct Annotation {
    url: String,
    context: String,
}

pub async fn annotate(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Annotation>,
) -> Result<Redirect, AppError> {
    let context = checked_context(&input.context)?;
    sqlx::query!("UPDATE saved_items SET context=$3 WHERE user_id=$1 AND url=$2", user.id, input.url, context)
        .execute(&state.pool)
        .await?;
    Ok(Redirect::to("/library"))
}

pub(crate) fn symbol(source: &str) -> maud::Markup {
    match source {
        "GitHub" => views::pages::github_logo(),
        "X" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" {path fill-rule="evenodd" d="M2 3h6.5l4.8 6.5L19 3h2.6l-7.1 8.1L22 21h-6.5l-5.3-7L4 21H1.5l7.5-8.6ZM5.5 4.7l10.9 14.6h2.1L7.6 4.7Z" {}}}
        }
        "YouTube" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" { path fill-rule="evenodd" d="M5 4H19Q23 4 23 8V16Q23 20 19 20H5Q1 20 1 16V8Q1 4 5 4 M10 8V16L17 12Z" {} }}
        }
        "Raindrop" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" { path d="M12 1C10 5 4 10 4 15a8 8 0 0 0 16 0c0-5-6-10-8-14Z" {} }}
        }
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
    let item = lookup(&state, user.id, &Search::default(), 1, Some(id))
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
                @if post_author.is_some() {
                    p class="reader-post origin-note" {(item.content)}
                }
                @for origin in item.origins.iter() {
                    div class="reader-origin" {
                        @if origin.source!=item.source {strong {(origin.source)}}
                        @for path in &origin.collections {span {"Collection · " (path)}}
                        @if let Some(language)=&origin.language { span {(language)} }
                        @if let Some(license)=&origin.license { span {(license)} }
                        @if let Some(site) = &origin.homepage { a href=(site) target="_blank" rel="noopener noreferrer nofollow" { (site) " ↗" } }
                    }
                    @for tag in &origin.tags {span class="bookmark-tag" {"#" (tag)}}
                    @if !origin.note.is_empty() && origin.note!=item.context { p class="origin-note" { (origin.note) } }
                }
            }
            @if post_author.is_none() && !item.content.is_empty() && item.content!=item.title {
                h2 { @if item.transcript_excerpt.is_some() { @if item.transcript_manual==Some(true) {"Transcript"} @else {"AI transcript"} } @else {"Content"} }
                div class="origin-note" { (item.content) }
            }
            @if item.transcript_manual.is_some(){
                @if let Some(excerpt)=&item.transcript_excerpt{
                    @if excerpt.is_empty(){p {"No speech detected."}} @else {

                        @if let Some(seconds)=crate::transcript::timestamp(excerpt){
                            a href={(item.url) "&t=" (seconds) "s"} target="_blank" rel="noopener noreferrer" {"Play from " (seconds/60) ":" (format!("{:02}",seconds%60)) " ↗"}
                        }
                    }
                }
                form class="form" method="post" action="/library/transcript" {
                    input type="hidden" name="url" value=(item.url);
                    label {"Add or replace transcript" textarea name="body" required placeholder="Paste authorized text, VTT or SRT (up to 500 KB)" {}}
                    button class="btn" {"Save transcript"}
                }
                @if item.transcript_excerpt.is_some(){
                    form method="post" action="/library/transcript" {
                        input type="hidden" name="url" value=(item.url);
                        input type="hidden" name="body" value="";
                        button class="btn" {"Remove transcript"}
                    }
                }
            }
            form class="form" method="post" action="/library/context" {
                input type="hidden" name="url" value=(item.url);
                label { "Your context" textarea name="context" maxlength="4000" placeholder="When, where or why did you save this?" { (item.context) } }
                button class="btn btn-primary" { "Save context" }
            }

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
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM saved_items WHERE user_id=$1"#, user.id)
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
                input type="search" name="q" aria-label="Search bookmarks" placeholder="Search links, content, tags or context" value=(query.q) maxlength="1024";
                @if !query.source.is_empty(){input type="hidden" name="source" value=(query.source);}
                @if !query.q.is_empty(){a href=(Search::default().link(&query.source,1)) aria-label="Clear search" { "×" }}
                button type="submit" { "Search" }
            }
            div class="tools-row" {
                nav aria-label="Filter by source" {
                    @for (id,name) in [("","All"),("github","GitHub"),("raindrop","Raindrop"),("youtube","YouTube"),("x","X"),("manual","Manual")] {
                        a href=(query.link(id,1)) aria-current=[query.source.eq_ignore_ascii_case(id).then_some("page")] { (name) }
                    }
                }
                details class="quick-save" {
                    summary { "+ Save link" }
                    form class="form" method="post" action="/library" {
                        label { "URL" input required type="url" name="url" maxlength="1800" placeholder="https://"; }
                        label { "Title" input required name="title" maxlength="500" placeholder="Link title"; }
                        label { "Context (optional)" textarea name="context" maxlength="4000" placeholder="Where did you find this?" {} }
                        button class="btn btn-primary" { "Save link" }
                    }
                }
            }
            @if results.items.is_empty(){
                div class="blank" {
                    @if total==0 {
                        (symbol("Manual"))
                        h2 { "Your first bookmark goes here." }
                        p { "Save a link above or import bookmarks from Raindrop, YouTube and GitHub." }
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
                                    @if !item.content.is_empty(){span class="entry-preview" {(item.content.chars().take(280).collect::<String>())}}
                                    @for origin in item.origins.iter().take(3) {
                                        @if !origin.note.is_empty() && origin.note!=item.context {small {(origin.note)}}
                                        @if let Some(language)=&origin.language {span class="bookmark-tag" {(language)}}
                                        @for tag in origin.tags.iter().take(5) {span class="bookmark-tag" {"#" (tag)}}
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
    youtube: Option<String>,
}
pub async fn integrations(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Query(notice): Query<Notice>,
) -> Result<Response, AppError> {
    let sources = crate::sync::statuses(&state, user.id).await?;
    let youtube = crate::youtube::panel(
        &state,
        user.id,
        sources.iter().find(|r| r.source == "YouTube"),
        notice.youtube.as_deref(),
    )
    .await?;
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
            h2 { "Automatic imports" }
            p { "Connect once to import your full history. New links sync daily. " } (youtube)
            div class="connection" {
                div {
                    h3 { (symbol("Raindrop")) "Raindrop" }
                    p { @if let Some(row)=raindrop { (row.label()) } @else { "All bookmarks from your collections." } }
                }
                @if raindrop.is_some() {
                    form method="post" action="/integrations/raindrop/refresh" {button class="btn" {"Refresh all bookmarks"}}
                    form method="post" action="/integrations/raindrop/disconnect" { button class="btn" { "Disconnect" } }
                } @else if state.raindrop.is_some(){
                    form method="post" action="/integrations/raindrop/connect" {button class="btn btn-primary" { "Connect Raindrop" }}
                } @else {span { "Not configured" }}
            }
            div class="connection" {
                div {
                    h3 { (symbol("GitHub")) "GitHub stars" }
                    p { @if let Some(row)=github { "@" (row.github_login.as_deref().unwrap_or_default()) " · " (row.label()) } @else { "Import your public stars. This won’t change how you sign in." } }
                }
                @if github.is_some(){
                    form method="post" action="/integrations/github/disconnect" { button class="btn" { "Disconnect" } }
                } @else if github_enabled {
                    form method="post" action="/integrations/github/connect" {
                        button class="btn btn-primary" { "Connect GitHub" }
                    }
                } @else { p { "Currently unavailable." }
                }
            }
            h2 { "Save from Chrome" }
            p { "Use the same Chrome profile where you’re signed in to " (views::SITE_NAME) "." }
            div class="connection" {
                div {
                    h3 { (symbol("Chrome")) "Chrome extension" }
                    p { "Pin " (views::SITE_NAME) " to your toolbar. Click it to save a page, or highlight text first to include it as context." }
                }
                a class="btn btn-primary" target="_blank" rel="noopener noreferrer"
                    href="https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid" { "Add to Chrome" }
            }
            div class="connection" {
                div {
                    h3 { (symbol("X")) "X (Twitter) bookmarks" }
                    p { "This is a one-time import, not a daily sync. Run it again for new bookmarks." }
                    ol class="import-steps" {
                        li { "With the extension installed, sign in to X and open "
                            a href="https://x.com/i/history" target="_blank" rel="noopener noreferrer" { "History" }
                            ". Select " strong { "Bookmarks" } " and clear any text selection." }
                        li { "Click " (views::SITE_NAME) " in the toolbar, choose " strong { "Start background import" }
                            " and allow temporary access when Chrome asks." }
                        li { "Once you see " strong { "Importing X bookmarks" } ", you can close the X tab. Keep Chrome open and stay signed in to both accounts. Reopen the extension to check progress, pause or resume." }
                    }
                }
            }
            @if cfg!(feature="api"){
                section id="agents" {
                    h2 { "Agent access" }
                    p { "Ask your agent to find a link by topic, domain or source." }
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
