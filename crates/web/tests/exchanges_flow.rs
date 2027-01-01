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
        "exchanges-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededExchangeUser {
    user_id: i64,
    entity_id: i64,
    credit_card_id: i64,
    prepaid_card_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededExchangeUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("exch-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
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

    let entity_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'Bob', false, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 321, NOW(), NOW()) RETURNING id",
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

    let credit_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
             min_spend, credit_limit, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, 'Nubank', 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let prepaid_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, 'PrepaidCard', 'prepaid', true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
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

    SeededExchangeUser {
        user_id,
        entity_id,
        credit_card_id,
        prepaid_card_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM exchanges WHERE entity_transaction_id IN \
         (SELECT et.id FROM entity_transactions et JOIN entities e ON e.id = et.entity_id WHERE e.user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM category_transactions WHERE \
         (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE user_id = $1)) OR \
         (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1))",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE \
         card_transaction_id IN (SELECT id FROM card_transactions WHERE user_id = $1) OR \
         cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM card_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        r#"DELETE FROM "references" WHERE user_card_id IN (SELECT id FROM user_cards WHERE user_id = $1)"#,
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM entities WHERE user_id = $1")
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

async fn post_json(
    app: &axum::Router,
    uri: &str,
    token: &str,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    (status, json_body(res).await)
}

async fn get_json(app: &axum::Router, uri: &str, token: &str) -> (StatusCode, serde_json::Value) {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    (status, json_body(res).await)
}

#[tokio::test]
async fn standalone_monetary_exchange_projects_returns_and_audits() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (s_tx, cash_tx) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.token,
        serde_json::json!({
            "description": "Dinner with Bob",
            "date": "2027-02-01",
            "price": -2000,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    assert_eq!(s_tx, StatusCode::CREATED);
    let cash_tx_id = cash_tx["transaction"]["id"].as_i64().unwrap();

    let (ex_status, et_body) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": cash_tx_id,
            "entity_id": seeded.entity_id,
            "price": -1000,
            "price_to_be_returned": 1000,
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 500, "date": "2027-02-15" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 500, "date": "2027-03-15" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);
    assert_eq!(et_body["status"], "pending");
    assert_eq!(et_body["exchanges_count"], 2);
    let proj_cash_id = et_body["exchanges"][0]["cash_transaction_id"]
        .as_i64()
        .unwrap();
    assert_eq!(et_body["exchanges"][1]["cash_transaction_id"], proj_cash_id);

    let (_, proj_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{proj_cash_id}"),
        &seeded.token,
    )
    .await;
    assert_eq!(proj_detail["transaction"]["price"], 1000);
    assert_eq!(proj_detail["installments"].as_array().unwrap().len(), 2);

    // Audit operation & versions were emitted
    let (_, ops) = get_json(&app, "/api/v1/audit_operations", &seeded.token).await;
    assert_ne!(ops["operations"].as_array().unwrap().len(), 0);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn card_bound_requires_credit_card_and_formats_projection() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, prepaid_tx) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.prepaid_card_id,
            "description": "Prepaid snack",
            "date": "2027-03-01",
            "price": -1000,
            "installments_count": 1
        }),
    )
    .await;
    let prepaid_id = prepaid_tx["transaction"]["id"].as_i64().unwrap();

    let (bad_status, bad_body) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": prepaid_id,
            "entity_id": seeded.entity_id,
            "price": -500,
            "price_to_be_returned": 500,
            "exchanges": [
                { "bound_type": "card_bound", "exchange_type": "monetary", "price": 500, "date": "2027-03-01" }
            ]
        }),
    )
    .await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_body["error_key"], "card_bound_requires_credit_card");

    let (_, credit_tx) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Credit split",
            "date": "2027-03-01",
            "price": -1000,
            "installments_count": 1
        }),
    )
    .await;
    let credit_id = credit_tx["transaction"]["id"].as_i64().unwrap();

    let (ok_status, ok_et) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": credit_id,
            "entity_id": seeded.entity_id,
            "price": -500,
            "price_to_be_returned": 500,
            "exchanges": [
                { "bound_type": "card_bound", "exchange_type": "monetary", "price": 500, "date": "2027-03-01", "month": 3, "year": 2027 }
            ]
        }),
    )
    .await;
    assert_eq!(ok_status, StatusCode::OK);
    let proj_id = ok_et["exchanges"][0]["cash_transaction_id"]
        .as_i64()
        .unwrap();

    let (_, proj) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{proj_id}"),
        &seeded.token,
    )
    .await;
    assert_eq!(proj["transaction"]["description"], "[ 03/2027 ] Bob - Nubank");

    let ex_id = ok_et["exchanges"][0]["id"].as_i64().unwrap();
    let ex_date: chrono::NaiveDateTime =
        sqlx::query_scalar("SELECT date FROM exchanges WHERE id = $1")
            .bind(ex_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let proj_date: chrono::NaiveDateTime =
        sqlx::query_scalar("SELECT date FROM cash_transactions WHERE id = $1")
            .bind(proj_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let inst_date: chrono::NaiveDateTime = sqlx::query_scalar(
        "SELECT date FROM installments WHERE cash_transaction_id = $1 LIMIT 1",
    )
    .bind(proj_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        ex_date.format("%Y-%m-%d %H:%M:%S").to_string(),
        "2027-03-10 03:00:00"
    );
    assert_eq!(proj_date, ex_date);
    assert_eq!(inst_date, ex_date);

    cleanup(&pool, seeded.user_id).await;
}
