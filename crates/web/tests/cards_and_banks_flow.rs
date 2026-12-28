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
        "cards-banks-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededLedgerUser {
    user_id: i64,
    bank_id: i64,
    card_id: i64,
    main_context_id: i64,
    token: String,
}

async fn seed_user_and_catalog(pool: &PgPool, secret: &str) -> SeededLedgerUser {
    let tag = Uuid::new_v4();

    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) \
         VALUES ($1, 999, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Bank-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let card_id: i64 = sqlx::query_scalar(
        "INSERT INTO cards (card_name, bank_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Card-{tag}"))
    .bind(bank_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("cb-{tag}@example.com"))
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

    let token = issue_token(
        secret,
        user_id,
        Some(main_context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    SeededLedgerUser {
        user_id,
        bank_id,
        card_id,
        main_context_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, seeded: &SeededLedgerUser) {
    let _ = sqlx::query("DELETE FROM card_transactions WHERE user_id = $1")
        .bind(seeded.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        r#"DELETE FROM "references" WHERE user_card_id IN (SELECT id FROM user_cards WHERE user_id = $1)"#,
    )
    .bind(seeded.user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE user_id = $1")
        .bind(seeded.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_bank_accounts WHERE user_id = $1")
        .bind(seeded.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
        .bind(seeded.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(seeded.user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM cards WHERE id = $1")
        .bind(seeded.card_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM banks WHERE id = $1")
        .bind(seeded.bank_id)
        .execute(pool)
        .await;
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
async fn bank_accounts_and_card_kinds_validation() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_and_catalog(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let acc_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_bank_accounts",
        &seeded.token,
        Some(serde_json::json!({
            "bank_id": seeded.bank_id,
            "name": "Checking",
            "initial_balance": 250_000
        })),
    )
    .await;
    assert_eq!(acc_resp.status(), StatusCode::CREATED);
    let bank_account_id = json_body(acc_resp).await["id"].as_i64().unwrap();

    let bad_credit = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "card_kind": "credit"
        })),
    )
    .await;
    assert_eq!(bad_credit.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(bad_credit).await["error_key"],
        "credit_fields_required"
    );

    let credit_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Nubank Black",
            "card_kind": "credit",
            "due_date_day": 10,
            "days_until_due_date": 7,
            "min_spend": 0,
            "credit_limit": 500_000
        })),
    )
    .await;
    assert_eq!(credit_resp.status(), StatusCode::CREATED);

    let debit_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Debit Card",
            "card_kind": "debit",
            "user_bank_account_id": bank_account_id
        })),
    )
    .await;
    assert_eq!(debit_resp.status(), StatusCode::CREATED);

    let prepaid_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Meal Card",
            "card_kind": "prepaid"
        })),
    )
    .await;
    assert_eq!(prepaid_resp.status(), StatusCode::CREATED);

    cleanup(&pool, &seeded).await;
}

