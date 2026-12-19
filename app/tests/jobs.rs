//! Background jobs end to end: a verified signup enqueues the welcome email in
//! the same transaction as the account, and the worker delivers it, retrying a
//! failed delivery, without ever sending it twice.
mod common;

use savedtrail as app;

#[cfg(feature = "auth")]
use app::views::SITE_NAME;
#[cfg(feature = "auth")]
use app_core::Config;
#[cfg(feature = "auth")]
use app_core::jobs::{self, Role};
#[cfg(feature = "auth")]
use axum::http::header;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
#[cfg(feature = "auth")]
use std::time::Duration;
use tower::ServiceExt;

#[cfg(feature = "auth")]
fn app(pool: sqlx::PgPool) -> (app::SharedState, axum::Router) {
    common::mail_app(app::build(
        Config {
            bind_addr: "127.0.0.1:0".into(),
            site_url: "http://test.local".into(),
            database_url: String::new(),
            session_ttl_days: 30,
        },
        pool,
    ))
}

#[cfg(feature = "auth")]
async fn post(app: &axum::Router, path: &str, body: &str, cookie: &str) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::post(path)
                .header(header::ORIGIN, "http://test.local")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::COOKIE, cookie)
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[cfg(feature = "auth")]
async fn count(pool: &sqlx::PgPool, state: &str) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM jobs WHERE state = $1"#, state)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[cfg(feature = "auth")]
#[sqlx::test(migrations = "../migrations")]
async fn verified_signup_queues_one_welcome_email_and_the_worker_delivers_it(pool: sqlx::PgPool) {
    let (state, app) = app(pool.clone());
    let email = "welcome@example.com";
    let response = post(&app, "/sign-up", &format!("email={email}&password=correct-horse"), "").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap().to_string();
    // Pending signup: no account, no job yet.
    assert_eq!(count(&pool, "queued").await, 0);
    assert_eq!(common::complete(&app, &cookie, email).await.status(), StatusCode::SEE_OTHER);
    let queued = sqlx::query!("SELECT kind, dedupe_key, attempts FROM jobs").fetch_all(&pool).await.unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].kind, "send_welcome_email");
    let user_id = sqlx::query_scalar!("SELECT id FROM users WHERE email = $1", email).fetch_one(&pool).await.unwrap();
    assert_eq!(queued[0].dedupe_key.as_deref(), Some(user_id.to_string().as_str()));
    assert_eq!(common::mails(&app, email).await.len(), 1, "only the verification code was sent so far");

    // The first delivery attempt fails; the worker retries and the user gets exactly one greeting.
    common::fail_next_mail(&app).await;
    let (shutdown, rx) = tokio::sync::watch::channel(false);
    let config = jobs::Config {
        role: Role::Both,
        concurrency: 1,
        poll: Duration::from_millis(50),
        shutdown: Duration::from_secs(5),
        lease: Duration::from_secs(60),
    };
    let worker = jobs::Worker::new(pool.clone(), state.clone(), app::jobs::registry(), config);
    let handle = tokio::spawn(worker.run(rx));
    tokio::time::timeout(Duration::from_secs(15), async {
        while count(&pool, "done").await != 1 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("welcome email job completes");
    shutdown.send(true).unwrap();
    handle.await.unwrap();

    let row = sqlx::query!("SELECT attempts, last_error FROM jobs").fetch_one(&pool).await.unwrap();
    assert_eq!(row.attempts, 2, "one failed delivery, one successful");
    assert!(row.last_error.is_none());
    let mails = common::mails(&app, email).await;
    assert_eq!(mails.len(), 2);
    assert_eq!(mails[0].0, format!("Verify your {SITE_NAME} email"));
    assert!(mails[0].1.starts_with(&format!("Your {SITE_NAME} verification code is:")));
    assert_eq!(mails[1].0, format!("Welcome to {SITE_NAME}"));
    assert!(mails[1].1.starts_with(&format!("Welcome to {SITE_NAME}!")));
    assert!(mails[1].1.contains("http://test.local/sign-in"));
    assert!(!mails[1].1.contains("code is"));
}

#[cfg(feature = "auth")]
#[sqlx::test(migrations = "../migrations")]
async fn jobs_without_mail_configuration_complete_as_no_ops(pool: sqlx::PgPool) {
    let (state, _app) = app::build(
        Config {
            bind_addr: "127.0.0.1:0".into(),
            site_url: "http://test.local".into(),
            database_url: String::new(),
            session_ttl_days: 30,
        },
        pool.clone(),
    );
    let user = app_auth::users::sign_up(&pool, "quiet@example.com", "correct-horse".into()).await.unwrap();
    jobs::enqueue(&pool, &app::jobs::SendWelcomeEmail { user_id: user.id }, jobs::Enqueue::default())
        .await
        .unwrap()
        .unwrap();
    let (shutdown, rx) = tokio::sync::watch::channel(false);
    let config = jobs::Config {
        role: Role::Both,
        concurrency: 1,
        poll: Duration::from_millis(50),
        shutdown: Duration::from_secs(5),
        lease: Duration::from_secs(60),
    };
    let handle = tokio::spawn(jobs::Worker::new(pool.clone(), state, app::jobs::registry(), config).run(rx));
    tokio::time::timeout(Duration::from_secs(10), async {
        while count(&pool, "done").await != 1 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    shutdown.send(true).unwrap();
    handle.await.unwrap();
}

#[tokio::test]
async fn the_worker_role_serves_only_the_health_check() {
    let app = app::worker_router();
    let health = app.clone().oneshot(Request::get("/healthz").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    assert!(health.headers().contains_key("x-deployment-revision"));
    let home = app.oneshot(Request::get("/").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(home.status(), StatusCode::NOT_FOUND);
}

#[cfg(feature = "auth")]
#[sqlx::test(migrations = "../migrations")]
async fn x_links_are_durable_before_the_worker_fetches_public_content(pool: sqlx::PgPool) {
    use axum::{Json, Router, routing::get};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let hits = Arc::new(AtomicUsize::new(0));
    let calls = hits.clone();
    let service = Router::new()
        .route("/status/42", get(move |headers: axum::http::HeaderMap| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            async move {
                assert!(headers.get(header::COOKIE).is_none() && headers.get(header::AUTHORIZATION).is_none());
                if n == 0 {
                    return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::Value::Null));
                }
                let tweet = serde_json::json!({
                    "id":"42","text":format!("{} finalword https://x.com/i/article/123", "🌍".repeat(10_001)),
                    "article": if n>1 {serde_json::json!({"title":"History","content":{"blocks":[{"text":"Backfilled"}]}})} else {serde_json::Value::Null},
                    "author":{"screen_name":"ann"}, "created_timestamp":1640995200,
                    "media":{"photos":[{"url":"https://pbs.twimg.com/media/example.jpg","altText":"blue heron"}]}
                });
                (StatusCode::OK, Json(serde_json::json!({"code":200,"tweet":tweet})))
            }
        }))
        .route("/status/43",get(||async { StatusCode::NOT_FOUND }))
        .route("/status/44",get(||async {
            Json(serde_json::json!({"code":200,"tweet":{
                "id":"44","text":"Short",
                "article":{"title":"Field notes","content":{"blocks":[{"text":"Kingfisher habitat"}]}},
                "media":{"photos":[{"url":"https://pbs.twimg.com/media/old.jpg","altText":"A much longer description"}]}
            }}))
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let (mut state, router) = app(pool.clone());
    drop(router);
    Arc::get_mut(&mut state).unwrap().x_posts = app::x_posts::Client::new(&endpoint).unwrap();
    let router = app::routes::router(state.clone());
    let owner = app_auth::users::sign_up(&pool, "owner@example.com", "correct-horse".into()).await.unwrap();
    let token = app_auth::sessions::create(&pool, owner.id, time::Duration::days(1)).await.unwrap();
    let cookie = format!("session={token}");
    let path = "/library/capture/x";
    let link = "url=https://x.com/ann/status/42&post_id=42";
    for bad in [
        "url=https://x.com/ann/status/42&post_id=43",
        "url=https://evil.com/ann/status/42&post_id=42",
        "url=https://x.com/ann/status/42&post_id=42&saved_at=2999-01-01T00:00:00Z",
    ] {
        assert_eq!(post(&router, path, bad, &cookie).await.status(), StatusCode::BAD_REQUEST);
    }
    assert_ne!(post(&router, path, link, "").await.status(), StatusCode::OK);
    assert_eq!(count(&pool, "queued").await, 0);
    for body in [
        link,
        "url=https://x.com/i/web/status/42&post_id=42&saved_at=2023-01-01T00:00:00Z",
        "url=https://x.com/ann/status/42&post_id=42&edit_title=Personal&edit_context=My+notes",
        "url=https://x.com/ann/status/43&post_id=43",
    ] {
        assert_eq!(post(&router, path, body, &cookie).await.status(), StatusCode::OK);
    }
    assert_eq!(count(&pool, "queued").await, 2);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    let links =
        sqlx::query!("SELECT url,content FROM saved_items WHERE user_id=$1", owner.id).fetch_all(&pool).await.unwrap();
    assert_eq!(links.len(), 2);
    assert!(links.iter().all(|l| l.content.is_empty() && l.url.starts_with("https://x.com/ann/")));

    let page_text = async |url: &str| {
        let response = router
            .clone()
            .oneshot(Request::get(url).header(header::COOKIE, &cookie).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        String::from_utf8(axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap().to_vec()).unwrap()
    };
    let pending = page_text("/library").await;
    assert!(!pending.contains("x.com/ann/status/"));
    assert!(pending.contains("<sup>0</sup>"));
    assert!(!page_text("/integrations").await.contains("Connected via Chrome"));

    let legacy = "url=https://x.com/ann/status/44&title=Original&content=Previously+saved+full+text";
    assert_eq!(post(&router, "/library/capture/content", legacy, &cookie).await.status(), StatusCode::OK);
    let imported = "url=https://x.com/ann/status/44&post_id=44";
    assert_eq!(post(&router, path, imported, &cookie).await.status(), StatusCode::OK);
    assert_eq!(count(&pool, "queued").await, 3);

    let (shutdown, rx) = tokio::sync::watch::channel(false);
    let config = jobs::Config {
        role: Role::Both,
        concurrency: 2,
        poll: Duration::from_millis(40),
        shutdown: Duration::from_secs(5),
        lease: Duration::from_secs(60),
    };
    let handle = tokio::spawn(jobs::Worker::new(pool.clone(), state, app::jobs::registry(), config).run(rx));
    tokio::time::timeout(Duration::from_secs(15), async {
        while count(&pool, "done").await != 3 {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    let bookmark = sqlx::query_scalar!(
        "SELECT bookmark_id FROM saved_items WHERE user_id=$1 AND url=$2",
        owner.id,
        "https://x.com/ann/status/42"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let reader = format!("/library/items/{bookmark}");
    let refresh = format!("{reader}/article");
    let other = app_auth::users::sign_up(&pool, "other@example.com", "correct-horse".into()).await.unwrap();
    let other_token = app_auth::sessions::create(&pool, other.id, time::Duration::days(1)).await.unwrap();
    let other_cookie = format!("session={other_token}");
    assert_eq!(post(&router, &refresh, "", &other_cookie).await.status(), StatusCode::NOT_FOUND);
    for (index, session) in [(0, &other_cookie), (99, &cookie)] {
        let photo = router
            .clone()
            .oneshot(
                Request::get(format!("{reader}/photos/{index}"))
                    .header(header::COOKIE, session)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(photo.status(), StatusCode::NOT_FOUND);
    }
    assert!(page_text(&reader).await.contains("Fetch X article"));
    assert_eq!(post(&router, &refresh, "", &cookie).await.status(), StatusCode::SEE_OTHER);
    tokio::time::timeout(Duration::from_secs(10), async {
        while count(&pool, "done").await != 4 {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    shutdown.send(true).unwrap();
    handle.await.unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    assert!(page_text(&reader).await.contains("Backfilled"));
    assert_eq!(post(&router, &refresh, "", &cookie).await.status(), StatusCode::NOT_FOUND);
    let ready = page_text("/library").await;
    assert!(ready.contains("<sup>2</sup>") && !ready.contains("x.com/ann/status/43"));
    assert!(page_text("/integrations").await.contains("Connected via Chrome"));
    assert!(page_text("/library?q=Kingfisher").await.contains("x.com/ann/status/44"));
    let item = sqlx::query!(
        "SELECT title,context,saved_at,published_at,author,content FROM saved_items WHERE user_id=$1 AND url='https://x.com/ann/status/42'",
        owner.id
    ).fetch_one(&pool).await.unwrap();
    assert_eq!((item.title.as_str(), item.context.as_str()), ("Personal", "My notes"));
    assert_eq!(item.author, "ann");
    assert_eq!(item.saved_at.year(), 2023);
    assert_eq!(item.published_at.unwrap().year(), 2022);
    assert!(item.content.contains("finalword") && item.content.contains("blue heron"));
    for row in sqlx::query!("SELECT url,bookmark_id FROM saved_items WHERE user_id=$1", owner.id)
        .fetch_all(&pool)
        .await
        .unwrap()
    {
        let path = format!("/library/items/{}", row.bookmark_id);
        let page = router
            .clone()
            .oneshot(Request::get(path).header(header::COOKIE, &cookie).body(Body::empty()).unwrap())
            .await
            .unwrap();
        if row.url.ends_with("/43") {
            assert_eq!(page.status(), StatusCode::NOT_FOUND);
            continue;
        }
        assert_eq!(page.status(), StatusCode::OK);
        let html =
            String::from_utf8(axum::body::to_bytes(page.into_body(), 1024 * 1024).await.unwrap().to_vec()).unwrap();
        match row.url.rsplit('/').next().unwrap() {
            "42" => assert!(
                html.contains(&format!("/library/items/{}/photos/0", row.bookmark_id))
                    && !html.contains("https://pbs.twimg.com")
                    && html.contains("finalword")
            ),
            "44" => {
                assert!(html.contains("Field notes") && html.contains("Kingfisher habitat"));
                assert!(html.contains("Previously saved full text\n\nImage description: A much longer description"))
            }
            _ => panic!("unexpected bookmark"),
        }
    }
    assert_eq!(post(&router, path, link, &cookie).await.status(), StatusCode::OK);
    assert_eq!(count(&pool, "queued").await, 0);
    assert_eq!(
        post(&router, path, "url=https://x.com/ann/status/43&post_id=43", &cookie).await.status(),
        StatusCode::OK
    );
    assert_eq!(count(&pool, "queued").await, 1);
}
