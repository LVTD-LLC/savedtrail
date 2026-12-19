//! SavedTrail connections are not sign-in identities. The OAuth flow belongs
//! to one session; only its owner can use the resulting encrypted grant.
use crate::{AppError, SharedState};
use app_auth::{CurrentUser, sessions};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn retry() -> AppError {
    AppError::Status(
        StatusCode::BAD_REQUEST,
        "YouTube connection unavailable. Return to Integrations and reconnect.".into(),
    )
}
fn session(headers: &HeaderMap) -> Result<Vec<u8>, AppError> {
    Ok(Sha256::digest(sessions::token_from_headers(headers).ok_or_else(retry)?).to_vec())
}
pub async fn connect(
    State(state): State<SharedState>,
    _: CurrentUser,
    headers: HeaderMap,
) -> Result<Redirect, AppError> {
    let client = state.youtube.as_ref().ok_or_else(retry)?;
    let mut random = [0; 32];
    getrandom::fill(&mut random)?;
    let token = hex::encode(random);
    let hash = Sha256::digest(&token).to_vec();
    sqlx::query!("INSERT INTO youtube_flows(session_hash,state_hash) VALUES ($1,$2) ON CONFLICT(session_hash) DO UPDATE SET state_hash=excluded.state_hash, expires_at=excluded.expires_at",session(&headers)?,hash).execute(&state.pool).await?;
    let mut url = reqwest::Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
    url.query_pairs_mut()
        .append_pair("scope", "https://www.googleapis.com/auth/youtube.readonly")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "select_account consent")
        .append_pair("response_type", "code")
        .append_pair("client_id", &client.id)
        .append_pair("redirect_uri", &client.callback)
        .append_pair("state", &token);
    Ok(Redirect::to(url.as_str()))
}
#[derive(Deserialize)]
pub struct Callback {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}
pub async fn callback(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response, AppError> {
    let redirect = |path: &str| Redirect::to(path).into_response();
    let failed = || redirect("/integrations?youtube=failed");
    let Some(token) = query.state else { return Ok(failed()) };
    let client = state.youtube.as_ref().ok_or_else(retry)?;
    let hash = Sha256::digest(token).to_vec();
    let session_hash = session(&headers)?;
    let consumed = sqlx::query!(
        "DELETE FROM youtube_flows WHERE session_hash=$1 AND state_hash=$2 AND expires_at>now()",
        session_hash,
        hash
    )
    .execute(&state.pool)
    .await?;
    if consumed.rows_affected() != 1 {
        return Ok(failed());
    }
    if query.error.is_some() {
        return Ok(redirect("/integrations?youtube=denied"));
    }
    let Some(code) = query.code.filter(|s| !s.is_empty() && s.len() <= 4096) else { return Ok(failed()) };
    let Ok(tokens) = client.exchange(Some(&code), "").await else {
        tracing::warn!("YouTube token exchange failed");
        return Ok(redirect("/integrations?youtube=exchange"));
    };
    let Ok(options) = playlists(client, &tokens.access_token).await else { return Ok(failed()) };
    let choices = serde_json::to_string(&options)?;
    let sealed = client.seal(user.id, &tokens)?;
    let result=sqlx::query!("INSERT INTO youtube_connections(user_id,sealed,expires_at,choices,generation) SELECT user_id,$2,now()+$3::bigint * interval '1 second',$5,$6 FROM sessions WHERE token_hash=$1 AND user_id=$4 AND expires_at>now() ON CONFLICT(user_id) DO NOTHING",session_hash,sealed,tokens.expires_in,user.id,choices,Uuid::now_v7()).execute(&state.pool).await?;
    if result.rows_affected() != 1 {
        return Ok(failed());
    }
    Ok(redirect("/integrations?youtube=connected"))
}
pub async fn disconnect(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
) -> Result<Redirect, AppError> {
    sqlx::query!("WITH cancelled AS (DELETE FROM youtube_flows f USING sessions s WHERE f.session_hash=s.token_hash AND s.user_id=$1) DELETE FROM youtube_connections WHERE user_id=$1",user.id).execute(&state.pool).await?;
    Ok(Redirect::to("/integrations?youtube=disconnected"))
}
use crate::grant::Client;
use maud::{Markup, html};
use serde_json::{Value, json};
use std::collections::BTreeMap;
const SHORTS: &str = "YS";
fn with_shorts(mut choices: Choices) -> Choices {
    choices.insert(SHORTS.into(), "Saved Shorts".into());
    choices
}
type Choices = BTreeMap<String, String>;

enum ReadError {
    Http(StatusCode),
    Transport,
    Invalid,
}

async fn list(
    client: &Client,
    token: &str,
    resource: &str,
    part: &str,
    params: &[(&str, &str)],
) -> Result<Value, ReadError> {
    let mut response = client
        .http
        .get(format!("{}/{resource}", client.api))
        .bearer_auth(token)
        .query(&[("part", part)])
        .query(params)
        .send()
        .await
        .map_err(|_| ReadError::Transport)?;
    if !response.status().is_success() {
        return Err(ReadError::Http(response.status()));
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ReadError::Transport)? {
        if data.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err(ReadError::Invalid);
        }
        data.extend(chunk);
    }
    let body: Value = serde_json::from_slice(&data).map_err(|_| ReadError::Invalid)?;
    if !body["items"].is_array() {
        return Err(ReadError::Invalid);
    }
    Ok(body)
}
// Some accounts get a YouTube 500 for the built-in YS list with snippet/status.
// Retry once with the ID projection, keeping playlist pagination separate from
// the videos lookup. A video's upload date is not its bookmark date.
async fn playlist_page(client: &Client, token: &str, id: &str, cursor: &str) -> Result<Value, ReadError> {
    let mut params = vec![("playlistId", id), ("maxResults", if id == SHORTS { "5" } else { "50" })];
    if !cursor.is_empty() {
        params.push(("pageToken", cursor))
    }
    match list(client, token, "playlistItems", "snippet,status,contentDetails", &params).await {
        Err(ReadError::Http(StatusCode::INTERNAL_SERVER_ERROR)) if id == SHORTS => {}
        result => return result,
    }
    let mut page = list(client, token, "playlistItems", "contentDetails", &params).await?;
    let ids: Vec<_> = page["items"]
        .as_array()
        .ok_or(ReadError::Invalid)?
        .iter()
        .filter_map(|item| item["contentDetails"]["videoId"].as_str())
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        .collect();
    if ids.is_empty() {
        return Ok(page);
    }
    let metadata = list(client, token, "videos", "snippet,status", &[("id", &ids.join(","))]).await?;
    let videos = metadata["items"].as_array().ok_or(ReadError::Invalid)?;
    let mut items = Vec::new();
    for id in ids {
        let Some(info) = videos.iter().find(|v| v["id"] == id) else { continue };
        let snippet = &info["snippet"];
        items.push(
            json!({"status":info["status"],"contentDetails":{"videoPublishedAt":snippet["publishedAt"]},"snippet":{
                "resourceId":{"videoId":id},"title":snippet["title"],
                "description":snippet["description"],"videoOwnerChannelTitle":snippet["channelTitle"]
            }}),
        );
    }
    if items.is_empty() {
        return Err(ReadError::Invalid);
    }
    page["items"] = Value::Array(items);
    Ok(page)
}

