//! Search by meaning. Bookmarks are cut into passages, embedded through
//! OpenRouter and stored in Qdrant (`vectors.rs`), which keeps every point
//! scoped to its owner. Qdrant holds only ids; passage text stays in Postgres.
//!
//! Indexing is driven by the `search_queue` table, filled by triggers on
//! `saved_items`, so every import path is covered without calling into this
//! module. Nothing here runs on a request except embedding the query, and a
//! failure there falls back to keyword results.
use crate::SharedState;
use crate::vectors::{Client as Vectors, Point};
use anyhow::{Context as _, ensure};
use serde::Deserialize;
use serde_json::{Map, json};
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

const ENDPOINT: &str = "https://openrouter.ai/api/v1/embeddings";
const DEFAULT_MODEL: &str = "openai/text-embedding-3-small";
/// Cosine similarity below which a passage is not shown as a match. Unrelated
/// text scores about 0.1 to 0.25 with the default model; override per model.
const DEFAULT_MIN_SCORE: f32 = 0.3;
/// Payload keys. Ids only: never text, titles or emails.
const BOOKMARK_KEY: &str = "bookmark_id";
const ORDINAL_KEY: &str = "ordinal";

/// Start of the imported text embedded together with the title, notes and tags.
const HEAD_CHARS: usize = 500;
/// Small windows: a passage is shown whole under a result, so it must stay on one subject.
pub(crate) const CHUNK_CHARS: usize = 500;
const OVERLAP_CHARS: usize = 80;
/// About 27,000 characters of a long page; the rest stays findable by keyword.
const MAX_CHUNKS: usize = 64;
/// Longest text sent for one embedding, well under every supported model's limit.
const MAX_INPUT_CHARS: usize = 6000;
/// Imported text read per bookmark; enough to fill `MAX_CHUNKS`.
const CONTENT_CHARS: i32 = 32_000;
const BATCH_BOOKMARKS: i64 = 16;
const BATCH_INPUTS: usize = 64;
/// Nearest passages requested per search; several can belong to one bookmark.
const NEAREST: usize = 200;
const CACHED_QUERIES: usize = 128;

/// The embedding model. No Debug: the key must not appear in logs.
pub struct Semantic {
    http: reqwest::Client,
    pub(crate) endpoint: String,
    key: String,
    model: String,
    min_score: f32,
    /// Recent query vectors, so paging through results embeds the query once.
    recent: Mutex<VecDeque<(String, Arc<Vec<f32>>)>>,
}

#[derive(Deserialize)]
struct Embeddings {
    data: Vec<Embedding>,
}
#[derive(Deserialize)]
struct Embedding {
    index: usize,
    embedding: Vec<f32>,
}

impl Semantic {
    /// `None` when `OPENROUTER_API_KEY` is blank. The key without Qdrant, or
    /// a model or threshold without the key, fails startup.
    pub fn from_env(vectors_configured: bool) -> anyhow::Result<Option<Self>> {
        let read = |name| std::env::var(name).unwrap_or_default().trim().to_owned();
        Self::parse(
            read("OPENROUTER_API_KEY"),
            read("EMBEDDINGS_MODEL"),
            read("EMBEDDINGS_MIN_SCORE"),
            vectors_configured,
        )
    }

