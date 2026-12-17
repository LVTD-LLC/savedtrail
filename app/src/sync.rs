//! One database-backed schedule per connection. Never hold a transaction
//! across a provider request. Reclaim stale leases after worker restarts.
use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::{
    extract::{Form, State},
    http::StatusCode,
    response::Redirect,
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct GitHub {
    username: String,
}

pub async fn connect_github(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
    Form(form): Form<GitHub>,
) -> Result<Redirect, AppError> {
    let login = form.username.trim().trim_start_matches('@');
    if login.is_empty()
        || login.len() > 39
        || login.starts_with('-')
        || login.ends_with('-')
        || login.contains("--")
        || !login.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(AppError::Status(StatusCode::BAD_REQUEST, "Enter a GitHub username, not a URL.".into()));
    }
    sqlx::query!(
        "INSERT INTO source_syncs(user_id,source,github_login) VALUES ($1,'GitHub',$2) ON CONFLICT DO NOTHING",
        user.id,
        login
    )
    .execute(&state.pool)
    .await?;
    Ok(Redirect::to("/integrations"))
}

pub async fn disconnect_github(
    State(state): State<SharedState>,
    CurrentUser(user): CurrentUser,
) -> Result<Redirect, AppError> {
    sqlx::query!("DELETE FROM source_syncs WHERE user_id=$1 AND source='GitHub'", user.id).execute(&state.pool).await?;
    Ok(Redirect::to("/integrations"))
}

pub struct Status {
    pub source: String,
    pub github_login: Option<String>,
    last_success: Option<OffsetDateTime>,
    failure: Option<String>,
    page_no: i32,
    added: i64,
    busy: bool,
}

impl Status {
    pub fn label(&self) -> String {
        if let Some(reason) = &self.failure {
            return reason.clone();
        }
        if self.busy || self.page_no > 1 {
            return format!("Syncing · {} links added", self.added);
        }
        match self.last_success {
            None => "Backfill queued".into(),
            Some(t) => format!("Last synced {} · {} added", views::short_date(t), self.added),
        }
    }
}

pub async fn statuses(state: &SharedState, user: Uuid) -> Result<Vec<Status>, sqlx::Error> {
    sqlx::query_as!(
        Status,
        r#"SELECT source, github_login, last_success, failure, page_no, added,
        lease IS NOT NULL AS "busy!" FROM source_syncs WHERE user_id=$1"#,
        user
    )
    .fetch_all(&state.pool)
    .await
}

struct Task {
    user_id: Uuid,
    source: String,
    github_login: Option<String>,
    page_no: i32,
    checkpoint: Option<String>,
    pending_head: Option<String>,
    lease: Uuid,
}

async fn claim(pool: &sqlx::PgPool) -> Result<Option<Task>, sqlx::Error> {
    sqlx::query_as!(
        Task,
        r#"
        WITH candidate AS (
            SELECT user_id,source FROM source_syncs WHERE due_at <= now()
            ORDER BY due_at LIMIT 1 FOR UPDATE SKIP LOCKED
        )
        UPDATE source_syncs s SET due_at=now()+interval '2 minutes', lease=$1,
          added=CASE WHEN page_no=1 THEN 0 ELSE added END, failure=NULL
        FROM candidate c WHERE (s.user_id,s.source)=(c.user_id,c.source)
        RETURNING s.user_id,s.source,s.github_login,s.page_no,s.checkpoint,s.pending_head,s.lease AS "lease!"
    "#,
        Uuid::now_v7()
    )
    .fetch_optional(pool)
    .await
}

