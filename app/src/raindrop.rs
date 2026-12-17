//! SavedTrail connections are not sign-in identities. The OAuth flow belongs
//! to one session; only its owner can use the resulting encrypted grant.
use crate::{AppError, SharedState};
use app_auth::{CurrentUser, sessions};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct Client {
    id: String,
    secret: String,
    callback: String,
    http: reqwest::Client,
    endpoint: String,
    key: LessSafeKey,
}
#[derive(Deserialize, Serialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    expires_in: i64,
}
fn retry() -> AppError {
    AppError::Status(
        StatusCode::BAD_REQUEST,
        "Raindrop connection unavailable. Return to Integrations and reconnect.".into(),
    )
}
impl Client {
    pub fn from_env(site: &str) -> anyhow::Result<Option<Self>> {
        let id = std::env::var("RAINDROP_CLIENT_ID").unwrap_or_default();
        let secret = std::env::var("RAINDROP_CLIENT_SECRET").unwrap_or_default();
        if id.is_empty() && secret.is_empty() {
            return Ok(None);
        }
        anyhow::ensure!(!id.trim().is_empty() && !secret.trim().is_empty(), "Set both Raindrop credentials");
        let url = reqwest::Url::parse(site)?;
        anyhow::ensure!(
            url.scheme() == "https" || matches!(url.host_str(), Some("localhost" | "127.0.0.1")),
            "Raindrop requires HTTPS"
        );
        Ok(Some(Self::new(id, secret, site)?))
    }
    fn new(id: String, secret: String, site: &str) -> anyhow::Result<Self> {
        // Domain-separated key. Rotating the client secret requires reconnecting.
        let key = ring::hmac::sign(
            &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes()),
            b"SavedTrail/Raindrop/v1",
        );
        let key = LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, key.as_ref()).expect("32-byte key"));
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(8))
            .build()?;
        Ok(Self {
            id,
            secret,
            key,
            http,
            callback: format!("{}/integrations/raindrop/callback", site.trim_end_matches('/')),
            // Use the canonical endpoint: the vanity URL returns a 307. Never forward credentials via redirects.
            endpoint: "https://api.raindrop.io/v1/oauth/access_token".into(),
        })
    }
    fn seal(&self, user: Uuid, tokens: &Tokens) -> Result<Vec<u8>, AppError> {
        let mut nonce = [0; 12];
        getrandom::fill(&mut nonce)?;
        let mut data = serde_json::to_vec(tokens)?;
        self.key
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(user.as_bytes()), &mut data)
            .map_err(|_| retry())?;
        let mut out = nonce.to_vec();
        out.extend(data);
        Ok(out)
    }
    fn open(&self, user: Uuid, mut data: Vec<u8>) -> Result<Tokens, AppError> {
        let (nonce, data) = data.split_at_mut_checked(12).ok_or_else(retry)?;
        let plaintext = self
            .key
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).map_err(|_| retry())?,
                Aad::from(user.as_bytes()),
                data,
            )
            .map_err(|_| retry())?;
        serde_json::from_slice(plaintext).map_err(|_| retry())
    }
    async fn exchange(&self, code: Option<&str>, refresh: &str) -> Result<Tokens, AppError> {
        let mut payload = if let Some(code) = code {
            serde_json::json!({"grant_type":"authorization_code","code":code,"redirect_uri":self.callback})
        } else {
            serde_json::json!({"grant_type":"refresh_token","refresh_token":refresh})
        };
        payload["client_id"] = self.id.clone().into();
        payload["client_secret"] = self.secret.clone().into();
        let mut response = self
            .http
            .post(&self.endpoint)
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload.to_string())
            .send()
            .await
            .map_err(|_| retry())?;
        if !response.status().is_success() {
            return Err(retry());
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| retry())? {
            if data.len() + chunk.len() > 65536 {
                return Err(retry());
            }
            data.extend(chunk);
        }
        let mut tokens: Tokens = serde_json::from_slice(&data).map_err(|_| retry())?;
        if tokens.refresh_token.is_empty() {
            tokens.refresh_token = refresh.into()
        }
        if tokens.access_token.is_empty() || tokens.refresh_token.is_empty() || tokens.expires_in <= 0 {
            return Err(retry());
        }
        Ok(tokens)
    }
}

