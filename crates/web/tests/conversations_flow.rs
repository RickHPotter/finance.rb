use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use sqlx::PgPool;
use std::collections::HashMap;
use std::path::Path;
use tower::ServiceExt;
use uuid::Uuid;

fn load_env_into(vars: &mut HashMap<String, String>, path: &Path) {
    if let Ok(iter) = dotenvy::from_path_iter(path) {
        for item in iter.flatten() {
            vars.insert(item.0, item.1);
        }
    }
}

fn test_config() -> AppConfig {
    let mut vars: HashMap<String, String> = HashMap::new();
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    load_env_into(&mut vars, &workspace_root.join(".env"));
    load_env_into(&mut vars, &workspace_root.join(".env.test"));
    load_env_into(&mut vars, Path::new(".env"));
    load_env_into(&mut vars, Path::new(".env.test"));

    for key in [
        "POSTGRES_HOST",
        "POSTGRES_PORT",
        "POSTGRES_DATABASE",
        "POSTGRES_USERNAME",
        "POSTGRES_PASSWORD",
        "DATABASE_URL",
    ] {
        if let Ok(val) = std::env::var(key) {
            vars.insert(key.to_owned(), val);
        }
    }

    vars.insert("APP_ENV".to_owned(), "test".to_owned());
    vars.insert(
        "JWT_SECRET".to_owned(),
        "conversations-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct ChatUser {
    user_id: i64,
    email: String,
    derived_context_id: i64,
    token: String,
}

async fn seed_chat_user(pool: &PgPool, secret: &str, name: &str) -> ChatUser {
    let tag = Uuid::new_v4();
    let email = format!("{name}-{tag}@example.com");

    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(&email)
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_profiles (user_id, display_name, first_name, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, $2, $2, 'en', 'UTC', 'not_specified', NOW(), NOW())",
    )
    .bind(user_id)
    .bind(name)
    .execute(pool)
    .await
    .unwrap();

    let main_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let derived_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, scenario_key, created_at, updated_at) \
         VALUES ($1, 'Scenario', false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(
        secret,
        user_id,
        Some(main_context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    ChatUser {
        user_id,
        email,
        derived_context_id,
        token,
    }
}

async fn send_authed(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    context_id: Option<i64>,
    payload: Option<serde_json::Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));

    if let Some(cid) = context_id {
        builder = builder.header("x-context-id", cid.to_string());
    }

    let body = if let Some(json) = payload {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(json.to_string())
    } else {
        Body::empty()
    };

    app.clone().oneshot(builder.body(body).unwrap()).await.unwrap()
}

async fn cleanup_chat_users(pool: &PgPool, user_ids: &[i64]) {
    let mut tx = pool.begin().await.unwrap();
    for &uid in user_ids {
        let _ = sqlx::query(
            "DELETE FROM messages WHERE conversation_id IN \
             (SELECT conversation_id FROM conversation_participants WHERE user_id = $1)",
        )
        .bind(uid)
        .execute(&mut *tx)
        .await;
        let _ = sqlx::query("DELETE FROM conversation_participants WHERE user_id = $1")
            .bind(uid)
            .execute(&mut *tx)
            .await;
        let _ = sqlx::query(
            "DELETE FROM conversations WHERE friendship_id IN \
             (SELECT id FROM friendships WHERE user_id = $1 OR friend_id = $1)",
        )
        .bind(uid)
        .execute(&mut *tx)
        .await;
        let _ = sqlx::query("DELETE FROM friendships WHERE user_id = $1 OR friend_id = $1")
            .bind(uid)
            .execute(&mut *tx)
            .await;
        let _ = sqlx::query("DELETE FROM user_profiles WHERE user_id = $1")
            .bind(uid)
            .execute(&mut *tx)
            .await;
        let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
            .bind(uid)
            .execute(&mut *tx)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&mut *tx)
            .await;
    }
    let _ = tx.commit().await;
}

async fn create_accepted_friendship(
    app: &axum::Router,
    alice: &ChatUser,
    bob: &ChatUser,
) -> String {
    let created = send_authed(
        app,
        "POST",
        "/api/v1/friendships",
        &alice.token,
        None,
        Some(serde_json::json!({ "identifier": bob.email })),
    )
    .await;
    let public_id = json_body(created).await["public_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let _ = send_authed(
        app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &bob.token,
        None,
        Some(serde_json::json!({ "state": "accepted" })),
    )
    .await;

    public_id
}

