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

#[derive(Serialize)]
#[cfg_attr(feature = "api", derive(utoipa::ToSchema))]
pub struct Item {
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
    let limit = query.limit.unwrap_or(default_limit);
    let page = query.page.unwrap_or(1);
    let source = query.source.to_ascii_lowercase();
    let terms: Vec<String> = query.q.split_whitespace().map(str::to_owned).collect();
    if !(1..=100).contains(&limit)
        || page == 0
        || page == u32::MAX
        || query.q.len() > 1024
        || terms.len() > 32
        || !matches!(source.as_str(), "" | "manual" | "github" | "raindrop")
    {
        return Err(AppError::Status(
            StatusCode::BAD_REQUEST,
            "Use up to 32 words (1024 bytes), source github, raindrop or manual, limit 1–100 and page starting at 1."
                .into(),
        ));
    }
    let offset = i64::from(page - 1) * i64::from(limit);
    let mut items = sqlx::query_as!(
        Item,
        r#"
        SELECT title, url, source, saved_at FROM saved_items
        WHERE user_id = $1 AND ($2 = '' OR lower(source) = $2)
          AND NOT EXISTS (
            SELECT FROM unnest($3::text[]) AS term
            WHERE strpos(lower(title || ' ' || url || ' ' || source), lower(term)) = 0
          )
        ORDER BY saved_at DESC, url LIMIT $4 OFFSET $5
        "#,
        owner,
        source,
        &terms,
        i64::from(limit) + 1,
        offset
    )
    .fetch_all(&state.pool)
    .await?;
    let next_page = (items.len() > limit as usize).then_some(page + 1);
    items.truncate(limit as usize);
    Ok(Results { items, page, next_page })
}

#[derive(Deserialize)]
pub struct Bookmark {
    title: String,
    url: String,
}

pub async fn save(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<Bookmark>,
) -> Result<Redirect, AppError> {
    let url = reqwest::Url::parse(input.url.trim())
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
    let title = input.title.trim();
    if title.is_empty() || title.len() > 500 {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Enter a title under 500 bytes.".into()));
    }
    sqlx::query("INSERT INTO saved_items(user_id,url,title,source) VALUES ($1,$2,$3,'Manual') ON CONFLICT(user_id,url) DO UPDATE SET title=EXCLUDED.title")
        .bind(user.id).bind(url.as_str()).bind(title).execute(&state.pool).await?;
    Ok(Redirect::to("/library"))
}

