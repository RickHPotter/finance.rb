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
        "profile-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededProfileUser {
    user_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededProfileUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("prof-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_profiles (user_id, display_name, first_name, last_name, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, 'User', NULL, NULL, 'en', 'UTC', 'not_specified', NOW(), NOW())",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO user_preferences (user_id, created_at, updated_at) VALUES ($1, NOW(), NOW())",
    )
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, None, TokenKind::Access, Duration::minutes(15))
        .unwrap();

    SeededProfileUser { user_id, token }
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
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

#[tokio::test]
async fn profile_show_update_and_locale_endpoint_persist_and_validate() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let show_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/profile")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(show_resp.status(), StatusCode::OK);
    let initial = json_body(show_resp).await;
    assert_eq!(initial["profile"]["locale"], "en");
    assert_eq!(initial["preference"]["theme"], "light");

    let patch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri("/api/v1/profile")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "profile": {
                            "first_name": "Orochimaru",
                            "last_name": "Sannin",
                            "timezone": "America/Sao_Paulo"
                        },
                        "preference": {
                            "theme": "dark",
                            "landing_page": "card_transactions_42",
                            "row_color_mode": "badges_only"
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);
    let updated = json_body(patch_resp).await;
    assert_eq!(updated["profile"]["display_name"], "Orochimaru Sannin");
    assert_eq!(updated["profile"]["timezone"], "America/Sao_Paulo");
    assert_eq!(updated["preference"]["theme"], "dark");
    assert_eq!(updated["preference"]["landing_page"], "card_transactions_42");
    assert_eq!(updated["preference"]["row_color_mode"], "badges_only");

    let locale_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri("/api/v1/preferences/locale")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"locale":"pt-BR"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(locale_resp.status(), StatusCode::OK);
    assert_eq!(json_body(locale_resp).await["profile"]["locale"], "pt-BR");

    let bad_resp = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri("/api/v1/profile")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "profile": { "locale": "fr" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(bad_resp).await["error_key"], "invalid_locale");

    cleanup_user(&pool, seeded.user_id).await;
}