struct Failure(&'static str, i32);
const RETRY: Failure = Failure("Source unavailable. Retrying in 15 minutes.", 900);
const RECONNECT: Failure = Failure("Check access and reconnect Raindrop. Retrying in 6 hours.", 21600);

impl Task {
    fn request(&self, client: &reqwest::Client, token: &str) -> reqwest::RequestBuilder {
        if let Some(login) = &self.github_login {
            client
                .get(format!(
                    "https://api.github.com/users/{login}/starred?sort=created&direction=desc&per_page=100&page={}",
                    self.page_no
                ))
                .header("Accept", "application/vnd.github.star+json")
        } else {
            client
                .get(format!(
                    "https://api.raindrop.io/rest/v1/raindrops/0?sort=-created&perpage=50&page={}",
                    self.page_no - 1
                ))
                .bearer_auth(token)
        }
    }

    async fn fetch(&self, state: &SharedState, client: &reqwest::Client) -> Result<Vec<Value>, Failure> {
        let token = if self.github_login.is_none() {
            crate::raindrop::access(state, self.user_id).await.map_err(|_| RECONNECT)?
        } else {
            String::new()
        };
        let mut response = self.request(client, &token).send().await.map_err(|_| RETRY)?;
        match response.status().as_u16() {
            200 => {}
            404 if self.github_login.is_some() => {
                return Err(Failure("GitHub profile not found. Disconnect and check the username.", 21600));
            }
            401 | 403 if self.github_login.is_none() => return Err(RECONNECT),
            403 | 429 => return Err(Failure("Rate limited. Retrying in one hour.", 3600)),
            _ => return Err(RETRY),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| RETRY)? {
            if bytes.len() + chunk.len() > 16 * 1024 * 1024 {
                return Err(RETRY);
            }
            bytes.extend(chunk);
        }
        let mut data: Value = serde_json::from_slice(&bytes).map_err(|_| RETRY)?;
        if self.github_login.is_none() {
            if data["result"] == false {
                return Err(RETRY);
            }
            data = data.get_mut("items").ok_or(RETRY)?.take();
        }
        let Value::Array(rows) = data else { return Err(RETRY) };
        if !rows.is_empty()
            && !rows.iter().any(|row| {
                if self.github_login.is_some() { row["repo"]["html_url"].is_string() } else { row["link"].is_string() }
            })
        {
            return Err(RETRY);
        }
        Ok(rows)
    }

    async fn fail(&self, pool: &sqlx::PgPool, Failure(message, seconds): Failure) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE source_syncs SET lease=NULL, failure=$4, due_at=now()+$5::int * interval '1 second'
            WHERE user_id=$1 AND source=$2 AND lease=$3",
            self.user_id,
            self.source,
            self.lease,
            message,
            seconds
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    async fn store(&self, pool: &sqlx::PgPool, rows: &[Value]) -> Result<(), sqlx::Error> {
        let github = self.github_login.is_some();
        let size = if github { 100 } else { 50 };
        let mut tx = pool.begin().await?;
        // A disconnect/reconnect or lease takeover invalidates this response.
        if sqlx::query!(
            "SELECT user_id FROM source_syncs WHERE user_id=$1 AND source=$2 AND lease=$3 FOR UPDATE",
            self.user_id,
            self.source,
            self.lease
        )
        .fetch_optional(&mut *tx)
        .await?
        .is_none()
        {
            return Ok(());
        }
        let mut head = self.pending_head.clone();
        let mut added = 0i64;
        let mut complete = rows.len() < size;
        for (index, row) in rows.iter().enumerate() {
            let (item, title, url, id, date) = if github {
                (&row["repo"], "full_name", "html_url", "id", &row["starred_at"])
            } else {
                (row, "title", "link", "_id", &row["created"])
            };
            let Some(raw) = item[url].as_str() else { continue };
            // Stop only at the previous successful run's head, never at
            // an arbitrary duplicate from a manual save or another source.
            let marker = item[id].as_i64().map(|id| format!("{id}:{}", date.as_str().unwrap_or_default()));
            if self.page_no == 1 && index == 0 {
                head = marker.clone()
            }
            if marker.is_some() && self.checkpoint == marker {
                complete = true;
            }
            let Ok(link) = reqwest::Url::parse(raw) else { continue };
            if !matches!(link.scheme(), "https" | "http")
                || link.host().is_none()
                || link.as_str().len() > 1800
                || !link.username().is_empty()
                || link.password().is_some()
            {
                continue;
            }
            let title: String = item[title]
                .as_str()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(link.as_str())
                .chars()
                .take(500)
                .collect();
            let saved = date.as_str().and_then(|v| OffsetDateTime::parse(v, &Rfc3339).ok());
            let inserted=sqlx::query!("INSERT INTO saved_items(user_id,url,title,source,saved_at) VALUES ($1,$2,$3,$4,COALESCE($5,now())) ON CONFLICT DO NOTHING",
                self.user_id,link.as_str(),title,self.source,saved).execute(&mut *tx).await?;
            added += inserted.rows_affected() as i64;
        }
        sqlx::query!(
            "UPDATE source_syncs SET lease=NULL,added=added+$4,
            page_no=CASE WHEN $5 THEN 1 ELSE page_no+1 END,
            checkpoint=CASE WHEN $5 THEN $6 ELSE checkpoint END,
            pending_head=CASE WHEN $5 THEN NULL ELSE $6 END,
            last_success=CASE WHEN $5 THEN now() ELSE last_success END,
            due_at=CASE WHEN $5 THEN now()+interval '24 hours' ELSE now() END
            WHERE user_id=$1 AND source=$2 AND lease=$3",
            self.user_id,
            self.source,
            self.lease,
            added,
            complete,
            head
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
}

async fn step(state: &SharedState, client: &reqwest::Client) -> Result<bool, sqlx::Error> {
    let Some(task) = claim(&state.pool).await? else { return Ok(false) };
    match task.fetch(state, client).await {
        Ok(rows) => task.store(&state.pool, &rows).await?,
        Err(reason) => {
            tracing::warn!(source=%task.source,reason=reason.0,"Bookmark sync deferred");
            task.fail(&state.pool, reason).await?;
        }
    }
    Ok(true)
}

pub async fn run(state: SharedState) {
    let client = reqwest::Client::builder()
        .user_agent("SavedTrail bookmark importer")
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .expect("sync HTTP client");
    loop {
        let pause = match step(&state, &client).await {
            Ok(true) => 2,
            Ok(false) => 10,
            Err(_) => {
                tracing::error!("Bookmark sync database failure");
                30
            }
        };
        tokio::time::sleep(Duration::from_secs(pause)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn owner(pool: &sqlx::PgPool) -> Uuid {
        let user = Uuid::now_v7();
        sqlx::query!("INSERT INTO users(id,email,password_hash) VALUES ($1,'sync@example.com','unused')", user)
            .execute(pool)
            .await
            .unwrap();
        user
    }
    async fn due(pool: &sqlx::PgPool) {
        sqlx::query!("UPDATE source_syncs SET due_at=now()").execute(pool).await.unwrap();
    }
    async fn count(pool: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM saved_items"#).fetch_one(pool).await.unwrap()
    }
    async fn next(pool: &sqlx::PgPool) -> Task {
        claim(pool).await.unwrap().unwrap()
    }

    fn star(id: i64) -> Value {
        json!({"starred_at":"2026-01-03T00:00:00Z","repo":{"id":id,"full_name":format!("example/{id}"),"html_url":format!("https://github.com/example/{id}")}})
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn github_backfill_retry_daily_and_stale_lease(pool: sqlx::PgPool) {
        let user = owner(&pool).await;
        sqlx::query!("INSERT INTO source_syncs(user_id,source,github_login) VALUES ($1,'GitHub','octocat')", user)
            .execute(&pool)
            .await
            .unwrap();
        let stale = next(&pool).await;
        assert!(claim(&pool).await.unwrap().is_none());
        due(&pool).await;
        let first = next(&pool).await;
        stale.store(&pool, &[star(999)]).await.unwrap();
        assert_eq!(count(&pool).await, 0);
        let req = first.request(&reqwest::Client::new(), "unused").build().unwrap();
        assert_eq!(
            req.url().as_str(),
            "https://api.github.com/users/octocat/starred?sort=created&direction=desc&per_page=100&page=1"
        );
        assert!(!req.headers().contains_key("authorization"));
        assert_eq!(req.headers()["accept"], "application/vnd.github.star+json");
        let page: Vec<_> = (1..=100).rev().map(star).collect();
        first.store(&pool, &page).await.unwrap();
        let second = next(&pool).await;
        assert_eq!(second.page_no, 2);
        second.fail(&pool, RETRY).await.unwrap();
        assert!(claim(&pool).await.unwrap().is_none());
        due(&pool).await;
        let retry = next(&pool).await;
        assert_eq!(retry.page_no, 2);
        retry.store(&pool, &[star(1), star(0)]).await.unwrap();
        assert_eq!(count(&pool).await, 101);
        assert!(claim(&pool).await.unwrap().is_none());
        let row = sqlx::query!("SELECT last_success, due_at, added FROM source_syncs").fetch_one(&pool).await.unwrap();
        assert_eq!(row.added, 101);
        assert_eq!(row.due_at - row.last_success.unwrap(), time::Duration::hours(24));
        due(&pool).await;
        let daily = next(&pool).await;
        assert_eq!(daily.page_no, 1);
        let new_page: Vec<_> = (3..=102).rev().map(star).collect();
        daily.store(&pool, &new_page).await.unwrap();
        assert_eq!(count(&pool).await, 103);
        assert!(claim(&pool).await.unwrap().is_none(), "stop at the previous head, not the end of the feed");
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn raindrop_backfill_daily_and_disconnect(pool: sqlx::PgPool) {
        let user = owner(&pool).await;
        sqlx::query!("INSERT INTO raindrop_connections(user_id,sealed,expires_at) VALUES ($1,'fake',now())", user)
            .execute(&pool)
            .await
            .unwrap();
        let first = next(&pool).await;
        let req = first.request(&reqwest::Client::new(), "test").build().unwrap();
        assert_eq!(req.headers()["authorization"], "Bearer test");
        assert_eq!(req.url().as_str(), "https://api.raindrop.io/rest/v1/raindrops/0?sort=-created&perpage=50&page=0");
        let item = |id: i64| json!({"_id":id,"created":"2026-01-02T00:00:00Z","title":"Article","link":format!("https://example.com/{id}")});
        let page: Vec<_> = (1..=50).rev().map(item).collect();
        first.store(&pool, &page).await.unwrap();
        let second = next(&pool).await;
        assert_eq!(second.page_no, 2);
        second.store(&pool, &[item(0), json!({"link":"javascript:alert(1)"})]).await.unwrap();
        assert_eq!(count(&pool).await, 51);
        due(&pool).await;
        let daily = next(&pool).await;
        daily.store(&pool, &[item(51), item(50)]).await.unwrap();
        assert_eq!(count(&pool).await, 52);
        due(&pool).await;
        let running = next(&pool).await;
        sqlx::query!("DELETE FROM raindrop_connections WHERE user_id=$1", user).execute(&pool).await.unwrap();
        running.store(&pool, &[item(53)]).await.unwrap();
        assert_eq!(count(&pool).await, 52);
        assert!(claim(&pool).await.unwrap().is_none());
    }
}