async fn playlists(client: &Client, token: &str) -> Result<Choices, AppError> {
    let mut options = Choices::from([("LL".into(), "Liked videos".into())]);
    let mut cursor = String::new();
    for _ in 0..100 {
        let mut params = vec![("mine", "true"), ("maxResults", "50")];
        if !cursor.is_empty() {
            params.push(("pageToken", &cursor))
        }
        let body = list(client, token, "playlists", "snippet", &params).await.map_err(|_| retry())?;
        for item in body["items"].as_array().ok_or_else(retry)? {
            if let (Some(id), Some(title)) = (item["id"].as_str(), item["snippet"]["title"].as_str()) {
                options.insert(id.to_owned(), title.replace('\0', ""));
            }
        }
        let Some(next) = body["nextPageToken"].as_str() else { return Ok(with_shorts(options)) };
        cursor = next.to_owned();
    }
    Err(retry())
}

fn shorts_notice(notice: &str) -> Option<(bool, String)> {
    let partial = notice.starts_with("partial-");
    let reason = notice.strip_prefix("partial-").unwrap_or(notice).strip_prefix("shorts-")?;
    let message = match reason {
        "empty" => "YouTube returned no readable Saved Shorts.".to_owned(),
        "network" => "The connection to YouTube failed while checking Saved Shorts.".to_owned(),
        "invalid" => "YouTube returned an unexpected response for Saved Shorts.".to_owned(),
        "retry" => "Saved Shorts didn’t return a usable response. Try again later.".to_owned(),
        "refused" => "YouTube declined the Saved Shorts request.".to_owned(),
        code => {
            let status = StatusCode::from_bytes(code.as_bytes()).ok()?;
            if status.is_success() || status.is_informational() {
                return None;
            }
            format!("YouTube couldn’t return Saved Shorts (HTTP {}).", status.as_u16())
        }
    };
    Some((partial, message))
}

