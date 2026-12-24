//! Indexing and search by meaning against in-process doubles of Qdrant
//! (`vectors::tests`) and the embedding endpoint. Nothing leaves the process.
use super::*;
use crate::library::{self, Search};
use crate::vectors::{Config, tests::Fixture};
use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
use serde_json::Value;

/// Texts about the same subject get the same direction, whatever their words.
const SUBJECTS: [&[&str]; 3] = [
    &["homelab", "proxmox", "rack", "hypervisor"],
    &["sourdough", "bread", "baking"],
    &["deploy", "hosting", "vercel", "coolify"],
];

#[derive(Default)]
struct Model {
    inputs: Vec<String>,
    fail: bool,
}

async fn model(State(state): State<Arc<Mutex<Model>>>, Json(body): Json<Value>) -> Result<Json<Value>, StatusCode> {
    let mut model = state.lock().unwrap();
    if model.fail {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    assert_eq!(body["model"], DEFAULT_MODEL);
    assert_eq!(body["provider"]["data_collection"], "deny");
    let mut data = Vec::new();
    for (index, input) in body["input"].as_array().unwrap().iter().enumerate() {
        let text = input.as_str().unwrap().to_lowercase();
        model.inputs.push(text.clone());
        let mut vector = [0.0f32; 4];
        for (axis, words) in SUBJECTS.iter().enumerate() {
            if words.iter().any(|word| text.contains(word)) {
                vector[axis] = 1.0;
            }
        }
        if vector == [0.0; 4] {
            vector[3] = 1.0;
        }
        let length = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
        data.push(json!({ "index": index, "embedding": vector.map(|v| v / length) }));
    }
    // Providers may answer out of order.
    data.reverse();
    Ok(Json(json!({ "data": data })))
}

struct World {
    state: SharedState,
    qdrant: Fixture,
    model: Arc<Mutex<Model>>,
    _server: tokio::task::JoinHandle<()>,
}

async fn world(pool: &sqlx::PgPool) -> World {
    let cfg = Config::parse(
        "http://unused".into(),
        crate::vectors::tests::API_KEY.into(),
        "notes".into(),
        "4".into(),
        "".into(),
    );
    let qdrant = Fixture::new(cfg.unwrap().unwrap()).await;
    qdrant.client.ensure_collection().await.unwrap();
    prepare(&qdrant.client).await.unwrap();
    let model_state = Arc::new(Mutex::new(Model::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut semantic = Semantic::parse("fixture-key".into(), String::new(), String::new(), true).unwrap().unwrap();
    semantic.endpoint = format!("http://{}/embeddings", listener.local_addr().unwrap());
    let router = Router::new().route("/embeddings", post(model)).with_state(model_state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let cfg = app_core::Config {
        site_url: "http://test.local".into(),
        bind_addr: "127.0.0.1:0".into(),
        database_url: String::new(),
        session_ttl_days: 30,
    };
    let (mut state, router) = crate::build_configured(
        cfg,
        pool.clone(),
        #[cfg(feature = "posthog")]
        None,
        #[cfg(feature = "sentry")]
        None,
        #[cfg(feature = "stripe")]
        None,
        #[cfg(feature = "storage")]
        crate::scratch_storage(),
        Some(qdrant.client.clone()),
    );
    drop(router);
    Arc::get_mut(&mut state).unwrap().semantic = Some(semantic);
    World { state, qdrant, model: model_state, _server: server }
}

async fn owner(pool: &sqlx::PgPool, email: &str) -> Uuid {
    let user = Uuid::now_v7();
    sqlx::query!("INSERT INTO users(id,email,password_hash) VALUES ($1,$2,'unused')", user, email)
        .execute(pool)
        .await
        .unwrap();
    user
}

async fn save(pool: &sqlx::PgPool, user: Uuid, url: &str, title: &str, content: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO saved_items(user_id,url,title,source,content) VALUES ($1,$2,$3,'Manual',$4) RETURNING bookmark_id",
        user,
        url,
        title,
        content
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn drain(world: &World) {
    while step(&world.state).await.unwrap() {}
}

async fn titles(world: &World, user: Uuid, q: &str) -> Vec<String> {
    let query = Search { q: q.into(), ..Default::default() };
    library::search(&world.state, user, &query, 30)
        .await
        .ok()
        .unwrap()
        .items
        .into_iter()
        .map(|item| item.title)
        .collect()
}

#[test]
fn configuration_needs_a_key_and_a_vector_store() {
    let parse =
        |key: &str, model: &str, score: &str, qdrant| Semantic::parse(key.into(), model.into(), score.into(), qdrant);
    assert!(parse("", "", "", true).unwrap().is_none());
    assert!(parse("", "", "", false).unwrap().is_none());
    let semantic = parse("key", "", "", true).unwrap().unwrap();
    assert_eq!(
        (semantic.model.as_str(), semantic.min_score, semantic.endpoint.as_str()),
        (DEFAULT_MODEL, 0.3, ENDPOINT)
    );
    let semantic = parse("key", "qwen/qwen3-embedding-8b", "0.45", true).unwrap().unwrap();
    assert_eq!((semantic.model.as_str(), semantic.min_score), ("qwen/qwen3-embedding-8b", 0.45));
    for (key, model, score, qdrant) in [
        ("key", "", "", false),       // nowhere to store vectors
        ("", "some/model", "", true), // a model without a key
        ("", "", "0.4", true),
        ("key", "two words", "", true),
        ("key", "", "high", true),
        ("key", "", "1.5", true),
    ] {
        assert!(parse(key, model, score, qdrant).is_err(), "{key:?} {model:?} {score:?} {qdrant}");
    }
}

#[test]
fn bookmarks_are_cut_into_bounded_overlapping_passages() {
    let tags = ["infra".to_owned(), "weekend".to_owned()];
    let mut doc = Doc {
        title: "Rack notes",
        url: "https://example.com/rack",
        author: "Ada",
        description: "What I run at home",
        tags: &tags,
        context: "From Maya",
        content: "Short body with a [link](https://tracker.example/badge.svg?x=1) inside.",
        languages: "Rust",
    };
    let short = chunks(&doc);
    assert_eq!(short.len(), 1);
    assert_eq!(
        short[0].embed,
        "Rack notes\nexample.com/rack\nBy Ada\nTags: infra, weekend\nLanguage: Rust\nNotes: From Maya\nWhat I run at home\nShort body with a [link] inside."
    );
    assert_eq!(short[0].body, "From Maya\nWhat I run at home\nShort body with a [link] inside.");
    // Nothing but a title still gets one passage, shown as the title.
    let bare = Doc { author: "", description: "", tags: &[], context: "", content: "", languages: "", ..doc };
    assert_eq!(chunks(&bare), [Chunk { embed: "Rack notes\nexample.com/rack".into(), body: "Rack notes".into() }]);

    let long: String = (0..400).map(|n| format!("Sentence number {n} talks about ünïcode cabling. ")).collect();
    doc.content = &long;
    let passages = chunks(&doc);
    assert!(passages.len() > 10 && passages.len() <= MAX_CHUNKS, "{}", passages.len());
    for pair in passages[1..].windows(2) {
        assert!(pair[0].embed.starts_with("Rack notes\n\n") && pair[0].body.chars().count() <= CHUNK_CHARS);
        assert!(pair[0].body.ends_with('.'), "windows end at a sentence: {:?}", pair[0].body);
        // The end of one window opens the next.
        let tail: String = pair[0].body.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
        assert!(pair[1].body.contains(&tail), "{tail:?} missing from the next window");
    }
    assert!(long.contains(passages[1].body.as_str()));
    let endless = "x".repeat(200_000);
    doc.content = &endless;
    assert_eq!(chunks(&doc).len(), MAX_CHUNKS);
    assert_ne!(point_id(Uuid::nil(), 0), point_id(Uuid::nil(), 1));
    assert_eq!(point_id(Uuid::max(), 3), point_id(Uuid::max(), 3));
}

#[sqlx::test(migrations = "../migrations")]
async fn bookmarks_are_found_by_meaning_only_by_their_owner(pool: sqlx::PgPool) {
    let world = world(&pool).await;
    let (ada, bob) = (owner(&pool, "ada@example.com").await, owner(&pool, "bob@example.com").await);
    let rack =
        save(&pool, ada, "https://example.com/tower", "Weekend project", "I put a hypervisor on the old tower.").await;
    save(&pool, ada, "https://example.com/loaf", "Starter care", "Feed the sourdough twice a day.").await;
    save(&pool, ada, "https://www.youtube.com/watch?v=abc", "Homelab tour video", "").await;
    save(&pool, bob, "https://example.com/bob", "Bob's cluster", "Proxmox on three nodes.").await;
    drain(&world).await;

    // Every bookmark except the video was embedded once and its text stayed in Postgres.
    assert_eq!(world.qdrant.ids().len(), 3);
    assert!(world.model.lock().unwrap().inputs.iter().all(|input| !input.contains("tour video")));
    let stored = sqlx::query!("SELECT id, user_id, ordinal, body FROM saved_passages WHERE bookmark_id=$1", rack)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!((stored[0].user_id, stored[0].ordinal), (ada, 0));
    assert_eq!(stored[0].body, "I put a hypervisor on the old tower.");
    assert_eq!(stored[0].id, point_id(rack, 0));
    assert_eq!(sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM search_queue"#).fetch_one(&pool).await.unwrap(), 0);

    // "homelab" appears in neither of Ada's indexed bookmarks: only the meaning matches.
    // The video is found by its title on the website and hidden from connected apps.
    assert_eq!(titles(&world, ada, "homelab ideas").await, ["Weekend project", "Homelab tour video"]);
    let query = Search { q: "homelab ideas".into(), ..Default::default() };
    let found = library::search(&world.state, ada, &query, 30).await.ok().unwrap().items;
    assert_eq!(found[0].passage, "I put a hypervisor on the old tower.");
    assert_eq!(found[1].passage, "");
    #[cfg(feature = "api")]
    {
        let app = library::search_for_app(&world.state, ada, &query, 30).await.ok().unwrap().items;
        assert_eq!(app.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["Weekend project"]);
    }
    assert_eq!(titles(&world, bob, "homelab ideas").await, ["Bob's cluster"]);
    assert_eq!(titles(&world, ada, "baking").await, ["Starter care"]);
    // The query vector is reused when the same search is paged.
    let asked = world.model.lock().unwrap().inputs.iter().filter(|input| *input == "homelab ideas").count();
    assert_eq!(asked, 1);

    // Edits are embedded again; a bookmark that changed subject stops matching the old one.
    sqlx::query!("UPDATE saved_items SET content='Now about baking bread.' WHERE bookmark_id=$1", rack)
        .execute(&pool)
        .await
        .unwrap();
    // Changes that search does not read do not queue anything.
    sqlx::query!("UPDATE saved_items SET saved_at=saved_at - interval '1 day' WHERE user_id=$1", bob)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM search_queue"#).fetch_one(&pool).await.unwrap(), 1);
    drain(&world).await;
    assert_eq!(titles(&world, ada, "homelab ideas").await, ["Homelab tour video"]);
    assert_eq!(titles(&world, ada, "baking").await, ["Weekend project", "Starter care"]);

    // Deleting a bookmark removes its vectors and passages.
    sqlx::query!("DELETE FROM saved_items WHERE bookmark_id=$1", rack).execute(&pool).await.unwrap();
    drain(&world).await;
    assert_eq!(world.qdrant.ids().len(), 2);
    assert!(!world.qdrant.ids().contains(&point_id(rack, 0)));
    assert_eq!(titles(&world, ada, "baking").await, ["Starter care"]);
}

#[sqlx::test(migrations = "../migrations")]
async fn provider_failures_fall_back_to_keywords_and_retry_later(pool: sqlx::PgPool) {
    let world = world(&pool).await;
    let ada = owner(&pool, "ada@example.com").await;
    let loaf = save(&pool, ada, "https://example.com/loaf", "Starter care", "Feed the sourdough twice a day.").await;
    world.model.lock().unwrap().fail = true;
    assert!(step(&world.state).await.is_err());
    // The row waits for its backoff instead of being retried in a loop.
    assert!(!step(&world.state).await.unwrap());
    let waiting = sqlx::query!(
        r#"SELECT attempts, due_at > now() + interval '30 seconds' AS "later!" FROM search_queue WHERE bookmark_id=$1"#,
        loaf
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((waiting.attempts, waiting.later), (1, true));
    assert!(world.qdrant.ids().is_empty());
    // Search keeps working on the words themselves.
    assert_eq!(titles(&world, ada, "sourdough").await, ["Starter care"]);
    assert!(titles(&world, ada, "baking").await.is_empty());

    // A change to the bookmark makes it due at once; the provider is back.
    world.model.lock().unwrap().fail = false;
    sqlx::query!("UPDATE saved_items SET context='for the weekend' WHERE bookmark_id=$1", loaf)
        .execute(&pool)
        .await
        .unwrap();
    drain(&world).await;
    assert_eq!(titles(&world, ada, "baking").await, ["Starter care"]);

    // A long page becomes several passages; the nearest one explains the match.
    let filler = "Unrelated filler about gardening tools and weather. ".repeat(60);
    let page = format!("{filler}\n\nThe hosting part: we deploy on a small box.\n\n{filler}");
    let long = save(&pool, ada, "https://example.com/long", "Field notes", &page).await;
    drain(&world).await;
    let passages = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM saved_passages WHERE bookmark_id=$1"#, long)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(passages > 3, "{passages}");
    let query = Search { q: "vercel".into(), ..Default::default() };
    let found = library::search(&world.state, ada, &query, 30).await.ok().unwrap().items;
    assert_eq!(found.len(), 1);
    assert!(found[0].passage.contains("we deploy on a small box"), "{}", found[0].passage);
    // Shortening the page drops the passages it no longer has.
    sqlx::query!("UPDATE saved_items SET content='Short now.' WHERE bookmark_id=$1", long)
        .execute(&pool)
        .await
        .unwrap();
    drain(&world).await;
    assert_eq!(world.qdrant.ids().len(), 2);
}
