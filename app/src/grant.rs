use crate::AppError;
use axum::http::{StatusCode, header};
use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
pub struct Client {
    youtube: bool,
    pub(crate) api: String,
    pub(crate) id: String,
    secret: String,
    pub(crate) callback: String,
    pub(crate) http: reqwest::Client,
    pub(crate) endpoint: String,
    key: LessSafeKey,
}
#[derive(Deserialize, Serialize)]
pub(crate) struct Tokens {
    pub(crate) access_token: String,
    #[serde(default)]
    pub(crate) refresh_token: String,
    pub(crate) expires_in: i64,
}
fn retry() -> AppError {
    AppError::Status(
        StatusCode::BAD_REQUEST,
        "Import connection unavailable. Return to Integrations and reconnect.".into(),
    )
}
impl Client {
    pub fn from_env(site: &str, youtube: bool) -> anyhow::Result<Option<Self>> {
        let id = std::env::var(if youtube { "YOUTUBE_CLIENT_ID" } else { "RAINDROP_CLIENT_ID" }).unwrap_or_default();
        let secret =
            std::env::var(if youtube { "YOUTUBE_CLIENT_SECRET" } else { "RAINDROP_CLIENT_SECRET" }).unwrap_or_default();
        if id.is_empty() && secret.is_empty() {
            return Ok(None);
        }
        anyhow::ensure!(!id.trim().is_empty() && !secret.trim().is_empty(), "Set both integration credentials");
        let url = reqwest::Url::parse(site)?;
        anyhow::ensure!(
            url.scheme() == "https" || matches!(url.host_str(), Some("localhost" | "127.0.0.1")),
            "OAuth requires HTTPS"
        );
        Ok(Some(Self::new(id, secret, site, youtube)?))
    }
    pub(crate) fn new(id: String, secret: String, site: &str, youtube: bool) -> anyhow::Result<Self> {
        // Domain-separated key. Rotating the client secret requires reconnecting.
        let key = ring::hmac::sign(
            &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes()),
            if youtube { b"SavedTrail/YouTube/v1" } else { b"SavedTrail/Raindrop/v1" },
        );
        let key = LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, key.as_ref()).expect("32-byte key"));
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(8))
            .build()?;
        let provider = if youtube { "youtube" } else { "raindrop" };
        Ok(Self {
            youtube,
            api: if youtube { "https://www.googleapis.com/youtube/v3".into() } else { String::new() },
            id,
            secret,
            key,
            http,
            callback: format!("{}/integrations/{provider}/callback", site.trim_end_matches('/')),
            // Use the canonical endpoint: the vanity URL returns a 307. Never forward credentials via redirects.
            endpoint: if youtube {
                "https://oauth2.googleapis.com/token"
            } else {
                "https://api.raindrop.io/v1/oauth/access_token"
            }
            .into(),
        })
    }
    pub(crate) fn seal(&self, user: Uuid, tokens: &Tokens) -> Result<Vec<u8>, AppError> {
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
    pub(crate) fn open(&self, user: Uuid, mut data: Vec<u8>) -> Result<Tokens, AppError> {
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
    pub(crate) async fn exchange(&self, code: Option<&str>, refresh: &str) -> Result<Tokens, AppError> {
        let mut payload = if let Some(code) = code {
            serde_json::json!({"grant_type":"authorization_code","code":code,"redirect_uri":self.callback})
        } else {
            serde_json::json!({"grant_type":"refresh_token","refresh_token":refresh})
        };
        payload["client_id"] = self.id.clone().into();
        payload["client_secret"] = self.secret.clone().into();
        let request = self.http.post(&self.endpoint);
        let mut response = if self.youtube {
            request.form(&payload)
        } else {
            request.header(header::CONTENT_TYPE, "application/json").body(payload.to_string())
        }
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