async fn refresh_choices(
    state: &SharedState,
    user: Uuid,
    client: &Client,
    access_token: &str,
    generation: Uuid,
) -> Result<Choices, AppError> {
    let fresh = playlists(client, access_token).await?;
    let encoded = serde_json::to_string(&fresh)?;
    sqlx::query!(
        "UPDATE youtube_connections SET choices=$2 WHERE user_id=$1 AND generation=$3",
        user,
        encoded,
        generation
    )
    .execute(&state.pool)
    .await?;
    Ok(fresh)
}

pub async fn refresh(State(state): State<SharedState>, CurrentUser(user): CurrentUser) -> Result<Redirect, AppError> {
    let (client, row, token) = access(&state, user.id).await?;
    refresh_choices(&state, user.id, client, &token, row.generation).await?;
    Ok(Redirect::to("/integrations?youtube=refreshed"))
}

pub async fn panel(
    state: &SharedState,
    user: Uuid,
    status: Option<&crate::sync::Status>,
    notice: Option<&str>,
) -> Result<Markup, AppError> {
    let connection =
        sqlx::query!("SELECT choices,selected,generation,transcribe FROM youtube_connections WHERE user_id=$1", user)
            .fetch_optional(&state.pool)
            .await?;
    Ok(html! {
        @if let Some((partial,reason))=notice.and_then(shorts_notice){
            div class="alert" role="alert" {
                (reason) " "
                @if partial {"Other selected playlists are queued for sync."}
                @else {"Your sync settings haven’t changed."}
                " If Saved Shorts stays unavailable, save Shorts to a regular private playlist instead."
            }
        }
        @if matches!(notice,Some("failed"|"exchange"|"denied")){div class="alert" role="alert" {"YouTube connection didn’t finish. Check access and try again."}}
        section class="source" {
            span class="source-icon youtube" { (crate::library::symbol("YouTube")) }
            div {
                h2 { "YouTube" }
                p { @if let Some(row)=status { (row.label()) }
                    @else { "Sync playlists and liked videos daily. Watch Later isn’t available." }
                }
            }
            div class="source-actions" {
                @if connection.is_some(){
                    form method="post" action="/integrations/youtube/disconnect" {button class="btn disconnect" {"Disconnect & remove imports"}}
                } @else if state.youtube.is_some() {
                    form method="post" action="/integrations/youtube/connect"{button class="btn btn-primary" aria-label="Connect YouTube" {"Connect"}}
                } @else {span {"Currently unavailable"}}
            }
            @if let Some(row)=connection{
                details class="playlist-options" open[notice==Some("refreshed")] {
                    summary {"Playlists to sync · " (row.selected.len()) " selected"}
                    form method="post" action="/integrations/youtube/refresh" {button class="btn" {"Refresh playlists"}}
                    @if notice==Some("refreshed"){p role="status" {"Playlist choices refreshed. Your sync settings haven’t changed."}}
                    form class="playlists" method="post" action="/integrations/youtube/select"{
                        input type="hidden" name="generation" value=(row.generation);
                        fieldset {
                            legend {"Choose playlists to sync daily"}
                            div {label {input type="checkbox" name="playlist" value=(SHORTS) checked[row.selected.iter().any(|id|id==SHORTS)]; " Saved Shorts (experimental)"}}
                            @for (id,title) in serde_json::from_str::<Choices>(&row.choices)?.into_iter().filter(|(id,_)|id!=SHORTS) {
                                div {label {input type="checkbox" name="playlist" value=(id) checked[row.selected.contains(&id)]; " " (title)}}
                            }
                        }
                        @if state.transcript.is_some(){
                            label {input type="checkbox" name="transcribe" value="yes" checked[row.transcribe]; "Transcribe public videos I have permission to process. Send video URLs to Google Gemini. AI transcripts may contain errors. Uncheck and sync to erase automatic transcripts."}
                        }
                        button class="btn btn-primary" {"Sync selected playlists"}
                    }
                }
            }
        }
    })
}

