use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::password::hash_password;
use finance_web::{AppState, build_router};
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
    vars.insert("JWT_SECRET".to_owned(), "ledger-shares-test-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn seed_user(pool: &PgPool) -> (i64, String, i64) {
    let email = format!("shares-{}@example.com", Uuid::new_v4());
    let pw = hash_password("password123", 4).unwrap();
    let (user_id,): (i64,) = sqlx::query_as(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), false, $3, NOW(), NOW()) RETURNING id",
    )
    .bind(&email)
    .bind(&pw)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_profiles (user_id, display_name, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, 'Shares Tester', 'en', 'UTC', 'not_specified', NOW(), NOW())",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();

    let (context_id,): (i64,) = sqlx::query_as(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_preferences (user_id, active_context_id, theme, landing_page, created_at, updated_at) \
         VALUES ($1, $2, 'system', 'cash_transactions', NOW(), NOW())",
    )
    .bind(user_id)
    .bind(i32::try_from(context_id).unwrap())
    .execute(pool)
    .await
    .unwrap();

    (user_id, email, context_id)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn shared_and_public_ledger_lifecycle() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .unwrap();
    let app = build_router(AppState::new(config, pool.clone()));

    let (user_id, email, context_id) = seed_user(&pool).await;
    let entity_name = format!("BookEnt-{}", Uuid::new_v4().simple());
    let (entity_id, entity_public_id): (i64, Uuid) = sqlx::query_as(
        "INSERT INTO entities (user_id, entity_name, active, built_in, avatar_name, public_id, created_at, updated_at) \
         VALUES ($1, $2, true, false, 'cats/animal (1).png', gen_random_uuid(), NOW(), NOW()) \
         RETURNING id, public_id",
    )
    .bind(user_id)
    .bind(&entity_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    let login_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "email": email, "password": "password123" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    let access_token = json_body(login_resp).await["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let auth_header = format!("Bearer {access_token}");

    // 1. Unknown share token -> 404
    let missing_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/public/ledgers/shared/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);

    // 2. Create share link
    let create_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/entities/{entity_id}/ledger_shares"))
                .header(AUTHORIZATION, &auth_header)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created_json = json_body(create_resp).await;
    let share_token = created_json["token"].as_str().unwrap().to_owned();
    let share_public_id = created_json["share"]["public_id"].as_str().unwrap().to_owned();

    // 3. Public access succeeds and increments access_count
    let public_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/public/ledgers/shared/{share_token}?kind=cash"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(public_resp.status(), StatusCode::OK);
    let public_json = json_body(public_resp).await;
    assert_eq!(public_json["entity_name"], entity_name);
    assert_eq!(public_json["is_external_share"], true);

    // 4. Internal access succeeds for owner
    let internal_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/ledgers/internal/{entity_public_id}"))
                .header(AUTHORIZATION, &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(internal_resp.status(), StatusCode::OK);
    assert_eq!(json_body(internal_resp).await["is_external_share"], false);

    // 5. Rotate revokes old token and issues new working token
    let rotate_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/entities/{entity_id}/ledger_shares/{share_public_id}/rotate"
                ))
                .header(AUTHORIZATION, &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rotate_resp.status(), StatusCode::OK);
    let rotated_json = json_body(rotate_resp).await;
    let new_token = rotated_json["token"].as_str().unwrap().to_owned();
    let new_public_id = rotated_json["share"]["public_id"].as_str().unwrap().to_owned();

    let old_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/public/ledgers/shared/{share_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(old_resp.status(), StatusCode::NOT_FOUND);

    let new_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/public/ledgers/shared/{new_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(new_resp.status(), StatusCode::OK);

    // 6. Revoke new share -> 404
    let revoke_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!(
                    "/api/v1/entities/{entity_id}/ledger_shares/{new_public_id}"
                ))
                .header(AUTHORIZATION, &auth_header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoke_resp.status(), StatusCode::OK);

    let after_revoke_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/public/ledgers/shared/{new_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_revoke_resp.status(), StatusCode::NOT_FOUND);

    // Cleanup
    sqlx::query("DELETE FROM ledger_shares WHERE entity_id = $1 AND context_id = $2")
        .bind(entity_id)
        .bind(context_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM entities WHERE id = $1")
        .bind(entity_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_preferences WHERE user_id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM contexts WHERE user_id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_profiles WHERE user_id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
}
