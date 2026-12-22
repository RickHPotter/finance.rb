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
    vars.insert("JWT_SECRET".to_owned(), "piggy-banks-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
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
    let json = json_body(res).await;
    (status, json)
}

struct SeededUser {
    user_id: i64,
    bank_account_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("pb-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let context_id: i64 = sqlx::query_scalar(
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

    let bank_account_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_bank_accounts (user_id, bank_id, user_bank_account_name, active, created_at, updated_at) \
         VALUES ($1, $2, 'Main Checking', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(bank_id)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO investment_types (investment_type_name_fallback, investment_type_code, built_in, created_at, updated_at) \
         VALUES ('Outros Cofrinho', 'outros_cofrinho', true, NOW(), NOW()) \
         ON CONFLICT (investment_type_code) DO NOTHING",
    )
    .execute(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, Some(context_id), TokenKind::Access, Duration::hours(1))
        .unwrap();

    SeededUser {
        user_id,
        bank_account_id,
        token,
    }
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM investments WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM piggy_banks WHERE source_cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM entities WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_bank_accounts WHERE user_id = $1")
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

async fn create_source_cash(
    app: &axum::Router,
    token: &str,
    bank_account_id: i64,
    desc: &str,
    date: &str,
    price: i64,
) -> i64 {
    let (status, body) = send_json(
        app,
        "POST",
        "/api/v1/cash_transactions",
        token,
        Some(serde_json::json!({
            "description": desc,
            "date": date,
            "price": price,
            "installments_count": 1,
            "user_bank_account_id": bank_account_id
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    body["transaction"]["id"].as_i64().unwrap()
}

#[tokio::test]
async fn piggy_bank_lifecycle_projection_iof_status_and_paid_guards() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let src1 = create_source_cash(&app, &seeded.token, seeded.bank_account_id, "Reserva 1", "2027-01-10", -10_000).await;
    let src2 = create_source_cash(&app, &seeded.token, seeded.bank_account_id, "Reserva 2", "2027-01-15", -15_000).await;

    let (st1, pb1) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_banks",
        &seeded.token,
        Some(serde_json::json!({
            "source_cash_transaction_id": src1,
            "return_date": "2027-06-01",
            "return_price": 10_000
        })),
    )
    .await;
    assert_eq!(st1, StatusCode::CREATED);
    assert_eq!(pb1["iof_exempt_on"], "2027-02-09");
    assert_eq!(pb1["iof_status"], "waiting");
    let ret_id = pb1["return_cash_transaction_id"].as_i64().unwrap();

    // Group second contribution onto same return projection
    let (st2, pb2) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_banks",
        &seeded.token,
        Some(serde_json::json!({
            "source_cash_transaction_id": src2,
            "return_cash_transaction_id": ret_id,
            "return_date": "2027-06-01",
            "return_price": 15_000
        })),
    )
    .await;
    assert_eq!(st2, StatusCode::CREATED);
    assert_eq!(pb2["return_total_price"], 25_000);
    assert_eq!(pb2["return_remaining_cents"], 25_000);

    // Mark return installment paid -> IOF change and sole destroy are locked
    let ret_inst_id: i64 = sqlx::query_scalar(
        "SELECT id FROM installments WHERE cash_transaction_id = $1 LIMIT 1",
    )
    .bind(ret_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (pay_st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{ret_id}/installments/{ret_inst_id}/toggle_paid"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(pay_st, StatusCode::OK);

    let (lock_st, lock_err) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/piggy_banks/{}", pb1["id"].as_i64().unwrap()),
        &seeded.token,
        Some(serde_json::json!({ "iof_exempt_on": "2027-03-01" })),
    )
    .await;
    assert_eq!(lock_st, StatusCode::CONFLICT);
    assert_eq!(lock_err["error_key"], "paid_history_locked");

    // Removing pb2 violates paid history coverage (25_000 paid vs 10_000 left)
    let (del_st, del_err) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/piggy_banks/{}", pb2["id"].as_i64().unwrap()),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(del_st, StatusCode::CONFLICT);
    assert_eq!(del_err["error_key"], "paid_history_locked");

    cleanup_user(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn piggy_bank_reconciliation_preview_stale_guard_and_apply() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let src = create_source_cash(&app, &seeded.token, seeded.bank_account_id, "Caixinha", "2027-02-01", -50_000).await;
    let (cr_st, pb) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_banks",
        &seeded.token,
        Some(serde_json::json!({
            "source_cash_transaction_id": src,
            "return_date": "2027-06-01",
            "return_price": 50_000
        })),
    )
    .await;
    assert_eq!(cr_st, StatusCode::CREATED);
    let pb_id = pb["id"].as_i64().unwrap();
    let ret_id = pb["return_cash_transaction_id"].as_i64().unwrap();

    let (prev_st, prev) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_bank_reconciliations/preview",
        &seeded.token,
        Some(serde_json::json!({
            "return_cash_transaction_id": ret_id,
            "observed_net_cents": 52_500,
            "observed_on": "2027-05-10"
        })),
    )
    .await;
    assert_eq!(prev_st, StatusCode::OK);
    assert_eq!(prev["status"], "ready");
    assert_eq!(prev["delta_cents"], 2_500);
    let old_digest = prev["digest"].as_str().unwrap().to_owned();

    // Mutate underlying contribution -> old preview digest becomes stale
    let (upd_st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/piggy_banks/{pb_id}"),
        &seeded.token,
        Some(serde_json::json!({ "return_price": 51_000 })),
    )
    .await;
    assert_eq!(upd_st, StatusCode::OK);

    let (stale_st, stale) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_bank_reconciliations/apply",
        &seeded.token,
        Some(serde_json::json!({
            "return_cash_transaction_id": ret_id,
            "observed_net_cents": 52_500,
            "observed_on": "2027-05-10",
            "digest": old_digest
        })),
    )
    .await;
    assert_eq!(stale_st, StatusCode::CONFLICT);
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["reason_code"], "stale_preview");

    // Re-preview & apply with custom installment_date (digest excludes installment_date!)
    let fresh_digest = stale["plan"]["digest"].as_str().unwrap();
    let (app_st, applied) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_bank_reconciliations/apply",
        &seeded.token,
        Some(serde_json::json!({
            "return_cash_transaction_id": ret_id,
            "observed_net_cents": 52_500,
            "observed_on": "2027-05-10",
            "installment_date": "2027-06-15",
            "digest": fresh_digest
        })),
    )
    .await;
    assert_eq!(app_st, StatusCode::OK);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["plan"]["delta_cents"], 1_500);
    assert!(applied["investment_id"].as_i64().is_some());

    let (_, refreshed) = send_json(&app, "GET", &format!("/api/v1/piggy_banks/{pb_id}"), &seeded.token, None).await;
    assert_eq!(refreshed["return_total_price"], 52_500);
    assert_eq!(refreshed["return_remaining_cents"], 52_500);

    let inst_date: String = sqlx::query_scalar(
        "SELECT date::date::text FROM installments WHERE cash_transaction_id = $1 AND paid = false LIMIT 1",
    )
    .bind(ret_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inst_date, "2027-06-15");

    cleanup_user(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn investments_crud_period_default_and_filters() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let inv_type_id: i64 = sqlx::query_scalar(
        "INSERT INTO investment_types (investment_type_name_fallback, investment_type_code, built_in, created_at, updated_at) \
         VALUES ('CDB Test', 'cdb_test', false, NOW(), NOW()) RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let (types_st, types_json) =
        send_json(&app, "GET", "/api/v1/investment_types", &seeded.token, None).await;
    assert_eq!(types_st, StatusCode::OK);
    assert!(
        types_json
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"].as_i64() == Some(inv_type_id))
    );

    let (cr_st, created) = send_json(
        &app,
        "POST",
        "/api/v1/investments",
        &seeded.token,
        Some(serde_json::json!({
            "description": "CDB Liquidez",
            "date": "2026-03-10",
            "price": 100_000,
            "user_bank_account_id": seeded.bank_account_id,
            "investment_type_id": inv_type_id
        })),
    )
    .await;
    assert_eq!(cr_st, StatusCode::CREATED);
    let inv_id = created["id"].as_i64().unwrap();
    assert_eq!(created["month"], 3);
    assert_eq!(created["year"], 2026);

    let (cr_early_st, created_early) = send_json(
        &app,
        "POST",
        "/api/v1/investments",
        &seeded.token,
        Some(serde_json::json!({
            "description": "CDB Liquidez Antigo",
            "date": "2026-03-05",
            "price": 50_000,
            "user_bank_account_id": seeded.bank_account_id,
            "investment_type_id": inv_type_id
        })),
    )
    .await;
    assert_eq!(cr_early_st, StatusCode::CREATED);
    let early_inv_id = created_early["id"].as_i64().unwrap();

    let (idx_st, idx_json) = send_json(
        &app,
        "GET",
        &format!(
            "/api/v1/investments?use_default_period=true&search=Liquidez&user_bank_account_ids={}&investment_type_ids={}",
            seeded.bank_account_id, inv_type_id
        ),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(idx_st, StatusCode::OK);
    assert_eq!(idx_json["default_month_year"], 202_603);
    let items = idx_json["investments"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"].as_i64(), Some(early_inv_id));
    assert_eq!(items[1]["id"].as_i64(), Some(inv_id));
    assert_eq!(idx_json["total_filtered_cents"], 150_000);

    let (up_st, updated) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/investments/{inv_id}"),
        &seeded.token,
        Some(serde_json::json!({ "price": 125_000 })),
    )
    .await;
    assert_eq!(up_st, StatusCode::OK);
    assert_eq!(updated["price"], 125_000);

    let (del_st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/investments/{inv_id}"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(del_st, StatusCode::NO_CONTENT);
    let (del_early_st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/investments/{early_inv_id}"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(del_early_st, StatusCode::NO_CONTENT);

    cleanup_user(&pool, seeded.user_id).await;
    let _ = sqlx::query("DELETE FROM investment_types WHERE id = $1")
        .bind(inv_type_id)
        .execute(&pool)
        .await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn slice2_investment_positive_price_and_monthly_rollup_link() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let inv_type_id: i64 = sqlx::query_scalar(
        "SELECT id FROM investment_types WHERE investment_type_code = 'outros_cofrinho' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    // 1. Negative and zero prices are rejected with 422
    for bad_price in [0, -100] {
        let (st, body) = send_json(
            &app,
            "POST",
            "/api/v1/investments",
            &seeded.token,
            Some(serde_json::json!({
                "description": "Invalid",
                "date": "2026-12-10",
                "price": bad_price,
                "user_bank_account_id": seeded.bank_account_id,
                "investment_type_id": inv_type_id
            })),
        )
        .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error_key"], "invalid_price");
    }

    // 2. Two positive investments in the same month/account/type share one rollup CashTransaction
    let (st1, inv1) = send_json(
        &app,
        "POST",
        "/api/v1/investments",
        &seeded.token,
        Some(serde_json::json!({
            "description": "Yield 1",
            "date": "2026-12-10",
            "price": 100,
            "user_bank_account_id": seeded.bank_account_id,
            "investment_type_id": inv_type_id
        })),
    )
    .await;
    assert_eq!(st1, StatusCode::CREATED);
    let inv1_id = inv1["id"].as_i64().unwrap();
    let rollup_id = inv1["cash_transaction_id"]
        .as_i64()
        .expect("investment must link to monthly rollup cash_transaction");

    let (st2, inv2) = send_json(
        &app,
        "POST",
        "/api/v1/investments",
        &seeded.token,
        Some(serde_json::json!({
            "description": "Yield 2",
            "date": "2026-12-12",
            "price": 250,
            "user_bank_account_id": seeded.bank_account_id,
            "investment_type_id": inv_type_id
        })),
    )
    .await;
    assert_eq!(st2, StatusCode::CREATED);
    let inv2_id = inv2["id"].as_i64().unwrap();
    assert_eq!(inv2["cash_transaction_id"].as_i64(), Some(rollup_id));

    let (ct_price, ct_type, ct_comment): (i32, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT price, cash_transaction_type, comment FROM cash_transactions WHERE id = $1",
    )
    .bind(rollup_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ct_price, 350);
    assert_eq!(ct_type.as_deref(), Some("Investment"));
    assert_eq!(ct_comment.as_deref(), Some("Days: [10, 12]"));

    // 3. Updating price refreshes rollup; deleting both removes empty rollup
    let (up_bad, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/investments/{inv1_id}"),
        &seeded.token,
        Some(serde_json::json!({ "price": -50 })),
    )
    .await;
    assert_eq!(up_bad, StatusCode::UNPROCESSABLE_ENTITY);

    let (up_ok, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/investments/{inv1_id}"),
        &seeded.token,
        Some(serde_json::json!({ "price": 150 })),
    )
    .await;
    assert_eq!(up_ok, StatusCode::OK);
    let updated_price: i32 =
        sqlx::query_scalar("SELECT price FROM cash_transactions WHERE id = $1")
            .bind(rollup_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(updated_price, 400);

    let (del1, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/investments/{inv1_id}"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(del1, StatusCode::NO_CONTENT);
    let after_del1: i32 =
        sqlx::query_scalar("SELECT price FROM cash_transactions WHERE id = $1")
            .bind(rollup_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(after_del1, 250);

    let (del2, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/investments/{inv2_id}"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(del2, StatusCode::NO_CONTENT);
    let rollup_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE id = $1)")
            .bind(rollup_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!rollup_exists, "empty investment rollup should be removed");

    cleanup_user(&pool, seeded.user_id).await;
}
