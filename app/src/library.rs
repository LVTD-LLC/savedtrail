use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::Redirect;
use maud::{Markup, html};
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
) -> Result<Markup, AppError> {
    let items = search(&state, user.id, &search_term.q).await?;
    let body = html! {section class="page" {
        h1 {"Your library"}
        form method="get" action="/library" { label {"Find a saved link " input type="search" name="q" value=(search_term.q); } button {"Search"} }
        @if items.is_empty(){p {"No matching links."}}
        ul {@for item in items {li {a href=(item.url) {(item.title)} " · " (item.source)}}}
        h2 {"Save a link"}
        form method="post" action="/library" {
            label {"Title " input required name="title" maxlength="500"; }
            label {"Link " input required type="url" name="url" maxlength="1800"; }
            button {"Save link"}
        }
    }};
    Ok(views::layout(&state, views::Page { title: "Your library", path: "/library", user: Some(&user), body }))
}