pub async fn select(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    axum::Form(form): axum::Form<Vec<(String, String)>>,
) -> Result<Redirect, AppError> {
    let warning = if form.iter().any(|(key, value)| key == "playlist" && value == SHORTS) {
        let generation = form.iter().find(|(k, _)| k == "generation").ok_or_else(retry)?;
        check_shorts(&state, user.id, &generation.1).await?
    } else {
        None
    };
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query!("SELECT choices,generation FROM youtube_connections WHERE user_id=$1 FOR UPDATE", user.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(retry)?;
    let choices = with_shorts(serde_json::from_str(&row.choices)?);
    if !form.contains(&("generation".to_string(), row.generation.to_string())) {
        return Err(retry());
    }
    let selected: Vec<_> = choices
        .into_keys()
        .filter(|id| warning.is_none() || id != SHORTS)
        .filter(|id| form.contains(&("playlist".to_string(), id.clone())))
        .collect();
    if selected.is_empty() {
        if let Some(reason) = warning {
            return Ok(Redirect::to(&format!("/integrations?youtube={reason}")));
        }
        return Err(AppError::Status(StatusCode::UNPROCESSABLE_ENTITY, "Select at least one playlist.".into()));
    }
    let transcribe = state.transcript.is_some() && form.iter().any(|(k, v)| k == "transcribe" && v == "yes");
    if !transcribe {
        sqlx::query!(
            "UPDATE youtube_videos SET body=NULL,attempts=0,lease=NULL WHERE user_id=$1 AND NOT manual",
            user.id
        )
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query!(
        "UPDATE youtube_connections SET selected=$2,transcribe=$3 WHERE user_id=$1",
        user.id,
        &selected,
        transcribe
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("INSERT INTO source_syncs(user_id,source,youtube_owner) VALUES ($1,'YouTube',$1)
       ON CONFLICT(user_id,source) DO UPDATE SET lease=NULL,page_no=1,pending_head=NULL,due_at=now(),failure=NULL,last_success=NULL",user.id).execute(&mut *tx).await?;
    tx.commit().await?;
    if let Some(reason) = warning {
        return Ok(Redirect::to(&format!("/integrations?youtube=partial-{reason}")));
    }
    Ok(Redirect::to("/integrations"))
}

fn video(item: &Value, playlist: &str, title: &str) -> Option<Value> {
    let snippet = &item["snippet"];
    let id = snippet["resourceId"]["videoId"].as_str()?;
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) {
        return None;
    }
    let name = snippet["title"].as_str()?;
    if matches!(name, "Deleted video" | "Private video") {
        return None;
    }
    let channel = snippet["videoOwnerChannelTitle"].as_str().unwrap_or_default();
    let description = snippet["description"].as_str().unwrap_or_default();
    Some(json!({"_id":format!("{playlist}:{id}"),"link":format!("https://www.youtube.com/watch?v={id}"),
        "public_video":item["status"]["privacyStatus"]=="public","title":name,"tags":[title],
        "created":snippet["publishedAt"],"published_at":item["contentDetails"]["videoPublishedAt"],
        "author":channel,"excerpt":description}))
}

struct Connection {
    sealed: Vec<u8>,
    expires_at: time::OffsetDateTime,
    choices: String,
    selected: Vec<String>,
    generation: Uuid,
}

async fn access(state: &SharedState, user: Uuid) -> Result<(&Client, Connection, String), AppError> {
    let client = state.youtube.as_ref().ok_or_else(retry)?;
    let mut row = sqlx::query_as!(
        Connection,
        "SELECT sealed,expires_at,choices,selected,generation FROM youtube_connections WHERE user_id=$1",
        user
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(retry)?;
    let mut tokens = client.open(user, std::mem::take(&mut row.sealed))?;
    if row.expires_at <= time::OffsetDateTime::now_utc() + time::Duration::minutes(1) {
        tokens = client.exchange(None, &tokens.refresh_token).await?;
        let sealed = client.seal(user, &tokens)?;
        sqlx::query!("UPDATE youtube_connections SET sealed=$2,expires_at=now()+$3::bigint * interval '1 second' WHERE user_id=$1 AND generation=$4",user,sealed,tokens.expires_in,row.generation).execute(&state.pool).await?;
    }
    Ok((client, row, tokens.access_token))
}

// YouTube omits the built-in Saved Shorts list from mine=true. Check for
// readable items before changing the schedule, without holding database locks.
async fn check_shorts(state: &SharedState, user: Uuid, generation: &str) -> Result<Option<String>, AppError> {
    let (client, row, token) = access(state, user).await?;
    if row.generation.to_string() != generation {
        return Err(retry());
    }
    // Never implicitly deselect a previously imported list on a transient error:
    // a completed sync prunes data for deselected playlists.
    if row.selected.iter().any(|id| id == SHORTS) {
        return Ok(None);
    }
    let body = match playlist_page(client, &token, SHORTS, "").await {
        Ok(body) => body,
        Err(ReadError::Http(status)) => {
            return Ok(Some(format!("shorts-{}", status.as_u16())));
        }
        Err(ReadError::Transport) => return Ok(Some("shorts-network".into())),
        Err(ReadError::Invalid) => return Ok(Some("shorts-invalid".into())),
    };
    if body["items"]
        .as_array()
        .is_none_or(|items| !items.iter().any(|item| video(item, SHORTS, "Saved Shorts").is_some()))
    {
        return Ok(Some("shorts-empty".into()));
    }
    Ok(None)
}

// Playlist order is user-editable. Walk all pages, not just the first new item.
pub(crate) async fn page(
    state: &SharedState,
    user: Uuid,
    cursor: Option<&str>,
) -> Result<(Vec<Value>, Option<String>), AppError> {
    let (client, row, access_token) = access(state, user).await?;
    let choices: Choices = if cursor.is_none() {
        refresh_choices(state, user, client, &access_token, row.generation).await?
    } else {
        serde_json::from_str(&row.choices)?
    };
    let (index, token): (usize, String) = cursor.map(serde_json::from_str).transpose()?.unwrap_or_default();
    let id = row.selected.get(index).ok_or_else(retry)?;
    let Some(title) = choices.get(id) else {
        let next = if index + 1 < row.selected.len() { Some(serde_json::to_string(&(index + 1, ""))?) } else { None };
        return Ok((Vec::new(), next));
    };
    let body = playlist_page(client, &access_token, id, &token).await.map_err(|_| retry())?;
    let rows = body["items"].as_array().ok_or_else(retry)?.iter().filter_map(|v| video(v, id, title)).collect();
    let next = if let Some(page) = body["nextPageToken"].as_str() {
        Some(serde_json::to_string(&(index, page))?)
    } else if index + 1 < row.selected.len() {
        Some(serde_json::to_string(&(index + 1, ""))?)
    } else {
        None
    };
    Ok((rows, next))
}
