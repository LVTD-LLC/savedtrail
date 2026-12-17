//! One database-backed schedule per connection. Never hold a transaction
//! across a provider request. Reclaim stale leases after worker restarts.
use crate::{AppError, SharedState, views};
use app_auth::CurrentUser;
use axum::{extract::State, response::Redirect};
use serde_json::Value;
use std::time::Duration;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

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
    github_id: Option<String>,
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
        RETURNING s.user_id,s.source,s.github_login,s.github_id,s.page_no,s.checkpoint,s.pending_head,s.lease AS "lease!"
    "#,
        Uuid::now_v7()
    )
    .fetch_optional(pool)
    .await
}

struct Failure(&'static str, i32);
const RETRY: Failure = Failure("Source unavailable. Retrying in 15 minutes.", 900);
const RECONNECT: Failure = Failure("Check access and reconnect Raindrop. Retrying in 6 hours.", 21600);

// Only the current backfill's directory is cached. Never reuse names across owners.
#[derive(Default)]
struct Directory {
    owner: Option<Uuid>,
    folders: std::collections::HashMap<i64, (String, Option<i64>)>,
}

fn web_link(raw: &str) -> Option<reqwest::Url> {
    let link = reqwest::Url::parse(raw).ok()?;
    (matches!(link.scheme(), "https" | "http")
        && link.host().is_some()
        && link.as_str().len() <= 1800
        && link.username().is_empty()
        && link.password().is_none())
    .then_some(link)
}

fn homepage(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = web_link(raw).or_else(|| {
        // GitHub also accepts bare domains. Do not reinterpret other schemes.
        let host = raw.split(['/', '?', '#']).next()?;
        if !host.contains('.') || host.contains([':', '@']) {
            return None;
        }
        web_link(&format!("https://{raw}"))
    })?;
    Some(url.into())
}

fn clean(s: &str) -> String {
    s.replace('\0', "").trim().to_owned()
}

impl Directory {
    fn extend(&mut self, rows: Vec<Value>) {
        for row in rows {
            if let (Some(id), Some(name)) = (row["_id"].as_i64(), row["title"].as_str()) {
                self.folders
                    .insert(id, (clean(name), row["parent"]["$id"].as_i64().or_else(|| row["parentId"].as_i64())));
            }
        }
    }

    fn path(&self, row: &Value) -> Option<String> {
        let mut id = row["collection"]["$id"].as_i64().or_else(|| row["collectionId"].as_i64())?;
        if id == -1 {
            return Some("Unsorted".into());
        }
        let mut names = Vec::new();
        let mut seen = std::collections::HashSet::new();
        while seen.insert(id) && names.len() < 64 {
            let Some((name, parent)) = self.folders.get(&id) else {
                names.push(format!("Collection {id}"));
                break;
            };
            names.push(name.clone());
            let Some(next) = parent else { break };
            id = *next;
        }
        names.reverse();
        Some(names.join(" / "))
    }
}

impl Task {
    fn request(&self, client: &reqwest::Client, token: &str) -> reqwest::RequestBuilder {
        if let Some(login) = &self.github_login {
            // Avoid following a reassigned username after an account rename.
            let profile = self.github_id.as_ref().map_or_else(|| format!("users/{login}"), |id| format!("user/{id}"));
            client
                .get(format!(
                    "https://api.github.com/{profile}/starred?sort=created&direction=desc&per_page=100&page={}",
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

    async fn fetch(
        &self,
        state: &SharedState,
        client: &reqwest::Client,
        directory: &mut Directory,
    ) -> Result<Vec<Value>, Failure> {
        let token = if self.github_login.is_none() {
            crate::raindrop::access(state, self.user_id).await.map_err(|_| RECONNECT)?
        } else {
            String::new()
        };
        let mut rows = self.rows(self.request(client, &token)).await?;
        if !rows.is_empty()
            && !rows.iter().any(|row| {
                if self.github_login.is_some() { row["repo"]["html_url"].is_string() } else { row["link"].is_string() }
            })
        {
            return Err(RETRY);
        }
        if self.github_login.is_none() && !rows.is_empty() {
            if self.page_no == 1 || directory.owner != Some(self.user_id) {
                let mut fresh = Directory::default();
                for endpoint in ["collections", "collections/childrens"] {
                    let request = client.get(format!("https://api.raindrop.io/rest/v1/{endpoint}")).bearer_auth(&token);
                    fresh.extend(self.rows(request).await?);
                }
                fresh.owner = Some(self.user_id);
                *directory = fresh;
            }
            for row in &mut rows {
                if let Some(path) = directory.path(row) {
                    row["collection_path"] = Value::String(path);
                }
            }
            if rows.len() < 50 {
                *directory = Directory::default();
            }
        }
        Ok(rows)
    }

    async fn rows(&self, request: reqwest::RequestBuilder) -> Result<Vec<Value>, Failure> {
        let mut response = request.send().await.map_err(|_| RETRY)?;
        match response.status().as_u16() {
            200 => {}
            404 if self.github_login.is_some() => {
                return Err(Failure("GitHub profile not found. Disconnect and reconnect GitHub.", 21600));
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
            let Some(link) = web_link(raw) else { continue };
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
            let external_id = item[id].as_i64().map(|n| n.to_string()).unwrap_or_default();
            let tags: Vec<_> = item[if github { "topics" } else { "tags" }]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(clean)
                .filter(|s| !s.is_empty())
                .collect();
            let collections: Vec<_> = item["collection_path"].as_str().map(clean).into_iter().collect();
            let note = clean(item[if github { "description" } else { "note" }].as_str().unwrap_or_default());
            let (site, language, license) = if github {
                let field = |v: &Value| v.as_str().map(clean).filter(|s| !s.is_empty());
                (
                    item["homepage"].as_str().and_then(homepage),
                    field(&item["language"]),
                    field(&item["license"]["spdx_id"]).filter(|s| s != "NOASSERTION"),
                )
            } else {
                (None, None, None)
            };
            sqlx::query!(
                "INSERT INTO save_origins(user_id,url,source,external_id,saved_at,tags,collections,note,homepage,language,license)
                VALUES ($1,$2,$3,$4,COALESCE($5,now()),$6,$7,$8,$9,$10,$11)
                ON CONFLICT(user_id,url,source,external_id) DO UPDATE SET
                saved_at=COALESCE($5,save_origins.saved_at),tags=excluded.tags,
                collections=excluded.collections,note=excluded.note,
                homepage=excluded.homepage,language=excluded.language,license=excluded.license",
                self.user_id,
                link.as_str(),
                self.source,
                external_id,
                saved,
                &tags,
                &collections,
                note,site,language,license
            )
            .execute(&mut *tx)
            .await?;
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

async fn step(state: &SharedState, client: &reqwest::Client, directory: &mut Directory) -> Result<bool, sqlx::Error> {
    let Some(task) = claim(&state.pool).await? else { return Ok(false) };
    match task.fetch(state, client, directory).await {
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
    let mut directory = Directory::default();
    loop {
        let pause = match step(&state, &client, &mut directory).await {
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

    #[test]
    fn project_sites_are_web_links_only() {
        assert_eq!(homepage("docs.example.org/start").as_deref(), Some("https://docs.example.org/start"));
        for bad in
            ["", "javascript:alert(1)", "https://user:pass@example.org", "file:///etc/passwd", "data:text/plain,x"]
        {
            assert!(homepage(bad).is_none());
        }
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
        let mut first = next(&pool).await;
        stale.store(&pool, &[star(999)]).await.unwrap();
        assert_eq!(count(&pool).await, 0);
        let req = first.request(&reqwest::Client::new(), "unused").build().unwrap();
        assert_eq!(
            req.url().as_str(),
            "https://api.github.com/users/octocat/starred?sort=created&direction=desc&per_page=100&page=1"
        );
        assert!(!req.headers().contains_key("authorization"));
        assert_eq!(req.headers()["accept"], "application/vnd.github.star+json");
        first.github_id = Some("583231".into());
        let verified = first.request(&reqwest::Client::new(), "unused").build().unwrap();
        assert_eq!(verified.url().path(), "/user/583231/starred");
        assert!(!verified.headers().contains_key("authorization"));
        let page: Vec<_> = (1..=100).rev().map(star).collect();
        first.store(&pool, &page).await.unwrap();
        let second = next(&pool).await;
        assert_eq!(second.page_no, 2);
        second.fail(&pool, RETRY).await.unwrap();
        assert!(claim(&pool).await.unwrap().is_none());
        due(&pool).await;
        let retry = next(&pool).await;
        assert_eq!(retry.page_no, 2);
        let mut repo = star(0);
        repo["repo"]["homepage"] = json!("https://tool.example.org");
        repo["repo"]["language"] = json!("TypeScript");
        repo["repo"]["license"] = json!({"spdx_id":"Apache-2.0"});
        repo["repo"]["description"] = json!("Run offline");
        repo["repo"]["topics"] = json!(["cli"]);
        let mut unsafe_repo = star(1);
        unsafe_repo["repo"]["homepage"] = json!("javascript:alert(1)");
        retry.store(&pool, &[unsafe_repo, repo]).await.unwrap();
        let data = sqlx::query!("SELECT homepage,language,license,note,tags FROM save_origins WHERE external_id='0'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(data.homepage.as_deref(), Some("https://tool.example.org/"));
        assert_eq!(data.language.as_deref(), Some("TypeScript"));
        assert_eq!(data.license.as_deref(), Some("Apache-2.0"));
        assert_eq!(data.note, "Run offline");
        assert_eq!(data.tags, ["cli"]);
        assert_eq!(
            sqlx::query_scalar!("SELECT count(*) FROM save_origins WHERE homepage IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap(),
            Some(1)
        );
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
    async fn shared_link_keeps_context_and_nested_origins(pool: sqlx::PgPool) {
        let user = owner(&pool).await;
        sqlx::query!("INSERT INTO saved_items(user_id,url,title,source,context) VALUES ($1,'https://example.com/','Custom','Manual','From Maya')",user).execute(&pool).await.unwrap();
        sqlx::query!("INSERT INTO raindrop_connections(user_id,sealed,expires_at) VALUES ($1,'fake',now())", user)
            .execute(&pool)
            .await
            .unwrap();
        let mut directory = Directory::default();
        directory.extend(vec![json!({"_id":5,"title":"Reading"}), json!({"_id":6,"title":"Rust","parent":{"$id":5}})]);
        let mut row = json!({"_id":7,"link":"https://example.com","collection":{"$id":6},"tags":["async","rust"],"note":"Book club","created":"2025-03-01T10:00:00Z"});
        row["collection_path"] = json!(directory.path(&row));
        for _ in 0..2 {
            due(&pool).await;
            next(&pool).await.store(&pool, std::slice::from_ref(&row)).await.unwrap();
        }
        let origins = sqlx::query!(
            "SELECT tags,collections,note,title,context FROM save_origins JOIN saved_items USING(user_id,url)"
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(origins.len(), 1);
        let o = &origins[0];
        assert_eq!(o.tags, ["async", "rust"]);
        assert_eq!(o.collections, ["Reading / Rust"]);
        assert_eq!(o.note, "Book club");
        assert_eq!(o.context, "From Maya");
        assert_eq!(o.title, "Custom");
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