#[tokio::test]
async fn billing_reference_resolution_and_used_card_kind_lock() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_and_catalog(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let credit_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Nubank Black",
            "card_kind": "credit",
            "due_date_day": 10,
            "days_until_due_date": 7,
            "min_spend": 0,
            "credit_limit": 500_000
        })),
    )
    .await;
    let credit_card_id = json_body(credit_resp).await["id"].as_i64().unwrap();

    let prepaid_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Meal Card",
            "card_kind": "prepaid"
        })),
    )
    .await;
    let prepaid_id = json_body(prepaid_resp).await["id"].as_i64().unwrap();

    let ref_resp = send_authed(
        &app,
        "POST",
        &format!("/api/v1/user_cards/{credit_card_id}/references"),
        &seeded.token,
        Some(serde_json::json!({ "date": "2026-12-03" })),
    )
    .await;
    assert_eq!(ref_resp.status(), StatusCode::OK);
    let ref_json = json_body(ref_resp).await;
    assert_eq!(ref_json["month"], 1);
    assert_eq!(ref_json["year"], 2027);
    assert_eq!(ref_json["reference_date"], "2027-01-10");

    let prepaid_ref = send_authed(
        &app,
        "POST",
        &format!("/api/v1/user_cards/{prepaid_id}/references"),
        &seeded.token,
        Some(serde_json::json!({ "date": "2026-12-03" })),
    )
    .await;
    assert_eq!(prepaid_ref.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(prepaid_ref).await["error_key"], "not_credit_card");

    sqlx::query(
        "INSERT INTO card_transactions \
            (description, date, month, year, starting_price, price, user_id, user_card_id, context_id, created_at, updated_at) \
         VALUES ('Coffee', '2026-12-01', 12, 2026, -1500, -1500, $1, $2, $3, NOW(), NOW())",
    )
    .bind(seeded.user_id)
    .bind(credit_card_id)
    .bind(seeded.main_context_id)
    .execute(&pool)
    .await
    .unwrap();

    let lock_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/user_cards/{credit_card_id}"),
        &seeded.token,
        Some(serde_json::json!({ "card_kind": "prepaid" })),
    )
    .await;
    assert_eq!(lock_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(lock_resp).await["error_key"],
        "card_kind_locked_by_usage"
    );

    cleanup(&pool, &seeded).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn credit_card_eagerly_creates_reference_and_update_syncs_unpaid_invoice() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_and_catalog(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let credit_resp = send_authed(
        &app,
        "POST",
        "/api/v1/user_cards",
        &seeded.token,
        Some(serde_json::json!({
            "card_id": seeded.card_id,
            "name": "Sync Card",
            "card_kind": "credit",
            "due_date_day": 10,
            "days_until_due_date": 7,
            "min_spend": 0,
            "credit_limit": 500_000
        })),
    )
    .await;
    assert_eq!(credit_resp.status(), StatusCode::CREATED);
    let card_id = json_body(credit_resp).await["id"].as_i64().unwrap();

    let ref_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "references" WHERE user_card_id = $1 AND context_id = $2"#,
    )
    .bind(card_id)
    .bind(seeded.main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ref_count, 1, "expected eager reference on credit card create");

    // Seed a card purchase to produce an unpaid invoice in 02/2027 (due 2027-02-10)
    let tx_resp = send_authed(
        &app,
        "POST",
        "/api/v1/card_transactions",
        &seeded.token,
        Some(serde_json::json!({
            "user_card_id": card_id,
            "description": "Test Purchase",
            "date": "2027-01-20T11:35",
            "price": -2000,
            "installments_count": 1
        })),
    )
    .await;
    assert_eq!(tx_resp.status(), StatusCode::CREATED);
    let tx_json = json_body(tx_resp).await;
    let inv_cash_id = tx_json["installments"][0]["cash_transaction_id"]
        .as_i64()
        .unwrap();

    // Update due_date_day 10 -> 15 and days_until_due_date 7 -> 6
    let upd_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/user_cards/{card_id}"),
        &seeded.token,
        Some(serde_json::json!({
            "due_date_day": 15,
            "days_until_due_date": 6
        })),
    )
    .await;
    assert_eq!(upd_resp.status(), StatusCode::OK);

    let (inv_date_utc, ref_due): (chrono::NaiveDateTime, chrono::NaiveDate) = sqlx::query_as(
        r#"SELECT ct.date, r.reference_date
           FROM cash_transactions ct
           JOIN "references" r
             ON r.user_card_id = ct.user_card_id AND r.context_id = ct.context_id
            AND r.month = ct.month AND r.year = ct.year
           WHERE ct.id = $1"#,
    )
    .bind(inv_cash_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ref_due.to_string(), "2027-02-15");
    assert_eq!(inv_date_utc.format("%Y-%m-%d %H:%M:%S").to_string(), "2027-02-16 02:59:59");

    // GET /user_cards/{id}/references marks 02/2027 as has_unpaid_invoice=true until paid
    let refs_before = send_authed(
        &app,
        "GET",
        &format!("/api/v1/user_cards/{card_id}/references"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(refs_before.status(), StatusCode::OK);
    let refs_before_json = json_body(refs_before).await;
    let feb_before = refs_before_json
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["year"] == 2027 && r["month"] == 2)
        .unwrap();
    assert_eq!(feb_before["has_unpaid_invoice"], true);

    sqlx::query("UPDATE cash_transactions SET paid = true WHERE id = $1")
        .bind(inv_cash_id)
        .execute(&pool)
        .await
        .unwrap();

    let refs_after = send_authed(
        &app,
        "GET",
        &format!("/api/v1/user_cards/{card_id}/references"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(refs_after.status(), StatusCode::OK);
    let refs_after_json = json_body(refs_after).await;
    let feb_after = refs_after_json
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["year"] == 2027 && r["month"] == 2)
        .unwrap();
    assert_eq!(feb_after["has_unpaid_invoice"], false);

    cleanup(&pool, &seeded).await;
}