fn symbol(source: &str) -> maud::Markup {
    match source {
        "GitHub" => views::pages::github_logo(),
        "Raindrop" => {
            html! {svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" { path d="M12 1C10 5 4 10 4 15a8 8 0 0 0 16 0c0-5-6-10-8-14Z" {} }}
        }
        _ => {
            html! {svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" {path d="M5 3h14v18l-7-5-7 5z" {}}}
        }
    }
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
                input type="search" name="q" aria-label="Search bookmarks" placeholder="Search titles, URLs or sources" value=(query.q) maxlength="1024";
                @if !query.source.is_empty(){input type="hidden" name="source" value=(query.source);}
                @if !query.q.is_empty(){a href=(Search::default().link(&query.source,1)) aria-label="Clear search" { "×" }}
                button type="submit" { "Search" }
            }
            div class="tools-row" {
                nav aria-label="Filter by source" {
                    @for (id,name) in [("","All"),("github","GitHub"),("raindrop","Raindrop"),("manual","Manual")] {
                        a href=(query.link(id,1)) aria-current=[query.source.eq_ignore_ascii_case(id).then_some("page")] { (name) }
                    }
                }
                details class="quick-save" {
                    summary { "+ Save link" }
                    form class="form" method="post" action="/library" {
                        label { "URL" input required type="url" name="url" maxlength="1800" placeholder="https://"; }
                        label { "Title" input required name="title" maxlength="500" placeholder="Link title"; }
                        button class="btn btn-primary" { "Save link" }
                    }
                }
            }
            @if results.items.is_empty(){
                div class="blank" {
                    @if total==0 {
                        (symbol("Manual"))
                        h2 { "Your first bookmark goes here." }
                        p { "Save a link above or import bookmarks from Raindrop and GitHub." }
                        a href="/integrations" { "Choose a source →" }
                    } @else {
                        h2 { "No bookmarks found." }
                        a href="/library" { "Clear search and filters" }
                    }
                }
            } @else {
                ul class="entries" {
                    @for item in &results.items {
                        li { a href=(item.url) target="_blank" rel="noopener noreferrer" {
                            span class="origin" { (symbol(&item.source)) }
                            span class="entry-text" { strong { (item.title) } small { (item.url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')) } }
                            span class="entry-source" { (item.source) }
                            time datetime=(item.saved_at.date()) { (views::short_date(item.saved_at)) }
                            span class="out" aria-hidden="true" { "↗" }
                        } }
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
    raindrop: Option<String>,
}
pub async fn integrations(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Query(notice): Query<Notice>,
) -> Result<Response, AppError> {
    let connected = state.raindrop.is_some()
        && sqlx::query_scalar!("SELECT user_id FROM raindrop_connections WHERE user_id=$1", user.id)
            .fetch_optional(&state.pool)
            .await?
            .is_some();
    let site = state.cfg.site_url.trim_end_matches('/');
    let body = html! {
        section class="workspace integrations" {
            div class="work-head" { h1 { "Integrations" } a href="/library" { "← Library" } }
            @match notice.raindrop.as_deref() {
                Some("failed") => div class="alert" role="alert" { "We couldn’t verify the Raindrop sign-in. Start again in this browser." },
                Some("denied") => div class="alert" role="alert" { "Raindrop did not grant access. Try connecting again." },
                Some("exchange") => div class="alert" role="alert" { "We couldn’t get an access token from Raindrop. Try connecting again." },
                Some("connected") if connected => div class="alert" role="status" { "Raindrop connected. Import your first page below." },
                Some("disconnected") if !connected => div class="alert" role="status" { "Disconnected. Imported links remain in your library." },
                _ => {}
            }
            h2 { "Bookmark sources" }
            p { "Import up to 50 at a time. Already saved links are skipped." }
            div class="connection" {
                div { h3 { (symbol("Raindrop")) "Raindrop" } p { @if connected {"Connected · Import on demand"} @else {"Bring in your saved bookmarks."} } }
                @if connected {
                    div class="source-actions" {
                        form class="form" method="post" action="/integrations/import" {
                            input type="hidden" name="provider" value="raindrop";
                            label { "Page" input type="number" min="1" value="1" required name="page"; }
                            button class="btn btn-primary" { "Import" }
                        }
                        form method="post" action="/integrations/raindrop/disconnect" { button class="btn" { "Disconnect" } }
                    }
                } @else if state.raindrop.is_some(){
                    form method="post" action="/integrations/raindrop/connect" {button class="btn btn-primary" { "Connect Raindrop" }}
                } @else {span { "Not configured" }}
            }
            div class="connection" {
                div { h3 { (symbol("GitHub")) "GitHub stars" } p { "Public profiles only. No sign-in needed." } }
                form class="form" method="post" action="/integrations/import" {
                    input type="hidden" name="provider" value="github";
                    label { "Username" input required name="credential" maxlength="39" autocomplete="off" placeholder="octocat"; }
                    label { "Page" input type="number" min="1" value="1" required name="page"; }
                    button class="btn btn-primary" { "Import" }
                }
            }
            @if cfg!(feature="api"){
                section id="agents" {
                    h2 { "Agent access" }
                    p { "Ask your agent to find a link by topic, domain or source." }
                    @if cfg!(feature="mcp"){
                        div class="connection" {
                            div { h3 { "MCP" } p { "Add this server to your agent and sign in with SavedTrail." } }
                            div class="endpoint" {code { (site) "/mcp" } button class="btn" type="button" data-copy="mcp" { "Copy URL" } }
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
#[derive(Deserialize)]
pub struct ImportPage {
    provider: String,
    #[serde(default)]
    credential: String,
    page: u32,
}

pub async fn import_page(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(mut input): Form<ImportPage>,
) -> Result<Response, AppError> {
    if input.provider == "raindrop" {
        input.credential = crate::raindrop::access(&state, user.id).await?;
    }
    let (request, source) = import_request(&input)?;
    let response = request
        .send()
        .await
        .map_err(|_| AppError::Status(StatusCode::BAD_GATEWAY, "Source unavailable; retry this page.".into()))?;
    if !response.status().is_success() {
        let message = match (source, response.status().as_u16()) {
            ("GitHub", 404) => "GitHub user not found. Enter the username without @.",
            ("Raindrop", 401 | 403) => "Raindrop access expired. Disconnect and reconnect in Integrations.",
            (_, 429) | ("GitHub", 403) => "Import limit reached. Try again later.",
            _ => "The source declined this request. Check your details and retry.",
        };
        return Err(AppError::Status(StatusCode::BAD_REQUEST, message.into()));
    }
    let data: serde_json::Value = serde_json::from_slice(&response.bytes().await?)?;
    let (added, count) = store_page(&state.pool, user.id, source, &data).await?;
    let body = html! {
        section class="page workspace" {
            h1 { (source) " import" }
            div class="alert" role="status" {
                @if count == 0 {
                    "No bookmarks found on page " (input.page) "."
                    @if source == "GitHub" { " Only public stars are available from public profiles." }
                } @else {
                    "Saved " (added) " of " (count) " links from page " (input.page) "."
                    @if added < count as u64 { " Duplicates and unsupported links were skipped." }
                    @if count == 50 { p { "Continue with page " (input.page.saturating_add(1)) " for older bookmarks." } }
                }
            }
            div class="source-actions" {
                a class="btn btn-primary" href="/library" { "View library" }
                @if count==50 && input.page<u32::MAX {
                    form method="post" action="/integrations/import" {
                        input type="hidden" name="provider" value=(input.provider);
                        @if source=="GitHub" { input type="hidden" name="credential" value=(input.credential); }
                        input type="hidden" name="page" value=(input.page+1);
                        button class="btn" { "Import next page" }
                    }
                }
                a href="/integrations" { "Integrations" }
            }
        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(
            &state,
            views::Page { title: "Import results", path: "/integrations/import", user: Some(&user), body },
        ),
    ))
}

fn import_request(input: &ImportPage) -> Result<(reqwest::RequestBuilder, &'static str), AppError> {
    let bad = |msg: &str| AppError::Status(StatusCode::BAD_REQUEST, msg.into());
    let credential = input.credential.trim();
    if input.page == 0 || credential.is_empty() || credential.len() > 2048 {
        return Err(bad("Enter a source account and a page number starting at 1."));
    }
    let client = reqwest::Client::builder()
        .user_agent("SavedTrail bookmark importer")
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(8))
        .build()?;
    Ok(match input.provider.as_str() {
        "github" if credential.len() <= 39 && credential.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') => (
            client.get(format!("https://api.github.com/users/{credential}/starred?per_page=50&page={}", input.page)),
            "GitHub",
        ),
        "raindrop" => (
            client
                .get(format!("https://api.raindrop.io/rest/v1/raindrops/0?perpage=50&page={}", input.page - 1))
                .bearer_auth(credential),
            "Raindrop",
        ),
        _ => return Err(bad("Choose a supported source and enter a valid account.")),
    })
}

async fn store_page(
    pool: &sqlx::PgPool,
    owner: Uuid,
    source: &str,
    data: &serde_json::Value,
) -> Result<(u64, usize), AppError> {
    let bad = |msg: &str| AppError::Status(StatusCode::BAD_REQUEST, msg.into());
    let (rows, title_key, url_key) = if source == "GitHub" {
        (data.as_array(), "full_name", "html_url")
    } else {
        (data["items"].as_array(), "title", "link")
    };
    let rows = rows.ok_or_else(|| bad("Unexpected source response; no bookmarks were imported."))?;
    let mut tx = pool.begin().await?;
    let mut added = 0;
    for row in rows {
        let Some(url) = row[url_key].as_str().and_then(|v| reqwest::Url::parse(v).ok()) else { continue };
        if !matches!(url.scheme(), "http" | "https")
            || url.as_str().len() > 1800
            || !url.username().is_empty()
            || url.password().is_some()
        {
            continue;
        }
        let title: String =
            row[title_key].as_str().filter(|v| !v.is_empty()).unwrap_or(url.as_str()).chars().take(500).collect();
        added += sqlx::query(
            "INSERT INTO saved_items(user_id,url,title,source) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(owner)
        .bind(url.as_str())
        .bind(title)
        .bind(source)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    tx.commit().await?;
    Ok((added, rows.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[sqlx::test(migrations = "../migrations")]
    async fn import_requests_and_saved_links(pool: sqlx::PgPool) {
        let owner = Uuid::now_v7();
        sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,'imports@example.com','unused')")
            .bind(owner)
            .execute(&pool)
            .await
            .unwrap();
        for (provider, credential, endpoint, body, title) in [
            (
                "github",
                "octocat",
                "https://api.github.com/users/octocat/starred?per_page=50&page=1",
                json!([{"full_name":"octocat/example","html_url":"https://github.com/octocat/example"}]),
                "octocat/example",
            ),
            (
                "raindrop",
                "example-token",
                "https://api.raindrop.io/rest/v1/raindrops/0?perpage=50&page=0",
                json!({"result":true,"items":[{"title":"Article","link":"https://example.com/article"}]}),
                "Article",
            ),
        ] {
            let input = ImportPage { provider: provider.into(), credential: credential.into(), page: 1 };
            let (request, source) = import_request(&input).unwrap_or_else(|_| panic!("invalid {provider} request"));
            let request = request.build().unwrap();
            assert_eq!(request.url().as_str(), endpoint);
            if provider == "raindrop" {
                assert_eq!(request.headers()["authorization"], "Bearer example-token");
            } else {
                assert!(!request.headers().contains_key("authorization"));
            }
            assert!(matches!(store_page(&pool, owner, source, &body).await, Ok((1, 1))));
            assert!(matches!(store_page(&pool, owner, source, &body).await, Ok((0, 1))));
            let stored: String = sqlx::query_scalar("SELECT title FROM saved_items WHERE user_id=$1 AND source=$2")
                .bind(owner)
                .bind(source)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(stored, title);
        }
    }
}