    pub fn parse(
        key: String,
        model: String,
        min_score: String,
        vectors_configured: bool,
    ) -> anyhow::Result<Option<Self>> {
        if key.is_empty() {
            ensure!(
                model.is_empty() && min_score.is_empty(),
                "EMBEDDINGS_MODEL and EMBEDDINGS_MIN_SCORE need OPENROUTER_API_KEY"
            );
            return Ok(None);
        }
        ensure!(vectors_configured, "OPENROUTER_API_KEY needs QDRANT_URL: embeddings are stored in Qdrant");
        let model = if model.is_empty() { DEFAULT_MODEL.to_owned() } else { model };
        ensure!(
            model.len() <= 200 && model.bytes().all(|c| c.is_ascii_graphic()),
            "EMBEDDINGS_MODEL must be an OpenRouter model id such as {DEFAULT_MODEL}"
        );
        let min_score = if min_score.is_empty() {
            DEFAULT_MIN_SCORE
        } else {
            min_score
                .parse()
                .ok()
                .filter(|score| (-1.0..=1.0).contains(score))
                .context("EMBEDDINGS_MIN_SCORE must be a similarity between -1 and 1")?
        };
        Ok(Some(Self {
            http: reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build()?,
            endpoint: ENDPOINT.to_owned(),
            key,
            model,
            min_score,
            recent: Mutex::default(),
        }))
    }

    /// One vector per input, in order. Errors name the status only: inputs
    /// are private text and the response may echo them.
    pub async fn embed(&self, inputs: &[String], timeout: Duration) -> anyhow::Result<Vec<Vec<f32>>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        // Route only to providers that do not keep or train on what they receive.
        let body = json!({ "model": self.model, "input": inputs, "provider": { "data_collection": "deny" } });
        let response =
            self.http.post(&self.endpoint).bearer_auth(&self.key).timeout(timeout).json(&body).send().await?;
        let status = response.status();
        ensure!(status.is_success(), "embedding request returned HTTP {status}");
        let mut found = response.json::<Embeddings>().await.ok().context("embedding response had no vectors")?.data;
        ensure!(
            found.len() == inputs.len(),
            "embedding response had {} vectors for {} inputs",
            found.len(),
            inputs.len()
        );
        found.sort_by_key(|e| e.index);
        ensure!(found.iter().enumerate().all(|(i, e)| e.index == i), "embedding response skipped an input");
        Ok(found.into_iter().map(|e| e.embedding).collect())
    }

    async fn embed_query(&self, query: &str) -> anyhow::Result<Arc<Vec<f32>>> {
        let key = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        if let Some(hit) = self.recent.lock().expect("query cache").iter().find(|(q, _)| *q == key) {
            return Ok(hit.1.clone());
        }
        // The page is waiting: give up quickly and let keyword results stand.
        let vector =
            self.embed(std::slice::from_ref(&key), Duration::from_secs(5)).await?.pop().context("no vector")?;
        let vector = Arc::new(vector);
        let mut recent = self.recent.lock().expect("query cache");
        if recent.len() >= CACHED_QUERIES {
            recent.pop_front();
        }
        recent.push_back((key, vector.clone()));
        Ok(vector)
    }
}

/// A bookmark whose passage is close in meaning to the query.
pub struct Match {
    pub bookmark_id: Uuid,
    pub ordinal: i32,
    /// 1 for the closest match, falling towards 0 at the similarity threshold.
    pub strength: f32,
}

/// `owner`'s bookmarks nearest in meaning to `query`, best first, one entry
/// per bookmark. Empty when semantic search is off or a provider fails:
/// search must keep working on keywords alone.
pub async fn nearest(state: &SharedState, owner: Uuid, query: &str) -> Vec<Match> {
    let (Some(vectors), Some(semantic)) = (&state.vectors, &state.semantic) else { return Vec::new() };
    let hits = async {
        let vector = semantic.embed_query(query).await?;
        vectors.search(owner, &vector, NEAREST).await
    };
    let hits = match hits.await {
        Ok(hits) => hits,
        Err(error) => {
            tracing::warn!(%error, "semantic search unavailable; using keywords only");
            return Vec::new();
        }
    };
    let mut seen = HashSet::new();
    let floor = semantic.min_score;
    let top = hits.first().map_or(floor, |hit| hit.score);
    hits.into_iter()
        .filter(|hit| hit.score >= floor)
        .filter_map(|hit| {
            let bookmark_id = hit.payload.get(BOOKMARK_KEY)?.as_str()?.parse().ok()?;
            let ordinal = i32::try_from(hit.payload.get(ORDINAL_KEY)?.as_i64()?).ok()?;
            let strength = if top > floor { ((hit.score - floor) / (top - floor)).clamp(0.05, 1.0) } else { 1.0 };
            seen.insert(bookmark_id).then_some(Match { bookmark_id, ordinal, strength })
        })
        .collect()
}

