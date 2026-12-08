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
    let body = html! {section class="page" {
        h1 {"Your library"}
        form method="get" action="/library" { label {"Find a saved link " input type="search" name="q" value=(search_term.q); } button {"Search"} }
        @if items.is_empty(){p {"No matching links."}}
        ul {@for item in items {li {a href=(item.url) {(item.title)} " · " (item.source)}}}
        h2 {"Import bookmarks"}
        p {"Import up to 50 at a time. Repeat a page without creating duplicates. Tokens are not stored."}
        @for (source,label,field,kind) in [("github","GitHub stars","Public GitHub username","text"),("raindrop","Raindrop bookmarks","Raindrop access token","password")] {
            form method="post" action="/library/import" {
                input type="hidden" name="provider" value=(source);
                label {(field) " " input required type=(kind) name="credential" autocomplete="off";}
                label {"Page " input type="number" min="1" value="1" required name="page";}
                button {"Import " (label)}
            }
        }
        h2 {"Save a link"}
        form method="post" action="/library" {
            label {"Title " input required name="title" maxlength="500"; }
            label {"Link " input required type="url" name="url" maxlength="1800"; }
            button {"Save link"}
        }
    }};
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(&state, views::Page { title: "Your library", path: "/library", user: Some(&user), body }),
    ))
}

#[derive(Deserialize)]
pub struct ImportPage {
    provider: String,
    credential: String,
    page: u32,
}

pub async fn import_page(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(input): Form<ImportPage>,
) -> Result<Response, AppError> {
    let bad = |msg: &str| AppError::Status(StatusCode::BAD_REQUEST, msg.into());
    let credential = input.credential.trim();
    if input.page == 0 || credential.is_empty() || credential.len() > 2048 {
        return Err(bad("Enter a source account and a page number starting at 1."));
    }
    let client = reqwest::Client::builder()
        .user_agent("SavedTrail bookmark importer")
        .timeout(std::time::Duration::from_secs(8))
        .build()?;
    let (request, source) = match input.provider.as_str() {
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
    };
    let response = request
        .send()
        .await
        .map_err(|_| AppError::Status(StatusCode::BAD_GATEWAY, "Source unavailable; retry this page.".into()))?;
    if !response.status().is_success() {
        return Err(bad("The source declined the request. Check the account, token or rate limit, then retry."));
    }
    let data: serde_json::Value = serde_json::from_slice(&response.bytes().await?)?;
    let (rows, title_key, url_key) = if source == "GitHub" {
        (data.as_array(), "full_name", "html_url")
    } else {
        (data["items"].as_array(), "title", "link")
    };
    let rows = rows.ok_or_else(|| bad("Unexpected source response; no bookmarks were imported."))?;
    let mut tx = state.pool.begin().await?;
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
        .bind(user.id)
        .bind(url.as_str())
        .bind(title)
        .bind(source)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    tx.commit().await?;
    let body = html! {section class="page"{h1{(source) " import"} p{(added) " new links saved from page " (input.page) "."}
        @if rows.len()==50 {p{"To import older saves, enter page " (input.page.saturating_add(1)) " in the library."}}
        a href="/library"{"Back to library"}
    }};
    Ok(crate::routes::html(
        StatusCode::OK,
        views::layout(
            &state,
            views::Page { title: "Import results", path: "/library/import", user: Some(&user), body },
        ),
    ))
}