pub async fn private_response(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let private = request.uri().path().starts_with("/integrations/raindrop/");
    let mut response = next.run(request).await;
    if private {
        response.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("private, no-store"));
        response.headers_mut().insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    }
    response
}

fn session(headers: &HeaderMap) -> Result<Vec<u8>, AppError> {
    Ok(Sha256::digest(sessions::token_from_headers(headers).ok_or_else(retry)?).to_vec())
}
pub async fn connect(
    State(state): State<SharedState>,
    _: CurrentUser,
    headers: HeaderMap,
) -> Result<Redirect, AppError> {
    let client = state.raindrop.as_ref().ok_or_else(retry)?;
    let mut random = [0; 32];
    getrandom::fill(&mut random)?;
    let token = hex::encode(random);
    let hash = Sha256::digest(&token).to_vec();
    sqlx::query!("INSERT INTO raindrop_flows(session_hash,state_hash) VALUES ($1,$2) ON CONFLICT(session_hash) DO UPDATE SET state_hash=excluded.state_hash, expires_at=excluded.expires_at",session(&headers)?,hash).execute(&state.pool).await?;
    let mut url = reqwest::Url::parse("https://raindrop.io/oauth/authorize")?;
    url.query_pairs_mut()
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
    let failed = || redirect("/integrations?raindrop=failed");
    let Some(token) = query.state else { return Ok(failed()) };
    let client = state.raindrop.as_ref().ok_or_else(retry)?;
    let hash = Sha256::digest(token).to_vec();
    let session_hash = session(&headers)?;
    let consumed = sqlx::query!(
        "DELETE FROM raindrop_flows WHERE session_hash=$1 AND state_hash=$2 AND expires_at>now()",
        session_hash,
        hash
    )
    .execute(&state.pool)
    .await?;
    if consumed.rows_affected() != 1 {
        return Ok(failed());
    }
    if query.error.is_some() {
        return Ok(redirect("/integrations?raindrop=denied"));
    }
    let Some(code) = query.code.filter(|s| !s.is_empty() && s.len() <= 4096) else { return Ok(failed()) };
    let Ok(tokens) = client.exchange(Some(&code), "").await else {
        tracing::warn!("Raindrop token exchange failed");
        return Ok(redirect("/integrations?raindrop=exchange"));
    };
    let sealed = client.seal(user.id, &tokens)?;
    let result=sqlx::query!("INSERT INTO raindrop_connections(user_id,sealed,expires_at) SELECT user_id,$2,now()+$3::bigint * interval '1 second' FROM sessions WHERE token_hash=$1 AND user_id=$4 AND expires_at>now() ON CONFLICT(user_id) DO UPDATE SET sealed=excluded.sealed,expires_at=excluded.expires_at",session_hash,sealed,tokens.expires_in,user.id).execute(&state.pool).await?;
    if result.rows_affected() != 1 {
        return Ok(failed());
    }
    Ok(redirect("/integrations?raindrop=connected"))
}
pub async fn disconnect(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
) -> Result<Redirect, AppError> {
    sqlx::query!("WITH cancelled AS (DELETE FROM raindrop_flows f USING sessions s WHERE f.session_hash=s.token_hash AND s.user_id=$1) DELETE FROM raindrop_connections WHERE user_id=$1",user.id).execute(&state.pool).await?;
    Ok(Redirect::to("/integrations?raindrop=disconnected"))
}
pub async fn access(state: &SharedState, user: Uuid) -> Result<String, AppError> {
    let client = state.raindrop.as_ref().ok_or_else(retry)?;
    // Serialize refreshes so a rotated token cannot be overwritten by another import.
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query!("SELECT sealed,expires_at FROM raindrop_connections WHERE user_id=$1 FOR UPDATE", user)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(retry)?;
    let mut tokens = client.open(user, row.sealed)?;
    if row.expires_at <= time::OffsetDateTime::now_utc() + time::Duration::minutes(1) {
        tokens = client.exchange(None, &tokens.refresh_token).await?;
        let sealed = client.seal(user, &tokens)?;
        sqlx::query!("UPDATE raindrop_connections SET sealed=$2,expires_at=now()+$3::bigint * interval '1 second' WHERE user_id=$1",user,sealed,tokens.expires_in).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(tokens.access_token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, body::Body, http::Request, routing::post};
    use serde_json::{Value, json};
    use tower::ServiceExt;
    const SITE: &str = "http://localhost:3000";
    async fn call(app: &Router, method: &str, path: &str, session: &str) -> Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header(header::COOKIE, format!("session={session}"))
                    .header(header::ORIGIN, SITE)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    }
    #[sqlx::test(migrations = "../migrations")]
    async fn raindrop_session_binding_refresh_and_disconnect(pool: sqlx::PgPool) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mock = Router::new().route(
            "/token",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body["client_secret"], "test-secret");
                if body["grant_type"] == "authorization_code" {
                    assert_eq!(body["redirect_uri"], "http://localhost:3000/integrations/raindrop/callback");
                    if body["code"] == "rejected" {
                        return Json(json!({"result":false,"status":400}));
                    }
                    assert_eq!(body["code"], "abc");
                    Json(json!({"access_token":"initial","refresh_token":"renew","expires_in":30}))
                } else {
                    assert_eq!(body["refresh_token"], "renew");
                    Json(json!({"access_token":"second","expires_in":3600}))
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
        let mut client = Client::new("id".into(), "test-secret".into(), SITE).unwrap();
        assert_eq!(client.endpoint, "https://api.raindrop.io/v1/oauth/access_token");
        client.endpoint = format!("http://{addr}/token");
        let (mut state, r) = crate::build(
            app_core::Config {
                bind_addr: "127.0.0.1:0".into(),
                site_url: SITE.into(),
                database_url: String::new(),
                session_ttl_days: 30,
            },
            pool.clone(),
        );
        drop(r);
        std::sync::Arc::get_mut(&mut state).unwrap().raindrop = Some(client);
        let app = crate::routes::router(state.clone());
        let owner = Uuid::now_v7();
        sqlx::query!("INSERT INTO users (id,email,password_hash) VALUES ($1,'rd@example.com','unused')", owner)
            .execute(&pool)
            .await
            .unwrap();
        let first = sessions::create(&pool, owner, time::Duration::days(1)).await.unwrap();
        let other = sessions::create(&pool, owner, time::Duration::days(1)).await.unwrap();
        for (params, notice) in [("error=access_denied", "denied"), ("code=rejected", "exchange")] {
            let start = call(&app, "POST", "/integrations/raindrop/connect", &first).await;
            let url = reqwest::Url::parse(start.headers()[header::LOCATION].to_str().unwrap()).unwrap();
            let token = url.query_pairs().find(|p| p.0 == "state").unwrap().1;
            let path = format!("/integrations/raindrop/callback?{params}&state={token}");
            let res = call(&app, "GET", &path, &first).await;
            assert_eq!(res.headers()[header::LOCATION], format!("/integrations?raindrop={notice}"));
            assert!(access(&state, owner).await.is_err());
        }
        let start = call(&app, "POST", "/integrations/raindrop/connect", &first).await;
        let url = reqwest::Url::parse(start.headers()[header::LOCATION].to_str().unwrap()).unwrap();
        assert_eq!(url.host_str(), Some("raindrop.io"));
        assert!(!url.as_str().contains("test-secret"));
        let token = url.query_pairs().find(|p| p.0 == "state").unwrap().1;
        let path = format!("/integrations/raindrop/callback?code=abc&state={token}");
        for (session, result) in [(&other, "failed"), (&first, "connected"), (&first, "failed")] {
            let response = call(&app, "GET", &path, session).await;
            assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
            assert_eq!(response.headers()[header::LOCATION], format!("/integrations?raindrop={result}"));
        }
        let row = sqlx::query!("SELECT sealed FROM raindrop_connections WHERE user_id=$1", owner)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!String::from_utf8_lossy(&row.sealed).contains("renew"));
        assert!(state.raindrop.as_ref().unwrap().open(Uuid::now_v7(), row.sealed).is_err());
        assert_eq!(access(&state, owner).await.ok().as_deref(), Some("second"));
        assert!(access(&state, Uuid::now_v7()).await.is_err());
        let res = call(&app, "POST", "/integrations/raindrop/disconnect", &first).await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert!(access(&state, owner).await.is_err());
        server.abort();
    }
}
