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
    vars.insert("JWT_SECRET".to_owned(), "alloc-integration-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct AllocFixture {
    user_id: i64,
    ctx_id: i64,
    bank_id: i64,
    card_id: i64,
    user_card_id: i64,
    cat_id: i64,
    tx_id: i64,
    token: String,
}

async fn seed_fixture(pool: &PgPool, secret: &str) -> AllocFixture {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("alloc-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let ctx_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 777, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Bank-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let card_id: i64 = sqlx::query_scalar(
        "INSERT INTO cards (card_name, bank_id, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Card-{tag}"))
    .bind(bank_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let user_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, min_spend, credit_limit, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, $3, 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(format!("UC-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let cat_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'Groceries', false, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO card_transactions (user_id, context_id, user_card_id, description, date, month, year, starting_price, price, paid, card_installments_count, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Market', '2027-01-10', 1, 2027, -2500, -2500, false, 1, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(ctx_id)
    .bind(user_card_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::hours(1))
        .unwrap();

    AllocFixture {
        user_id,
        ctx_id,
        bank_id,
        card_id,
        user_card_id,
        cat_id,
        tx_id,
        token,
    }
}

async fn cleanup_fixture(pool: &PgPool, f: &AllocFixture) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(f.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(f.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1")
        .bind(f.tx_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM card_transactions WHERE id = $1")
        .bind(f.tx_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(f.cat_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE id = $1")
        .bind(f.user_card_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM cards WHERE id = $1")
        .bind(f.card_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM banks WHERE id = $1")
        .bind(f.bank_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM contexts WHERE id = $1")
        .bind(f.ctx_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(f.user_id)
        .execute(pool)
        .await;
}

#[tokio::test]
async fn preview_and_apply_bulk_category_and_entity_mutations() {
    let config = test_config();
    let pool: PgPool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to test db");
    let f = seed_fixture(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let preview_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/allocation_mutations/preview")
                .header(AUTHORIZATION, format!("Bearer {}", f.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "owner_type": "CardTransaction",
                        "owner_ids": [f.tx_id],
                        "selected_row_count": 1,
                        "allocation_type": "category",
                        "operation": "add",
                        "source_id": null,
                        "destination_id": f.cat_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(preview_resp.status(), StatusCode::OK);
    let preview_json = json_body(preview_resp).await;
    assert_eq!(preview_json["affected_count"], 1);
    assert_eq!(preview_json["strict_apply_available"], true);
    let digest = preview_json["digest"].as_str().unwrap().to_owned();

    let apply_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/allocation_mutations/apply")
                .header(AUTHORIZATION, format!("Bearer {}", f.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "owner_type": "CardTransaction",
                        "owner_ids": [f.tx_id],
                        "selected_row_count": 1,
                        "allocation_type": "category",
                        "operation": "add",
                        "source_id": null,
                        "destination_id": f.cat_id,
                        "mode": "strict",
                        "digest": digest,
                        "confirmed": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(apply_resp.status(), StatusCode::OK);
    let apply_json = json_body(apply_resp).await;
    assert_eq!(apply_json["applied"], true);
    assert_eq!(apply_json["affected_count"], 1);

    let assigned: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 AND category_id = $2",
    )
    .bind(f.tx_id)
    .bind(f.cat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(assigned, 1);

    cleanup_fixture(&pool, &f).await;
}
