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
        "budgets-analysis-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededBudgetUser {
    user_id: i64,
    credit_card_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededBudgetUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("budget-{tag}@example.com"))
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
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 999, NOW(), NOW()) RETURNING id",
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
         VALUES ($1, $2, $3, 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(format!("BudgetCard-{tag}"))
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

    SeededBudgetUser {
        user_id,
        credit_card_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM budget_categories WHERE budget_id IN (SELECT id FROM budgets WHERE user_id = $1)")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM budget_entities WHERE budget_id IN (SELECT id FROM budgets WHERE user_id = $1)")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM budgets WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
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

async fn seed_feb_transactions(
    app: &axum::Router,
    seeded: &SeededBudgetUser,
    food_id: i64,
    salary_id: i64,
    market_id: i64,
) {
    let (s_inc, _) = post_json(
        app,
        "/api/v1/cash_transactions",
        &seeded.token,
        serde_json::json!({
            "description": "Feb Payroll",
            "date": "2027-02-01",
            "price": 500_000,
            "installments_count": 1,
            "category_ids": [salary_id]
        }),
    )
    .await;
    assert_eq!(s_inc, StatusCode::CREATED);

    let (s_cash, _) = post_json(
        app,
        "/api/v1/cash_transactions",
        &seeded.token,
        serde_json::json!({
            "description": "Cash Groceries",
            "date": "2027-02-02",
            "price": -12_000,
            "installments_count": 1,
            "category_ids": [food_id],
            "entity_ids": [market_id]
        }),
    )
    .await;
    assert_eq!(s_cash, StatusCode::CREATED);

    let (s_card, _) = post_json(
        app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Card Groceries",
            "date": "2027-02-01",
            "price": -8000,
            "installments_count": 1,
            "category_ids": [food_id],
            "entity_ids": [market_id]
        }),
    )
    .await;
    assert_eq!(s_card, StatusCode::CREATED);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn budget_matching_uniqueness_and_monthly_analysis_work_end_to_end() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (cs1, cat_food) = post_json(
        &app,
        "/api/v1/categories",
        &seeded.token,
        serde_json::json!({ "category_name": "Groceries", "colour": "#22c55e" }),
    )
    .await;
    assert_eq!(cs1, StatusCode::CREATED);
    let food_id = cat_food["id"].as_i64().unwrap();

    let (cs2, cat_salary) = post_json(
        &app,
        "/api/v1/categories",
        &seeded.token,
        serde_json::json!({ "category_name": "Salary" }),
    )
    .await;
    assert_eq!(cs2, StatusCode::CREATED);
    let salary_id = cat_salary["id"].as_i64().unwrap();

    let (es1, ent_market) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.token,
        serde_json::json!({ "entity_name": "Supermarket" }),
    )
    .await;
    assert_eq!(es1, StatusCode::CREATED);
    let market_id = ent_market["id"].as_i64().unwrap();

    seed_feb_transactions(&app, &seeded, food_id, salary_id, market_id).await;

    let (bad_val_status, bad_val) = post_json(
        &app,
        "/api/v1/budgets",
        &seeded.token,
        serde_json::json!({
            "year": 2027,
            "month": 2,
            "value": 5000,
            "category_ids": [food_id]
        }),
    )
    .await;
    assert_eq!(bad_val_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_val["error_key"], "budget_value_must_be_non_positive");

    let (b_status, b_created) = post_json(
        &app,
        "/api/v1/budgets",
        &seeded.token,
        serde_json::json!({
            "year": 2027,
            "month": 2,
            "value": -50_000,
            "inclusive": true,
            "category_ids": [food_id],
            "entity_ids": [market_id]
        }),
    )
    .await;
    assert_eq!(b_status, StatusCode::CREATED);
    let created_budget = &b_created["budgets"][0];
    assert_eq!(created_budget["description"], "[ Groceries ] && ( Supermarket )");
    assert_eq!(created_budget["remaining_value"], -30_000);

    let (dup_status, _) = post_json(
        &app,
        "/api/v1/budgets",
        &seeded.token,
        serde_json::json!({
            "year": 2027,
            "month": 2,
            "value": -10_000,
            "inclusive": true,
            "category_ids": [food_id],
            "entity_ids": [market_id]
        }),
    )
    .await;
    assert_eq!(dup_status, StatusCode::CONFLICT);

    let (ma_status, ma_body) =
        get_json(&app, "/api/v1/monthly_analysis?month=2027-02", &seeded.token).await;
    assert_eq!(ma_status, StatusCode::OK);
    assert_eq!(ma_body["income"]["total"], 500_000);
    assert_eq!(ma_body["outcome"]["total"], 20_000);
    assert_eq!(ma_body["net"], 480_000);

    let (bal_status, bal_body) =
        get_json(&app, "/api/v1/balances/overview", &seeded.token).await;
    assert_eq!(bal_status, StatusCode::OK);
    let points = bal_body["points"].as_array().expect("balance points");
    assert_ne!(points.len(), 0);
    assert_eq!(points[0]["raw_month_year"], 202_702);

    // Default period summary & bulk update flow (C2)
    let (idx_status, idx_body) = get_json(
        &app,
        "/api/v1/budgets?use_default_period=true&search=Groceries",
        &seeded.token,
    )
    .await;
    assert_eq!(idx_status, StatusCode::OK);
    assert_eq!(
        idx_body["default_month_years"],
        serde_json::json!([202_702, 202_703])
    );
    assert_eq!(idx_body["budgets"].as_array().unwrap().len(), 1);
    let budget_id = idx_body["budgets"][0]["id"].as_i64().unwrap();
    assert_eq!(idx_body["budgets"][0]["categories"][0]["category_name"], "Groceries");

    let (bulk_status, bulk_body) = post_json(
        &app,
        "/api/v1/budgets/bulk",
        &seeded.token,
        serde_json::json!({ "ids": [budget_id], "action": "make_exclusive" }),
    )
    .await;
    assert_eq!(bulk_status, StatusCode::OK);
    assert_eq!(bulk_body["affected_count"], 1);

    // Verify bulk budget update recorded meaningful object_changes diff
    let bulk_changes: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT object_changes FROM audit_versions \
         WHERE owner_id = $1 AND item_type = 'Budget' AND item_id = $2 AND event = 'update' \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(seeded.user_id)
    .bind(budget_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let changes = bulk_changes.expect("expected object_changes on bulk budget update");
    assert_eq!(changes["inclusive"], serde_json::json!([true, false]));

    cleanup(&pool, seeded.user_id).await;
}
