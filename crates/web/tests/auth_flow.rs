use axum::body::Body;
use axum::http::{Request, StatusCode, header::{AUTHORIZATION, CONTENT_TYPE}};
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
    vars.insert("JWT_SECRET".to_owned(), "auth-integration-secret".to_owned());

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededUser {
    user_id: i64,
    email: String,
    main_context_id: i64,
    derived_context_id: i64,
}

async fn seed_user(pool: &PgPool, confirmed: bool) -> SeededUser {
    let tag = Uuid::new_v4();
    let email = format!("orochimaru-{tag}@example.com");
    let public_id = tag.to_string();
    // Simulate Rails Devise $2a$ hash prefix
    let hashed = hash_password("StrongPass123", 4)
        .unwrap()
        .replacen("$2b$", "$2a$", 1);

    let confirmed_sql = if confirmed { "NOW()" } else { "NULL" };
    let query = format!(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, $2, {confirmed_sql}, false, $3, NOW(), NOW()) \
         RETURNING id"
    );

    let user_id: i64 = sqlx::query_scalar(&query)
        .bind(&email)
        .bind(&hashed)
        .bind(&public_id)
        .fetch_one(pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO user_profiles (user_id, display_name, first_name, last_name, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, 'Orochimaru Sannin', 'Orochimaru', 'Sannin', 'pt-BR', 'America/Sao_Paulo', 'not_specified', NOW(), NOW())",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();

    let main_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let derived_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, scenario_key, created_at, updated_at) \
         VALUES ($1, 'Rust Sandbox', false, $2, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_preferences (user_id, active_context_id, theme, landing_page, created_at, updated_at) \
         VALUES ($1, $2, 'dark', 'cash_transactions', NOW(), NOW())",
    )
    .bind(user_id)
    .bind(i32::try_from(main_context_id).unwrap())
    .execute(pool)
    .await
    .unwrap();

    SeededUser {
        user_id,
        email,
        main_context_id,
        derived_context_id,
    }
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM user_preferences WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_profiles WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn post_json(app: &axum::Router, uri: &str, payload: serde_json::Value) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn login_and_me_work_with_devise_bcrypt() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, true).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let blank_resp = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({ "email": "  ", "password": "" }),
    )
    .await;
    assert_eq!(blank_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let bad_pw = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({ "email": seeded.email, "password": "WrongPassword" }),
    )
    .await;
    assert_eq!(bad_pw.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(bad_pw).await["error_key"], "invalid_credentials");

    let login_resp = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({
            "email": format!("  {}  ", seeded.email.to_uppercase()),
            "password": "StrongPass123"
        }),
    )
    .await;
    assert_eq!(login_resp.status(), StatusCode::OK);
    let login_json = json_body(login_resp).await;
    assert_eq!(login_json["token_type"], "Bearer");
    assert_eq!(login_json["user"]["id"], seeded.user_id);
    assert_eq!(login_json["active_context"]["id"], seeded.main_context_id);
    let access_token = login_json["access_token"].as_str().unwrap().to_owned();

    let me_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);
    let me_json = json_body(me_resp).await;
    assert_eq!(me_json["profile"]["locale"], "pt-BR");
    assert_eq!(me_json["preference"]["theme"], "dark");
    assert_eq!(me_json["active_context"]["id"], seeded.main_context_id);

    cleanup_user(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn refresh_switches_contexts_and_rejects_invalid_requests() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, true).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let login_resp = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({ "email": seeded.email, "password": "StrongPass123" }),
    )
    .await;
    let login_json = json_body(login_resp).await;
    let access_token = login_json["access_token"].as_str().unwrap().to_owned();
    let refresh_token = login_json["refresh_token"].as_str().unwrap().to_owned();

    let wrong_refresh = post_json(
        &app,
        "/api/v1/auth/refresh",
        serde_json::json!({ "refresh_token": access_token }),
    )
    .await;
    assert_eq!(wrong_refresh.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(wrong_refresh).await["error_key"], "invalid_token_type");

    let refresh_resp = post_json(
        &app,
        "/api/v1/auth/refresh",
        serde_json::json!({
            "refresh_token": refresh_token,
            "context_id": seeded.derived_context_id
        }),
    )
    .await;
    assert_eq!(refresh_resp.status(), StatusCode::OK);
    let refresh_json = json_body(refresh_resp).await;
    assert_eq!(refresh_json["active_context"]["id"], seeded.derived_context_id);

    let bad_ctx_refresh = post_json(
        &app,
        "/api/v1/auth/refresh",
        serde_json::json!({
            "refresh_token": refresh_token,
            "context_id": 999_999_999
        }),
    )
    .await;
    assert_eq!(bad_ctx_refresh.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(bad_ctx_refresh).await["error_key"], "context_not_found");

    cleanup_user(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn login_rejects_unconfirmed_users() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, false).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "email": seeded.email,
                        "password": "StrongPass123"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(resp).await["error_key"], "email_not_confirmed");

    cleanup_user(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn register_remember_me_and_password_reset_flow() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let app = build_router(AppState::new(config.clone(), pool.clone()));

    let email = format!("signup-{}@example.com", Uuid::new_v4());
    let reg_resp = post_json(
        &app,
        "/api/v1/auth/register",
        serde_json::json!({
            "first_name": "Jane",
            "last_name": "Doe",
            "email": email,
            "password": "InitialPassword1",
            "password_confirmation": "InitialPassword1",
            "locale": "pt-BR"
        }),
    )
    .await;
    assert_eq!(reg_resp.status(), StatusCode::CREATED);
    let reg_json = json_body(reg_resp).await;
    let user_id = reg_json["user"]["id"].as_i64().unwrap();
    assert!(reg_json["active_context"]["id"].as_i64().is_some());

    // Duplicate email rejected with 409
    let dup_resp = post_json(
        &app,
        "/api/v1/auth/register",
        serde_json::json!({
            "first_name": "Jane",
            "last_name": "Doe",
            "email": email,
            "password": "InitialPassword1",
            "password_confirmation": "InitialPassword1"
        }),
    )
    .await;
    assert_eq!(dup_resp.status(), StatusCode::CONFLICT);
    assert_eq!(json_body(dup_resp).await["error_key"], "email_taken");

    // remember_me: false issues a shorter (1 day) refresh token than true (30 days)
    let short_login = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({
            "email": email,
            "password": "InitialPassword1",
            "remember_me": false
        }),
    )
    .await;
    assert_eq!(short_login.status(), StatusCode::OK);
    let short_rt = json_body(short_login).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let long_login = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({
            "email": email,
            "password": "InitialPassword1",
            "remember_me": true
        }),
    )
    .await;
    assert_eq!(long_login.status(), StatusCode::OK);
    let long_rt = json_body(long_login).await["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let short_claims = finance_web::auth::verify_token(
        &config.jwt_secret,
        &short_rt,
        finance_web::auth::TokenKind::Refresh,
    )
    .unwrap();
    let long_claims = finance_web::auth::verify_token(
        &config.jwt_secret,
        &long_rt,
        finance_web::auth::TokenKind::Refresh,
    )
    .unwrap();
    assert!(long_claims.exp - short_claims.exp > 20 * 86_400);

    // Forgot password always returns 200 (even for unknown email)
    let unknown_forgot = post_json(
        &app,
        "/api/v1/auth/password/forgot",
        serde_json::json!({ "email": "nobody@example.com" }),
    )
    .await;
    assert_eq!(unknown_forgot.status(), StatusCode::OK);

    // Reset password using SHA-256 digest stored in DB
    let raw_token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let digest = finance_db::hash_reset_token(&raw_token);
    finance_db::set_reset_password_token(&pool, user_id, &digest)
        .await
        .unwrap();

    let reset_ok = post_json(
        &app,
        "/api/v1/auth/password/reset",
        serde_json::json!({
            "token": raw_token,
            "password": "NewPassword456",
            "password_confirmation": "NewPassword456"
        }),
    )
    .await;
    assert_eq!(reset_ok.status(), StatusCode::OK);

    // Reusing consumed token fails
    let reset_reuse = post_json(
        &app,
        "/api/v1/auth/password/reset",
        serde_json::json!({
            "token": raw_token,
            "password": "AnotherPassword789",
            "password_confirmation": "AnotherPassword789"
        }),
    )
    .await;
    assert_eq!(reset_reuse.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(reset_reuse).await["error_key"],
        "invalid_reset_token"
    );

    // Login succeeds with the new password
    let login_new = post_json(
        &app,
        "/api/v1/auth/login",
        serde_json::json!({
            "email": email,
            "password": "NewPassword456"
        }),
    )
    .await;
    assert_eq!(login_new.status(), StatusCode::OK);

    cleanup_user(&pool, user_id).await;
}