/// What is embedded for one bookmark.
pub struct Doc<'a> {
    pub title: &'a str,
    pub url: &'a str,
    pub author: &'a str,
    pub description: &'a str,
    pub tags: &'a [String],
    pub context: &'a str,
    pub content: &'a str,
    pub languages: &'a str,
}

/// One passage: `embed` goes to the model, `body` is what a result shows.
#[derive(Debug, PartialEq)]
pub struct Chunk {
    pub embed: String,
    pub body: String,
}

fn head(text: &str, chars: usize) -> &str {
    text.char_indices().nth(chars).map_or(text, |(end, _)| &text[..end])
}

/// Drop Markdown link targets: `[docs](https://…)` reads as `[docs]`, so
/// badge and tracking URLs do not dilute what a passage is about.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        out.push_str(&rest[..=at]);
        let target = &rest[at + 2..];
        match target.find(|c: char| c == ')' || c.is_whitespace()) {
            Some(end) if target[end..].starts_with(')') => rest = &target[end + 1..],
            _ => {
                out.push('(');
                rest = target;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Cut `text` into overlapping windows of about `CHUNK_CHARS`, ending at a
/// paragraph, line, sentence or word when one is near the end of the window.
fn windows(text: &str, limit: usize) -> Vec<&str> {
    let advance = |from: usize, chars: usize| {
        text[from..].char_indices().nth(chars).map_or(text.len(), |(offset, _)| from + offset)
    };
    let mut found = Vec::new();
    let mut start = 0;
    while start < text.len() && found.len() < limit {
        let mut end = advance(start, CHUNK_CHARS);
        if end < text.len() {
            let tail = advance(start, CHUNK_CHARS * 6 / 10);
            if let Some(cut) =
                ["\n\n", "\n", ". ", " "].iter().find_map(|mark| text[tail..end].rfind(mark).map(|at| at + mark.len()))
            {
                end = tail + cut;
            }
        }
        let window = text[start..end].trim();
        if !window.is_empty() {
            found.push(window);
        }
        if end >= text.len() {
            break;
        }
        // Step back so a sentence cut by one window is whole in the next.
        let back = text[..end].char_indices().rev().nth(OVERLAP_CHARS - 1).map_or(0, |(at, _)| at);
        start = if back > start { back } else { end };
    }
    found
}

/// The passages of one bookmark. The first carries everything short about
/// it (title, link, author, tags, notes, description and the start of the
/// text); longer text follows in windows, each embedded with the title.
pub fn chunks(doc: &Doc<'_>) -> Vec<Chunk> {
    let content = clean(doc.content);
    let content = content.trim();
    let opening = head(content, HEAD_CHARS);
    let mut embed = doc.title.to_owned();
    let link = doc.url.trim_start_matches("https://").trim_start_matches("http://");
    for (label, value) in [
        ("", link),
        ("By ", doc.author),
        ("Tags: ", &doc.tags.join(", ")),
        ("Language: ", doc.languages),
        ("Notes: ", doc.context),
        ("", doc.description),
        ("", opening),
    ] {
        if !value.trim().is_empty() {
            embed.push('\n');
            embed.push_str(label);
            embed.push_str(value.trim());
        }
    }
    let body: Vec<&str> =
        [doc.context, doc.description, opening].into_iter().map(str::trim).filter(|part| !part.is_empty()).collect();
    let body = if body.is_empty() { doc.title.to_owned() } else { body.join("\n") };
    let mut found = vec![Chunk { embed: head(&embed, MAX_INPUT_CHARS).to_owned(), body }];
    if opening.len() < content.len() {
        for window in windows(content, MAX_CHUNKS - 1) {
            let embed = format!("{}\n\n{window}", doc.title);
            found.push(Chunk { embed: head(&embed, MAX_INPUT_CHARS).to_owned(), body: window.to_owned() });
        }
    }
    found
}

/// The same id every time a passage is indexed, so a retry or a second
/// worker overwrites points instead of leaving strays behind.
fn point_id(bookmark: Uuid, ordinal: usize) -> Uuid {
    let digest =
        Sha256::new().chain_update(bookmark.as_bytes()).chain_update((ordinal as u64).to_be_bytes()).finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

fn bookmark_condition(bookmark: Uuid) -> serde_json::Value {
    json!({ "key": BOOKMARK_KEY, "match": { "value": bookmark.to_string() } })
}

/// Run once at startup, after `ensure_collection`: removing one bookmark's
/// passages filters on its id, which needs an index as the collection grows.
pub async fn prepare(vectors: &Vectors) -> anyhow::Result<()> {
    vectors.index_keyword(BOOKMARK_KEY).await
}

struct Claimed {
    bookmark_id: Uuid,
    user_id: Uuid,
    version: i64,
}

struct Saved {
    bookmark_id: Uuid,
    source: String,
    title: String,
    url: String,
    author: String,
    description: String,
    tags: Vec<String>,
    context: String,
    content: String,
    languages: String,
}

/// Index one batch of queued bookmarks. `Ok(false)` means nothing was due.
/// Safe to repeat and to run from several workers: rows are leased, point
/// ids are deterministic and a queue row is only removed at the version
/// that was read.
pub async fn step(state: &SharedState) -> anyhow::Result<bool> {
    let (Some(vectors), Some(semantic)) = (&state.vectors, &state.semantic) else { return Ok(false) };
    let claimed = sqlx::query_as!(
        Claimed,
        "UPDATE search_queue SET due_at = now() + interval '10 minutes', attempts = attempts + 1
         WHERE bookmark_id IN (
             SELECT bookmark_id FROM search_queue WHERE due_at <= now()
             ORDER BY queued_at DESC LIMIT $1 FOR UPDATE SKIP LOCKED)
         RETURNING bookmark_id, user_id, version",
        BATCH_BOOKMARKS
    )
    .fetch_all(&state.pool)
    .await?;
    if claimed.is_empty() {
        return Ok(false);
    }
    let ids: Vec<Uuid> = claimed.iter().map(|c| c.bookmark_id).collect();
    let outcome = index(state, vectors, semantic, &claimed, &ids).await;
    if outcome.is_err() {
        // Wait longer after each failure (1, 4, 16 minutes… up to six hours). A
        // change to the bookmark resets the wait through the queue trigger.
        sqlx::query!(
            "UPDATE search_queue q SET due_at = now() + least(interval '1 minute' * power(4, least(q.attempts, 8) - 1), interval '6 hours')
             FROM unnest($1::uuid[], $2::bigint[]) AS c(bookmark_id, version)
             WHERE (q.bookmark_id, q.version) = (c.bookmark_id, c.version)",
            &ids,
            &claimed.iter().map(|c| c.version).collect::<Vec<_>>()
        )
        .execute(&state.pool)
        .await?;
    }
    outcome.map(|()| true)
}

async fn index(
    state: &SharedState,
    vectors: &Vectors,
    semantic: &Semantic,
    claimed: &[Claimed],
    ids: &[Uuid],
) -> anyhow::Result<()> {
    // Video links stay on the website: they are never sent to the embedding
    // model, so they are treated like removed bookmarks here.
    let saved = sqlx::query_as!(
        Saved,
        r#"SELECT i.bookmark_id, i.source, i.title, i.url, i.author, i.description, i.tags, i.context,
             left(i.content, $2) AS "content!",
             COALESCE((SELECT string_agg(DISTINCT o.language, ', ') FROM save_origins o
                 WHERE (o.user_id, o.url) = (i.user_id, i.url)), '') AS "languages!"
           FROM saved_items i WHERE i.bookmark_id = ANY($1) AND i.url !~* $3"#,
        ids,
        CONTENT_CHARS,
        crate::library::YOUTUBE_URL
    )
    .fetch_all(&state.pool)
    .await?;
    let passages: Vec<(&Saved, Vec<Chunk>)> = saved
        .iter()
        .map(|item| {
            // Embed the words a reader sees, not Markdown markup.
            let readable;
            let content = if crate::library::is_markdown(&item.source) {
                readable = crate::library::markdown_view::plain(&item.content);
                &readable
            } else {
                &item.content
            };
            let doc = Doc {
                title: &item.title,
                url: &item.url,
                author: &item.author,
                description: &item.description,
                tags: &item.tags,
                context: &item.context,
                content,
                languages: &item.languages,
            };
            (item, chunks(&doc))
        })
        .collect();
    let inputs: Vec<String> = passages.iter().flat_map(|(_, chunks)| chunks.iter().map(|c| c.embed.clone())).collect();
    let mut embedded = Vec::with_capacity(inputs.len());
    for batch in inputs.chunks(BATCH_INPUTS) {
        embedded.extend(semantic.embed(batch, Duration::from_secs(60)).await?);
    }
    let mut embedded = embedded.into_iter();
    for claim in claimed {
        let found = passages.iter().find(|(item, _)| item.bookmark_id == claim.bookmark_id);
        // Old passages go first, so a bookmark that became shorter keeps no stale ones.
        vectors.delete_where(claim.user_id, vec![bookmark_condition(claim.bookmark_id)]).await?;
        let mut point_ids = Vec::new();
        let mut bodies = Vec::new();
        if let Some((_, chunks)) = found {
            let mut points = Vec::with_capacity(chunks.len());
            for (ordinal, chunk) in chunks.iter().enumerate() {
                let id = point_id(claim.bookmark_id, ordinal);
                let mut payload = Map::new();
                payload.insert(BOOKMARK_KEY.into(), json!(claim.bookmark_id.to_string()));
                payload.insert(ORDINAL_KEY.into(), json!(ordinal));
                points.push(Point { id, vector: embedded.next().context("missing embedding")?, payload });
                point_ids.push(id);
                bodies.push(chunk.body.clone());
            }
            vectors.upsert(claim.user_id, points).await?;
        }
        let mut tx = state.pool.begin().await?;
        sqlx::query!("DELETE FROM saved_passages WHERE bookmark_id = $1", claim.bookmark_id).execute(&mut *tx).await?;
        // The bookmark can be deleted while it is being embedded; its queue
        // row then has a newer version and the next pass removes the points.
        sqlx::query!(
            "INSERT INTO saved_passages(id, user_id, bookmark_id, ordinal, body)
             SELECT p.id, i.user_id, i.bookmark_id, (p.ordinal - 1)::int, p.body
             FROM unnest($2::uuid[], $3::text[]) WITH ORDINALITY AS p(id, body, ordinal)
             JOIN saved_items i ON i.bookmark_id = $1",
            claim.bookmark_id,
            &point_ids,
            &bodies
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM search_queue WHERE bookmark_id = $1 AND version = $2",
            claim.bookmark_id,
            claim.version
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(())
}

/// The indexing loop of the worker role. Idle polling is one indexed query.
pub async fn run(state: SharedState) {
    if state.vectors.is_none() || state.semantic.is_none() {
        return;
    }
    loop {
        let pause = match step(&state).await {
            Ok(true) => Duration::from_millis(100),
            Ok(false) => Duration::from_secs(5),
            Err(error) => {
                tracing::error!(%error, "bookmark indexing failed; will retry");
                Duration::from_secs(30)
            }
        };
        tokio::time::sleep(pause).await;
    }
}

#[cfg(test)]
mod tests;
