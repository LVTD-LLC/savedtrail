use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::{Redirect, Response};
use maud::html;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Default, Deserialize)]
pub struct Search {
    #[serde(default)]
    pub q: String,
    pub raindrop: Option<String>,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Item {
    pub title: String,
    pub url: String,
    pub source: String,
}

pub async fn search(state: &SharedState, owner: Uuid, q: &str) -> Result<Vec<Item>, sqlx::Error> {
    sqlx::query_as("SELECT title,url,source FROM saved_items WHERE user_id=$1 AND strpos(lower(title || ' ' || url || ' ' || source), lower($2)) > 0 ORDER BY saved_at DESC,url LIMIT 100")
        .bind(owner).bind(q.trim()).fetch_all(&state.pool).await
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

pub async fn page(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Query(search_term): Query<Search>,
) -> Result<Response, AppError> {
    let items = search(&state, user.id, &search_term.q).await?;
    let connected = state.raindrop.is_some()
        && sqlx::query_scalar!("SELECT user_id FROM raindrop_connections WHERE user_id=$1", user.id)
            .fetch_optional(&state.pool)
            .await?
            .is_some();
    let body = html! {
        section class="page library" {
            h1 { "Your library" }
            @match search_term.raindrop.as_deref() {
                Some("failed") => div class="alert" role="alert" { "We couldn’t verify the Raindrop sign-in. Start again in this browser." },
                Some("denied") => div class="alert" role="alert" { "Raindrop did not grant access. You can try connecting again." },
                Some("exchange") => div class="alert" role="alert" { "We couldn’t get an access token from Raindrop. Please try connecting again." },
                Some("connected") if connected => div class="alert" role="status" { "Raindrop connected. Choose a page below to import bookmarks." },
                Some("disconnected") if !connected => div class="alert" role="status" { "Raindrop disconnected. Imported links remain in your library." },
                _ => {}
            }
            form class="form lib-search" role="search" method="get" action="/library" {
                input type="search" name="q" aria-label="Search saved links" placeholder="Search by title, URL or source" value=(search_term.q);
                button class="btn btn-primary" { "Search" }
            }
            @if items.is_empty() {
                div class="lib-empty" {
                    @if search_term.q.trim().is_empty() {
                        strong { "No links saved yet" }
                        p { "Import bookmarks below or " a href="#save-link" { "save your first link" } "." }
                    } @else {
                        strong { "No matching links" }
                        p { "Try another search or " a href="/library" { "clear the search" } "." }
                    }
                }
            } @else {
                ul class="lib-links" {
                    @for item in items {
                        li {
                            a href=(item.url) { (item.title) span { (item.url) } }
                            small { (item.source) }
                        }
                    }
                }
            }
            h2 { "Import bookmarks" }
            p class="muted" { "Import up to 50 links per page. Already saved links are skipped." }
            div class="lib-sources" {
                form class="form lib-source" method="post" action="/library/import" {
                    h3 { (views::pages::github_logo()) "GitHub stars" }
                    input type="hidden" name="provider" value="github";
                    div class="lib-fields" {
                        label { "Public username" input required type="text" name="credential" autocomplete="off" placeholder="octocat"; }
                        label { "Page" input type="number" min="1" value="1" required name="page"; }
                    }
                    p { "Public stars only. No sign-in needed." }
                    button class="btn btn-block" { "Import GitHub stars" }
                }
                div class="form lib-source" {
                    h3 { "Raindrop" }
                    @if connected {
                        form class="form" method="post" action="/library/import" {
                            input type="hidden" name="provider" value="raindrop";
                            label { "Page" input type="number" min="1" value="1" required name="page"; }
                            button class="btn btn-block" { "Import Raindrop bookmarks" }
                        }
                        form method="post" action="/integrations/raindrop/disconnect" {
                            button class="btn btn-block" { "Disconnect Raindrop" }
                        }
                    } @else if state.raindrop.is_some() {
                        p { "Connect once, then import bookmarks when you choose. We never edit your Raindrop collection." }
                        form method="post" action="/integrations/raindrop/connect" {
                            button class="btn btn-primary btn-block" { "Connect Raindrop" }
                        }
                    } @else {
                        p { "Raindrop is not configured." }
                    }
                }
            }
            h2 { "Save a link" }
            form class="form lib-save" method="post" action="/library" {
                label { "Title" input id="save-link" required name="title" maxlength="500" placeholder="Link title"; }
                label { "URL" input required type="url" name="url" maxlength="1800" placeholder="https://example.com"; }
                button class="btn btn-primary" { "Save link" }
            }
        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(&state, views::Page { title: "Your library", path: "/library", user: Some(&user), body }),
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
            ("Raindrop", 401 | 403) => "Raindrop access expired. Disconnect and reconnect in your library.",
            (_, 429) | ("GitHub", 403) => "Import limit reached. Try again later.",
            _ => "The source declined this request. Check your details and retry.",
        };
        return Err(AppError::Status(StatusCode::BAD_REQUEST, message.into()));
    }
    let data: serde_json::Value = serde_json::from_slice(&response.bytes().await?)?;
    let (added, count) = store_page(&state.pool, user.id, source, &data).await?;
    let body = html! {
        section class="page library" {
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
            a class="btn btn-primary" href="/library" { "Back to library" }
        }
    };
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(
            &state,
            views::Page { title: "Import results", path: "/library/import", user: Some(&user), body },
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
