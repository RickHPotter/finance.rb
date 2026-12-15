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
    vars.insert("JWT_SECRET".to_owned(), "subs-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: &str,
    payload: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(AUTHORIZATION, format!("Bearer {token}"));
    let body = match payload {
        Some(v) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

async fn seed_user(pool: &PgPool, secret: &str) -> (i64, i64, String) {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("sub-{tag}@example.com"))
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
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 333, NOW(), NOW()) RETURNING id",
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
         VALUES ($1, $2, 'MC', 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::hours(1)).unwrap();
    (user_id, credit_card_id, token)
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id = $1)")
        .bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)")
        .bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM installments WHERE card_transaction_id IN (SELECT id FROM card_transactions WHERE user_id = $1)")
        .bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM card_transactions WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM finance_subscriptions WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1 AND parent_category_id IS NOT NULL")
        .bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(pool).await;
}

#[tokio::test]
async fn subscription_main_category_family_income_guard_and_attach_sync() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, card_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, non_family) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Food" })),
    )
    .await;

    // Non-subscription-family category rejected
    let (bad_mc_st, bad_mc) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions",
        &token,
        Some(serde_json::json!({
            "description": "Salary",
            "subscription_kind": "income",
            "main_category_id": non_family["id"]
        })),
    )
    .await;
    assert_eq!(bad_mc_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_mc["error_key"], "invalid_main_category");

    // Default SALARY main_category for income subscription
    let (inc_st, income_sub) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions",
        &token,
        Some(serde_json::json!({
            "description": "ACME Payroll",
            "subscription_kind": "income"
        })),
    )
    .await;
    assert_eq!(inc_st, StatusCode::CREATED);
    assert_eq!(income_sub["main_category_name"], "SALARY");
    let sub_id = income_sub["id"].as_i64().unwrap();

    // CardTransaction cannot be attached to income subscription
    let (_, card_tx) = send_json(
        &app,
        "POST",
        "/api/v1/card_transactions",
        &token,
        Some(serde_json::json!({
            "user_card_id": card_id,
            "description": "Card Item",
            "date": "2027-03-10",
            "price": -5_000,
            "installments_count": 1
        })),
    )
    .await;
    let (card_att_st, card_att_err) = send_json(
        &app,
        "POST",
        &format!("/api/v1/subscriptions/{sub_id}/attach"),
        &token,
        Some(serde_json::json!({
            "transactions": [{ "transactable_type": "CardTransaction", "transactable_id": card_tx["transaction"]["id"] }]
        })),
    )
    .await;
    assert_eq!(card_att_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(card_att_err["error_key"], "income_cash_only");

    // Attach CashTransaction -> refreshes price/count & blocks destroy while attached
    let (_, cash_tx) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(serde_json::json!({
            "description": "March Salary Deposit",
            "date": "2027-03-05",
            "price": 500_000,
            "installments_count": 1
        })),
    )
    .await;
    let cash_id = cash_tx["transaction"]["id"].as_i64().unwrap();

    let (att_st, attached) = send_json(
        &app,
        "POST",
        &format!("/api/v1/subscriptions/{sub_id}/attach"),
        &token,
        Some(serde_json::json!({
            "transactions": [{ "transactable_type": "CashTransaction", "transactable_id": cash_id }]
        })),
    )
    .await;
    assert_eq!(att_st, StatusCode::OK);
    assert_eq!(attached["price"], 500_000);
    assert_eq!(attached["cash_transactions_count"], 1);

    let (del_st, del_err) = send_json(&app, "DELETE", &format!("/api/v1/subscriptions/{sub_id}"), &token, None).await;
    assert_eq!(del_st, StatusCode::CONFLICT);
    assert_eq!(del_err["error_key"], "cannot_destroy_with_transactions");

    cleanup_user(&pool, user_id).await;
}

#[tokio::test]
async fn subscription_lifecycle_transitions_bulk_edits_and_delete() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, _card_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, sub1) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions",
        &token,
        Some(serde_json::json!({ "description": "Streaming" })),
    )
    .await;
    let (_, sub2) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions",
        &token,
        Some(serde_json::json!({ "description": "Cloud Storage" })),
    )
    .await;
    let s1 = sub1["id"].as_i64().unwrap();
    let s2 = sub2["id"].as_i64().unwrap();

    // Pause -> invalid pause -> Resume -> Finish -> Reopen
    let (p_st, paused) = send_json(
        &app,
        "POST",
        &format!("/api/v1/subscriptions/{s1}/transition"),
        &token,
        Some(serde_json::json!({ "event": "pause" })),
    )
    .await;
    assert_eq!(p_st, StatusCode::OK);
    assert_eq!(paused["status"], "paused");

    let (inv_st, _) = send_json(
        &app,
        "POST",
        &format!("/api/v1/subscriptions/{s1}/transition"),
        &token,
        Some(serde_json::json!({ "event": "pause" })),
    )
    .await;
    assert_eq!(inv_st, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, resumed) = send_json(
        &app,
        "POST",
        &format!("/api/v1/subscriptions/{s1}/transition"),
        &token,
        Some(serde_json::json!({ "event": "resume" })),
    )
    .await;
    assert_eq!(resumed["status"], "active");

    // Bulk pause both active subscriptions + assign extra category
    let (_, tag_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Digital" })),
    )
    .await;
    let (b_st, bulk_res) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions/bulk",
        &token,
        Some(serde_json::json!({ "ids": [s1, s2], "action": "status", "value": "pause" })),
    )
    .await;
    assert_eq!(b_st, StatusCode::OK);
    assert_eq!(bulk_res["updated_count"], 2);

    let (_, bulk_cat) = send_json(
        &app,
        "POST",
        "/api/v1/subscriptions/bulk",
        &token,
        Some(serde_json::json!({
            "ids": [s1, s2],
            "action": "replace_category",
            "value": tag_cat["id"].as_i64().unwrap().to_string()
        })),
    )
    .await;
    assert_eq!(bulk_cat["updated_count"], 2);

    // Deleting empty subscription succeeds
    let (d_st, _) = send_json(&app, "DELETE", &format!("/api/v1/subscriptions/{s2}"), &token, None).await;
    assert_eq!(d_st, StatusCode::NO_CONTENT);

    cleanup_user(&pool, user_id).await;
}
