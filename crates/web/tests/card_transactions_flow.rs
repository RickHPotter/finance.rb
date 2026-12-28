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
        "card-tx-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededCardTxUser {
    user_id: i64,
    credit_card_id: i64,
    prepaid_card_id: i64,
    card_advance_category_id: i64,
    token: String,
}

async fn seed_user_with_cards(pool: &PgPool, secret: &str) -> SeededCardTxUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("cardtx-{tag}@example.com"))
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

    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) \
         VALUES ($1, 777, NOW(), NOW()) RETURNING id",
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

    // Credit card: due day 10, closes 7 days before (3rd)
    let credit_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
             min_spend, credit_limit, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, $3, 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(format!("Credit-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let prepaid_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, $3, 'prepaid', true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(format!("Prepaid-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let card_advance_category_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'CARD ADVANCE', true, true, NOW(), NOW()) RETURNING id",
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

    SeededCardTxUser {
        user_id,
        credit_card_id,
        prepaid_card_id,
        card_advance_category_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM entity_transactions WHERE \
         (transactable_type = 'CardTransaction' AND transactable_id IN (SELECT id FROM card_transactions WHERE user_id = $1)) OR \
         (transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1))",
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

async fn post_json(app: &axum::Router, uri: &str, token: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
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

async fn patch_json(app: &axum::Router, uri: &str, token: &str, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder()
        .method("PATCH")
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));
    let body = if let Some(b) = body {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(b.to_string())
    } else {
        Body::empty()
    };
    let res = app.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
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

async fn delete_status(app: &axum::Router, uri: &str, token: &str) -> StatusCode {
    app.clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(uri)
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn credit_card_installments_project_invoices_and_accumulate_balances() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (status, created) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Laptop",
            "date": "2027-02-01",
            "price": -1000,
            "installments_count": 2,
            "paid": false
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["transaction"]["month"], 2);
    assert_eq!(created["transaction"]["year"], 2027);
    assert_eq!(created["installments"].as_array().unwrap().len(), 2);
    let feb_cash_id = created["installments"][0]["cash_transaction_id"]
        .as_i64()
        .unwrap();
    let mar_cash_id = created["installments"][1]["cash_transaction_id"]
        .as_i64()
        .unwrap();
    assert_ne!(feb_cash_id, mar_cash_id);

    let (status2, second) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Mouse",
            "date": "2027-02-02",
            "price": -250,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    assert_eq!(status2, StatusCode::CREATED);
    assert_eq!(second["installments"][0]["cash_transaction_id"], feb_cash_id);

    let (list_status, cash_body) =
        get_json(&app, "/api/v1/cash_transactions?year=2027&month=2", &seeded.token).await;
    assert_eq!(list_status, StatusCode::OK);
    let feb_invoice = cash_body["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == feb_cash_id)
        .unwrap();
    assert_eq!(feb_invoice["price"], -750);
    assert_eq!(feb_invoice["comment"], "Upfront: -250, Installments: -500");

    let (_, feb_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{feb_cash_id}"),
        &seeded.token,
    )
    .await;
    let feb_inst_id = feb_detail["installments"][0]["id"].as_i64().unwrap();
    let (pay_status, _) = patch_json(
        &app,
        &format!("/api/v1/cash_transactions/{feb_cash_id}/installments/{feb_inst_id}/toggle_paid"),
        &seeded.token,
        None,
    )
    .await;
    assert_eq!(pay_status, StatusCode::OK);

    let (late_status, late) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Keyboard",
            "date": "2027-02-02",
            "price": -300,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    assert_eq!(late_status, StatusCode::CREATED);
    assert_ne!(late["installments"][0]["cash_transaction_id"], feb_cash_id);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn noncredit_guards_and_jiraiya_04_card_safety_rules_hold() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (multi_status, multi_body) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.prepaid_card_id,
            "description": "Prepaid multi",
            "date": "2026-11-10",
            "price": -500,
            "installments_count": 2
        }),
    )
    .await;
    assert_eq!(multi_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(multi_body["error_key"], "noncredit_single_installment");

    let (adv_status, adv_body) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.prepaid_card_id,
            "description": "Prepaid advance",
            "date": "2026-11-10",
            "price": -500,
            "installments_count": 1,
            "category_ids": [seeded.card_advance_category_id]
        }),
    )
    .await;
    assert_eq!(adv_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(adv_body["error_key"], "noncredit_card_advance");

    let (ok_status, prepaid_body) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.prepaid_card_id,
            "description": "Lunch",
            "date": "2026-11-10",
            "price": -350,
            "installments_count": 1,
            "paid": true
        }),
    )
    .await;
    assert_eq!(ok_status, StatusCode::CREATED);
    let prepaid_tx_id = prepaid_body["transaction"]["id"].as_i64().unwrap();
    assert!(prepaid_body["installments"][0]["cash_transaction_id"].is_null());

    let (cross_status, cross_body) = patch_json(
        &app,
        &format!("/api/v1/card_transactions/{prepaid_tx_id}"),
        &seeded.token,
        Some(serde_json::json!({ "user_card_id": seeded.credit_card_id })),
    )
    .await;
    assert_eq!(cross_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(cross_body["error_key"], "cross_kind_card_change");

    assert_eq!(
        delete_status(
            &app,
            &format!("/api/v1/card_transactions/{prepaid_tx_id}"),
            &seeded.token
        )
        .await,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    assert_eq!(
        delete_status(
            &app,
            &format!("/api/v1/card_transactions/{prepaid_tx_id}?historical_correction_confirmation=true"),
            &seeded.token
        )
        .await,
        StatusCode::NO_CONTENT
    );

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn card_installment_index_filters_sorts_and_pay_in_advance() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_with_cards(&pool, &cfg.jwt_secret).await;
    let app = build_router(AppState::new(cfg, pool.clone()));

    let now_br = finance_domain::now_brasilia();
    let tx_date = now_br.date_naive().format("%Y-%m-%d").to_string();
    let (_, created) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Winter Flight",
            "comment": "Airport transfer note",
            "date": tx_date,
            "price": -12000,
            "installments_count": 2
        }),
    )
    .await;
    assert!(created["transaction"]["id"].is_number());

    // Default load returns default ref_month_year only (Jan 2027 open billing ref)
    let (def_status, def_body) = get_json(
        &app,
        &format!(
            "/api/v1/card_installments?user_card_id={}&search=transfer&sort=description&direction=asc",
            seeded.credit_card_id
        ),
        &seeded.token,
    )
    .await;
    assert_eq!(def_status, StatusCode::OK);
    assert!(def_body["default_month_year"].is_number());
    assert_eq!(def_body["active_month_years"].as_array().unwrap().len(), 1);
    assert_eq!(def_body["rows"].as_array().unwrap().len(), 1);

    // Comment search matches + all_month_years returns both installments with totals
    let (idx_status, idx_body) = get_json(
        &app,
        &format!(
            "/api/v1/card_installments?user_card_id={}&all_month_years=true&search=transfer&sort=description&direction=asc",
            seeded.credit_card_id
        ),
        &seeded.token,
    )
    .await;
    assert_eq!(idx_status, StatusCode::OK);
    assert_eq!(idx_body["rows"].as_array().unwrap().len(), 2);
    assert_eq!(idx_body["total_filtered_cents"], -12000);
    assert_eq!(idx_body["rows"][0]["transaction_price"], -12000);
    assert_eq!(idx_body["rows"][0]["price"], -6000);
    let windows = idx_body["pay_in_advance_windows"].as_array().unwrap();
    assert_ne!(windows.len(), 0);

    let win = &idx_body["pay_in_advance_windows"][0];
    let target_month = win["month"].as_i64().unwrap();
    let target_year = win["year"].as_i64().unwrap();
    let pay_date = win["default_date"].as_str().unwrap();

    // Pay card in advance creates compensating +2000 card tx and -2000 cash tx
    let (adv_status, adv_body) = post_json(
        &app,
        "/api/v1/card_transactions/pay_in_advance",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "month": target_month,
            "year": target_year,
            "date": pay_date,
            "price": 2000
        }),
    )
    .await;
    assert_eq!(adv_status, StatusCode::CREATED);
    assert_eq!(adv_body["transaction"]["price"], 2000);
    assert!(
        adv_body["transaction"]["description"]
            .as_str()
            .unwrap()
            .contains("CARD ADVANCE")
    );

    // Paying more than remaining bill total is rejected
    let (over_status, over_body) = post_json(
        &app,
        "/api/v1/card_transactions/pay_in_advance",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "month": target_month,
            "year": target_year,
            "date": pay_date,
            "price": 50_000
        }),
    )
    .await;
    assert_eq!(over_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(over_body["error_key"], "card_advance_exceeds_bill");

    // Paying more than 6 hours in the future is rejected
    let too_far = (now_br.naive_local() + chrono::Duration::hours(7))
        .format("%Y-%m-%dT%H:%M")
        .to_string();
    let (future_status, future_body) = post_json(
        &app,
        "/api/v1/card_transactions/pay_in_advance",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "month": target_month,
            "year": target_year,
            "date": too_far,
            "price": 1000
        }),
    )
    .await;
    assert_eq!(future_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(future_body["error_key"], "card_advance_future_date");

    // Cycle with a paid CARD ADVANCE blocks deleting transactions in that cycle
    let created_id = created["transaction"]["id"].as_i64().unwrap();
    let del_adv_cycle = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{created_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_adv_resp = app.clone().oneshot(del_adv_cycle).await.unwrap();
    assert_eq!(del_adv_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Card transaction linked to an exchange cash transaction cannot be deleted when exchange is paid,
    // and deletes cleanly (purging the exchange) when unpaid
    let ctx_id: i64 = sqlx::query_scalar("SELECT id FROM contexts WHERE user_id = $1 LIMIT 1")
        .bind(seeded.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let entity_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, active, created_at, updated_at) \
         VALUES ($1, 'Alice', true, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (_, ex_card) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Shared Dinner",
            "date": "2027-02-05",
            "price": -4000,
            "installments_count": 1,
            "entity_ids": [entity_id]
        }),
    )
    .await;
    let ex_card_id = ex_card["transaction"]["id"].as_i64().unwrap();
    let et_id: i64 = sqlx::query_scalar(
        "SELECT id FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 LIMIT 1",
    )
    .bind(ex_card_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ex_cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions (user_id, context_id, description, comment, date, month, year, starting_price, price, paid, imported, cash_transaction_type, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'Shared Dinner', '', '2027-02-05', 2, 2027, 2000, 2000, true, false, 'CashTransaction', 1, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.user_id)
    .bind(ctx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO installments (installment_type, cash_transaction_id, number, month, year, starting_price, price, paid, date, created_at, updated_at) \
         VALUES ('CashInstallment', $1, 1, 2, 2027, 2000, 2000, true, '2027-02-05', NOW(), NOW())",
    )
    .bind(ex_cash_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO exchanges (entity_transaction_id, cash_transaction_id, bound_type, exchange_type, number, starting_price, price, exchanges_count, date, month, year, created_at, updated_at) \
         VALUES ($1, $2, 'card_bound', 'monetary', 1, 2000, 2000, 1, '2027-02-05', 2, 2027, NOW(), NOW())",
    )
    .bind(et_id)
    .bind(ex_cash_id)
    .execute(&pool)
    .await
    .unwrap();

    let del_paid = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{ex_card_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_paid_resp = app.clone().oneshot(del_paid).await.unwrap();
    assert_eq!(del_paid_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    sqlx::query("UPDATE installments SET paid = false WHERE cash_transaction_id = $1")
        .bind(ex_cash_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE cash_transactions SET paid = false WHERE id = $1")
        .bind(ex_cash_id)
        .execute(&pool)
        .await
        .unwrap();

    let del_unpaid = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{ex_card_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_unpaid_resp = app.clone().oneshot(del_unpaid).await.unwrap();
    assert_eq!(del_unpaid_resp.status(), StatusCode::NO_CONTENT);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn parity_time_unpaid_default_custom_installments_and_chain_filter() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let today_br = finance_domain::now_brasilia().date_naive();
    let today_with_time = format!("{today_br}T16:02");

    // 1. Create a credit card transaction for today at 16:02 — installments default to unpaid and keep 16:02
    let (create_status, tx1) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Chain One",
            "date": today_with_time,
            "price": -1000,
            "installments_count": 1
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let tx1_id = tx1["transaction"]["id"].as_i64().unwrap();
    assert_eq!(tx1["transaction"]["paid"], false);
    assert_eq!(tx1["transaction"]["date"], today_with_time);
    assert_eq!(tx1["installments"].as_array().unwrap().len(), 1);
    assert_eq!(tx1["installments"][0]["paid"], false);
    assert!(
        tx1["installments"][0]["date"]
            .as_str()
            .unwrap()
            .ends_with("T16:02"),
        "expected installment time 16:02, got {}",
        tx1["installments"][0]["date"]
    );

    // 2. Expand 1 installment -> 2 installments with custom month/year/date/time/price
    let inst1_id = tx1["installments"][0]["id"].as_i64().unwrap();
    let inst1_month = tx1["installments"][0]["month"].as_i64().unwrap();
    let inst1_year = tx1["installments"][0]["year"].as_i64().unwrap();
    let (next_month, next_year) = if inst1_month == 12 {
        (1, inst1_year + 1)
    } else {
        (inst1_month + 1, inst1_year)
    };
    let next_date = format!("{next_year:04}-{next_month:02}-15T16:05");

    let (upd_status, updated) = patch_json(
        &app,
        &format!("/api/v1/card_transactions/{tx1_id}"),
        &seeded.token,
        Some(serde_json::json!({
            "installments": [
                {
                    "id": inst1_id,
                    "number": 1,
                    "date": today_with_time,
                    "month": inst1_month,
                    "year": inst1_year,
                    "price": -500
                },
                {
                    "number": 2,
                    "date": next_date,
                    "month": next_month,
                    "year": next_year,
                    "price": -500
                }
            ]
        })),
    )
    .await;
    assert_eq!(upd_status, StatusCode::OK);
    assert_eq!(updated["transaction"]["card_installments_count"], 2);
    let upd_insts = updated["installments"].as_array().unwrap();
    assert_eq!(upd_insts.len(), 2);
    assert_eq!(upd_insts[0]["price"], -500);
    assert_eq!(upd_insts[1]["price"], -500);
    assert_eq!(upd_insts[1]["month"], next_month);
    assert_eq!(upd_insts[1]["year"], next_year);
    assert!(upd_insts[1]["date"].as_str().unwrap().ends_with("T16:05"));
    assert!(upd_insts[1]["cash_transaction_id"].as_i64().is_some());

    // 3. Create a second transaction with 2 installments for today at 16:00 and verify chain filter
    let (_, tx2) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Chain Two",
            "date": format!("{today_br}T16:00"),
            "price": -2000,
            "installments_count": 2
        }),
    )
    .await;
    let tx2_id = tx2["transaction"]["id"].as_i64().unwrap();
    assert_eq!(tx2["installments"][0]["paid"], false);
    assert_eq!(tx2["installments"][1]["paid"], false);

    // Filter strictly by tx1_id
    let (_, filtered) = get_json(
        &app,
        &format!("/api/v1/card_installments?card_transaction_ids={tx1_id}"),
        &seeded.token,
    )
    .await;
    let rows = filtered["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r["card_transaction_id"] == tx1_id));

    // 4. Delete tx2 immediately — succeeds because installments defaulted to unpaid
    let del_tx2 = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{tx2_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_resp = app.clone().oneshot(del_tx2).await.unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn slice1_card_time_propagation_unaccent_search_and_reference_create_audit() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let today_br = finance_domain::now_brasilia().date_naive();
    let (status, created) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "CAFÉ & PÃO CENTRAL",
            "date": format!("{today_br}T10:15"),
            "price": -3000,
            "installments_count": 2
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tx_id = created["transaction"]["id"].as_i64().unwrap();

    // 1. Reference create audit was recorded for the billing reference
    let ref_create_audits: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_versions \
         WHERE owner_id = $1 AND item_type = 'Reference' AND event = 'create'",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(ref_create_audits >= 1, "expected Reference create audit");

    // 2. Unaccent search finds accented description
    let (_, search_body) = get_json(
        &app,
        "/api/v1/card_installments?all_month_years=true&search=cafe%20%26%20pao",
        &seeded.token,
    )
    .await;
    assert_eq!(search_body["rows"].as_array().unwrap().len(), 2);

    // 3. Updating header time without custom installments propagates HH:MM to installments
    let (upd_status, updated) = patch_json(
        &app,
        &format!("/api/v1/card_transactions/{tx_id}"),
        &seeded.token,
        Some(serde_json::json!({
            "date": format!("{today_br}T18:45")
        })),
    )
    .await;
    assert_eq!(upd_status, StatusCode::OK);
    for inst in updated["installments"].as_array().unwrap() {
        let dt = inst["date"].as_str().unwrap();
        assert!(
            dt.ends_with("T18:45"),
            "expected propagated time T18:45 on installment, got {dt}"
        );
    }

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn category_and_entity_rollups_stay_in_sync_for_exchange_card_tx_lifecycle() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let ex_cat_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'EXCHANGE', true, true, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ent_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, created_at, updated_at) \
         VALUES ($1, 'LALA', false, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // 1. Create CardTransaction with EXCHANGE category + entity + 2-installment exchange
    let (cr_status, created) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "99POP",
            "date": "2027-01-10T14:00",
            "price": -1600,
            "installments_count": 2,
            "category_ids": [ex_cat_id],
            "entity_ids": [ent_id]
        }),
    )
    .await;
    assert_eq!(cr_status, StatusCode::CREATED);
    let tx_id = created["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _ex_body) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": tx_id,
            "entity_id": ent_id,
            "price": 1600,
            "price_to_be_returned": 1600,
            "exchanges": [
                {
                    "bound_type": "card_bound",
                    "exchange_type": "monetary",
                    "price": 800,
                    "date": "2027-02-08",
                    "month": 2,
                    "year": 2027
                },
                {
                    "bound_type": "card_bound",
                    "exchange_type": "monetary",
                    "price": 800,
                    "date": "2027-03-08",
                    "month": 3,
                    "year": 2027
                }
            ]
        }),
    )
    .await;
    assert!(ex_status.is_success(), "expected exchange upsert success, got {ex_status}");

    // Check cached EXCHANGE category & entity card rollups
    let (cat_card_cnt, cat_card_tot): (i32, i32) = sqlx::query_as(
        "SELECT card_transactions_count, card_transactions_total FROM categories WHERE id = $1",
    )
    .bind(ex_cat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cat_card_cnt, cat_card_tot), (1, -1600));

    let (ret_cash_cnt, ret_cash_tot): (i32, i32) = sqlx::query_as(
        "SELECT cash_transactions_count, cash_transactions_total FROM categories \
         WHERE user_id = $1 AND category_name = 'EXCHANGE RETURN' LIMIT 1",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((ret_cash_cnt, ret_cash_tot), (2, 1600));

    let (ent_card_cnt, ent_card_tot, ent_cash_cnt, ent_cash_tot): (i32, i32, i32, i32) = sqlx::query_as(
        "SELECT card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total \
         FROM entities WHERE id = $1",
    )
    .bind(ent_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((ent_card_cnt, ent_card_tot), (1, -1600));
    assert_eq!((ent_cash_cnt, ent_cash_tot), (2, 1600));

    // 2. Delete CardTransaction -> all rollups return to 0
    let del_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{tx_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_resp = app.clone().oneshot(del_req).await.unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    let (cat_cnt_after, cat_tot_after): (i32, i32) = sqlx::query_as(
        "SELECT card_transactions_count, card_transactions_total FROM categories WHERE id = $1",
    )
    .bind(ex_cat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cat_cnt_after, cat_tot_after), (0, 0));

    let (ret_cnt_after, ret_tot_after): (i32, i32) = sqlx::query_as(
        "SELECT cash_transactions_count, cash_transactions_total FROM categories \
         WHERE user_id = $1 AND category_name = 'EXCHANGE RETURN' LIMIT 1",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((ret_cnt_after, ret_tot_after), (0, 0));

    let (ent_card_cnt_after, ent_card_tot_after, ent_cash_cnt_after, ent_cash_tot_after): (i32, i32, i32, i32) = sqlx::query_as(
        "SELECT card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total \
         FROM entities WHERE id = $1",
    )
    .bind(ent_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (ent_card_cnt_after, ent_card_tot_after, ent_cash_cnt_after, ent_cash_tot_after),
        (0, 0, 0, 0)
    );

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn card_tx_audits_projection_invoice_and_reference_with_brt_eod_and_mon_desc() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_user_with_cards(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (status, created) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Audit Invoice Check",
            "date": "2026-12-27T11:35",
            "price": -2000,
            "installments_count": 1
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tx_id = created["transaction"]["id"].as_i64().unwrap();
    let inv_cash_id = created["installments"][0]["cash_transaction_id"]
        .as_i64()
        .unwrap();

    // BUG-04 & BUG-05: invoice description uses MON <YY> and UTC timestamp is BRT 23:59:59 -> +1d 02:59:59
    let (inv_desc, inv_date): (String, chrono::NaiveDateTime) =
        sqlx::query_as("SELECT description, date FROM cash_transactions WHERE id = $1")
            .bind(inv_cash_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        inv_desc.contains(" - FEB <27> ]") || inv_desc.contains(" - JAN <27> ]"),
        "unexpected invoice description format: {inv_desc}"
    );
    assert_eq!(inv_date.format("%H:%M:%S").to_string(), "02:59:59");

    // BUG-06 & BUG-11: create_card_transaction op includes projection CashTransaction & CashInstallment with non-null item_subtype
    let create_op_id: uuid::Uuid = sqlx::query_scalar(
        "SELECT operation_id FROM audit_versions WHERE owner_id = $1 AND item_type = 'CardTransaction' AND item_id = $2 AND event = 'create' LIMIT 1",
    )
    .bind(seeded.user_id)
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let create_items: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT item_type, item_subtype FROM audit_versions WHERE operation_id = $1",
    )
    .bind(create_op_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(create_items.iter().all(|(_, sub)| sub.is_some()));
    assert!(create_items.iter().any(|(t, _)| t == "CashTransaction"));
    assert!(
        create_items
            .iter()
            .any(|(t, sub)| t == "Installment" && sub.as_deref() == Some("CashInstallment"))
    );
    assert!(create_items.iter().any(|(t, _)| t == "CategoryTransaction"));
    assert!(create_items.iter().any(|(t, _)| t == "EntityTransaction"));

    // Delete card transaction: BUG-06 & BUG-07 destroy audit includes invoice CashTransaction & non-null object_changes
    let del_req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{tx_id}"))
        .header("authorization", format!("Bearer {}", seeded.token))
        .body(Body::empty())
        .unwrap();
    let del_resp = app.clone().oneshot(del_req).await.unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    let del_op_id: uuid::Uuid = sqlx::query_scalar(
        "SELECT operation_id FROM audit_versions WHERE owner_id = $1 AND item_type = 'CardTransaction' AND item_id = $2 AND event = 'destroy' LIMIT 1",
    )
    .bind(seeded.user_id)
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let del_cash_chg: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT object_changes FROM audit_versions WHERE operation_id = $1 AND item_type = 'CashTransaction' AND item_id = $2 AND event = 'destroy' LIMIT 1",
    )
    .bind(del_op_id)
    .bind(inv_cash_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(del_cash_chg.is_some(), "expected non-null object_changes on invoice destroy");

    cleanup(&pool, seeded.user_id).await;
}
