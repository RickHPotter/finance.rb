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
        "friendships-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct TestFriendUser {
    user_id: i64,
    email: String,
    public_id: String,
    main_context_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str, name: &str) -> TestFriendUser {
    let tag = Uuid::new_v4();
    let email = format!("{name}-{tag}@example.com");
    let public_id = tag.to_string();

    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(&email)
    .bind(&public_id)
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

    let token = issue_token(
        secret,
        user_id,
        Some(main_context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    TestFriendUser {
        user_id,
        email,
        public_id,
        main_context_id,
        token,
    }
}

async fn cleanup_users(pool: &PgPool, user_ids: &[i64]) {
    for &uid in user_ids {
        let _ = sqlx::query("DELETE FROM message_actions WHERE actor_id = $1 OR friend_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query(
            "DELETE FROM messages WHERE conversation_id IN \
             (SELECT conversation_id FROM conversation_participants WHERE user_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query("DELETE FROM conversation_participants WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query(
            "DELETE FROM conversations WHERE friendship_id IN \
             (SELECT id FROM friendships WHERE user_id = $1 OR friend_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query("DELETE FROM friendships WHERE user_id = $1 OR friend_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM user_profiles WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(pool)
            .await;
    }
}

async fn send_authed(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    payload: Option<serde_json::Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));

    let body = if let Some(json) = payload {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(json.to_string())
    } else {
        Body::empty()
    };

    app.clone().oneshot(builder.body(body).unwrap()).await.unwrap()
}

#[tokio::test]
async fn friendship_creation_canonical_uniqueness_transitions_and_policies() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_user(&pool, &secret, "Alice").await;
    let bob = seed_user(&pool, &secret, "Bob").await;
    let app = build_router(AppState::new(config, pool.clone()));

    let self_req = send_authed(
        &app,
        "POST",
        "/api/v1/friendships",
        &alice.token,
        Some(serde_json::json!({ "identifier": alice.email })),
    )
    .await;
    assert_eq!(self_req.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(self_req).await["error_key"], "cannot_friend_self");

    let created = send_authed(
        &app,
        "POST",
        "/api/v1/friendships",
        &alice.token,
        Some(serde_json::json!({ "identifier": bob.public_id })),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created_json = json_body(created).await;
    let public_id = created_json["public_id"].as_str().unwrap().to_owned();
    assert_eq!(created_json["state"], "pending");
    assert_eq!(created_json["is_requester"], true);

    // Reverse duplicate pair from Bob -> 409 conflict
    let reverse_dup = send_authed(
        &app,
        "POST",
        "/api/v1/friendships",
        &bob.token,
        Some(serde_json::json!({ "identifier": alice.email })),
    )
    .await;
    assert_eq!(reverse_dup.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(reverse_dup).await["error_key"],
        "friendship_already_exists"
    );

    // Requester cannot accept own request; recipient cannot cancel pending
    let alice_accept = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &alice.token,
        Some(serde_json::json!({ "state": "accepted" })),
    )
    .await;
    assert_eq!(alice_accept.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let bob_cancel = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/friendships/{public_id}"),
        &bob.token,
        None,
    )
    .await;
    assert_eq!(bob_cancel.status(), StatusCode::FORBIDDEN);

    // Bob accepts -> 200; then Alice enables auto_accept_actionable_messages -> 200
    let bob_accept = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &bob.token,
        Some(serde_json::json!({ "state": "accepted" })),
    )
    .await;
    assert_eq!(bob_accept.status(), StatusCode::OK);
    assert_eq!(json_body(bob_accept).await["state"], "accepted");

    let policy_update = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &alice.token,
        Some(serde_json::json!({ "auto_accept_actionable_messages": true })),
    )
    .await;
    assert_eq!(policy_update.status(), StatusCode::OK);
    assert_eq!(
        json_body(policy_update).await["auto_accept_actionable_messages"],
        true
    );

    cleanup_users(&pool, &[alice.user_id, bob.user_id]).await;
}

#[tokio::test]
async fn revoking_accepted_friendship_marks_pending_conversation_messages_unavailable() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_user(&pool, &secret, "Alice").await;
    let bob = seed_user(&pool, &secret, "Bob").await;
    let app = build_router(AppState::new(config, pool.clone()));

    let created = send_authed(
        &app,
        "POST",
        "/api/v1/friendships",
        &alice.token,
        Some(serde_json::json!({ "identifier": bob.email })),
    )
    .await;
    let public_id = json_body(created).await["public_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let _ = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &bob.token,
        Some(serde_json::json!({ "state": "accepted" })),
    )
    .await;

    let friendship_id: i64 =
        sqlx::query_scalar("SELECT id FROM friendships WHERE public_id = $1")
            .bind(&public_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    let mut tx = pool.begin().await.unwrap();
    let conversation_id: i64 = sqlx::query_scalar(
        "INSERT INTO conversations (kind, friendship_id, last_message_at, created_at, updated_at) \
         VALUES ('human', $1, NOW(), NOW(), NOW()) RETURNING id",
    )
    .bind(friendship_id)
    .fetch_one(&mut *tx)
    .await
    .unwrap();

    for uid in [alice.user_id, bob.user_id] {
        sqlx::query(
            "INSERT INTO conversation_participants (conversation_id, user_id, created_at, updated_at) \
             VALUES ($1, $2, NOW(), NOW())",
        )
        .bind(conversation_id)
        .bind(uid)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    let message_id: i64 = sqlx::query_scalar(
        "INSERT INTO messages (conversation_id, user_id, body, kind, action_state, created_at, updated_at) \
         VALUES ($1, $2, 'Pending transfer', 'transaction_notification', 'pending', NOW(), NOW()) \
         RETURNING id",
    )
    .bind(conversation_id)
    .bind(alice.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Alice blocks Bob -> friendship leaves accepted -> message becomes unavailable & action recorded
    let block_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/friendships/{public_id}"),
        &alice.token,
        Some(serde_json::json!({ "state": "blocked" })),
    )
    .await;
    assert_eq!(block_resp.status(), StatusCode::OK);
    assert_eq!(json_body(block_resp).await["state"], "blocked");

    let msg_state: Option<String> =
        sqlx::query_scalar("SELECT action_state FROM messages WHERE id = $1")
            .bind(message_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(msg_state.as_deref(), Some("unavailable"));

    let action_error_code: Option<String> = sqlx::query_scalar(
        "SELECT error_code FROM message_actions \
         WHERE message_id = $1 AND recipient_context_id = $2 \
         LIMIT 1",
    )
    .bind(message_id)
    .bind(bob.main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(action_error_code.as_deref(), Some("friendship_unavailable"));

    cleanup_users(&pool, &[alice.user_id, bob.user_id]).await;
}