#[tokio::test]
async fn resolve_send_unread_cursor_and_context_isolation() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_chat_user(&pool, &secret, "Alice").await;
    let bob = seed_chat_user(&pool, &secret, "Bob").await;
    let app = build_router(AppState::new(config, pool.clone()));

    let friendship_public_id = create_accepted_friendship(&app, &alice, &bob).await;

    // Resolve human conversation (idempotent)
    let first = send_authed(
        &app,
        "POST",
        "/api/v1/conversations",
        &alice.token,
        None,
        Some(serde_json::json!({ "friendship_public_id": friendship_public_id })),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    let conv_public_id = json_body(first).await["public_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let second = send_authed(
        &app,
        "POST",
        "/api/v1/conversations",
        &bob.token,
        None,
        Some(serde_json::json!({ "friendship_public_id": friendship_public_id })),
    )
    .await;
    assert_eq!(json_body(second).await["public_id"], conv_public_id);

    // Alice sends a message -> Bob sees unread_count == 1 in main context
    let msg_resp = send_authed(
        &app,
        "POST",
        &format!("/api/v1/conversations/{conv_public_id}/messages"),
        &alice.token,
        None,
        Some(serde_json::json!({ "body": "Hello from Rust!" })),
    )
    .await;
    assert_eq!(msg_resp.status(), StatusCode::CREATED);

    let bob_unread = send_authed(
        &app,
        "GET",
        "/api/v1/conversations?filter=unread",
        &bob.token,
        None,
        None,
    )
    .await;
    let bob_unread_json = json_body(bob_unread).await;
    assert_eq!(bob_unread_json["total_unread"], 1);
    assert_eq!(bob_unread_json["conversations"].as_array().unwrap().len(), 1);

    // Derived context does NOT see main-context conversation
    let bob_derived = send_authed(
        &app,
        "GET",
        "/api/v1/conversations",
        &bob.token,
        Some(bob.derived_context_id),
        None,
    )
    .await;
    assert_eq!(
        json_body(bob_derived).await["conversations"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // Bob opens conversation -> reads message and clears unread_count to 0
    let bob_show = send_authed(
        &app,
        "GET",
        &format!("/api/v1/conversations/{conv_public_id}"),
        &bob.token,
        None,
        None,
    )
    .await;
    assert_eq!(bob_show.status(), StatusCode::OK);
    let show_json = json_body(bob_show).await;
    assert_eq!(show_json["conversation"]["unread_count"], 0);
    assert_eq!(
        show_json["messages"][0]["body"],
        "Hello from Rust!"
    );

    cleanup_chat_users(&pool, &[alice.user_id, bob.user_id]).await;
}

#[tokio::test]
async fn archive_mute_and_reactivate_on_new_message() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_chat_user(&pool, &secret, "Alice").await;
    let bob = seed_chat_user(&pool, &secret, "Bob").await;
    let app = build_router(AppState::new(config, pool.clone()));

    let friendship_public_id = create_accepted_friendship(&app, &alice, &bob).await;
    let conv_resp = send_authed(
        &app,
        "POST",
        "/api/v1/conversations",
        &alice.token,
        None,
        Some(serde_json::json!({ "friendship_public_id": friendship_public_id })),
    )
    .await;
    let conv_public_id = json_body(conv_resp).await["public_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Bob mutes and archives
    let mute_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/conversations/{conv_public_id}/mute"),
        &bob.token,
        None,
        None,
    )
    .await;
    assert!(json_body(mute_resp).await["muted_at"].as_str().is_some());

    let arch_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/conversations/{conv_public_id}/archive"),
        &bob.token,
        None,
        None,
    )
    .await;
    assert!(json_body(arch_resp).await["archived_at"].as_str().is_some());

    // Filter=archived shows it for Bob
    let bob_arch = send_authed(
        &app,
        "GET",
        "/api/v1/conversations?filter=archived",
        &bob.token,
        None,
        None,
    )
    .await;
    assert_eq!(
        json_body(bob_arch).await["conversations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Alice sends a new message -> reactivates Bob's archived_at back to NULL
    let _ = send_authed(
        &app,
        "POST",
        &format!("/api/v1/conversations/{conv_public_id}/messages"),
        &alice.token,
        None,
        Some(serde_json::json!({ "body": "Wake up!" })),
    )
    .await;

    let bob_active = send_authed(
        &app,
        "GET",
        "/api/v1/conversations",
        &bob.token,
        None,
        None,
    )
    .await;
    let active_list = json_body(bob_active).await;
    assert_eq!(active_list["conversations"].as_array().unwrap().len(), 1);
    assert!(active_list["conversations"][0]["archived_at"].is_null());

    cleanup_chat_users(&pool, &[alice.user_id, bob.user_id]).await;
}
