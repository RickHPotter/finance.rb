use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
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
        "parity-invariants-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

struct SeededUser {
    user_id: i64,
    context_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("parity-inv-{tag}@example.com"))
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

    let token = issue_token(
        secret,
        user_id,
        Some(context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    SeededUser {
        user_id,
        context_id,
        token,
    }
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM piggy_banks WHERE source_cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM exchanges WHERE entity_transaction_id IN (SELECT id FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id = $1))",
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
        "DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM budget_categories WHERE budget_id IN (SELECT id FROM budgets WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM budget_entities WHERE budget_id IN (SELECT id FROM budgets WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM budgets WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_bank_accounts WHERE user_id = $1")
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
    let _ = sqlx::query(
        "DELETE FROM balances WHERE context_id IN (SELECT id FROM contexts WHERE user_id = $1)",
    )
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

async fn ensure_bank_and_card_ids(pool: &PgPool) -> (i64, i64) {
    let bank_id: i64 = match sqlx::query_scalar::<_, i64>("SELECT id FROM banks ORDER BY id ASC LIMIT 1")
        .fetch_optional(pool)
        .await
        .unwrap()
    {
        Some(id) => id,
        None => sqlx::query_scalar(
            "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ('Test Bank', 999, NOW(), NOW()) RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap(),
    };

    let card_id: i64 = match sqlx::query_scalar::<_, i64>("SELECT id FROM cards ORDER BY id ASC LIMIT 1")
        .fetch_optional(pool)
        .await
        .unwrap()
    {
        Some(id) => id,
        None => sqlx::query_scalar(
            "INSERT INTO cards (card_name, bank_id, created_at, updated_at) VALUES ('Test Card', $1, NOW(), NOW()) RETURNING id",
        )
        .bind(bank_id)
        .fetch_one(pool)
        .await
        .unwrap(),
    };

    (bank_id, card_id)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cross_user_isolation_and_archived_context_read_only_guards() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to postgres");
    let user_a = seed_user(&pool, &config.jwt_secret).await;
    let user_b = seed_user(&pool, &config.jwt_secret).await;
    let (bank_id, _) = ensure_bank_and_card_ids(&pool).await;
    let app = build_router(AppState::new(config.clone(), pool.clone()));

    let cat_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'PRIVATE CAT', false, true, '#112233', 'automatic', 0, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_a.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let ent_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, avatar_name, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'PRIVATE ENT', false, true, 'user.png', 0, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_a.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let bank_acc_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_bank_accounts (user_id, bank_id, user_bank_account_name, active, balance, created_at, updated_at) \
         VALUES ($1, $2, 'Private Checking', true, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user_a.user_id)
    .bind(bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let budget_id: i64 = sqlx::query_scalar(
        "INSERT INTO budgets (user_id, context_id, description, month, year, starting_value, value, remaining_value, \
             inclusive, first_installment_only, active, created_at, updated_at) \
         VALUES ($1, $2, 'Private Budget', 1, 2027, -10000, -10000, -10000, false, false, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_a.user_id)
    .bind(user_a.context_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let cash_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/cash_transactions")
                .header(AUTHORIZATION, format!("Bearer {}", user_a.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "description": "Private Cash",
                        "date": "2027-01-10",
                        "price": -2500,
                        "installments_count": 1,
                        "paid": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cash_resp.status(), StatusCode::CREATED);
    let cash_id = json_body(cash_resp).await["transaction"]["id"].as_i64().unwrap();

    for (method, uri) in [
        ("GET", format!("/api/v1/cash_transactions/{cash_id}")),
        ("DELETE", format!("/api/v1/cash_transactions/{cash_id}")),
        ("GET", format!("/api/v1/budgets/{budget_id}")),
        ("DELETE", format!("/api/v1/budgets/{budget_id}")),
        ("GET", format!("/api/v1/categories/{cat_id}")),
        ("DELETE", format!("/api/v1/categories/{cat_id}")),
        ("GET", format!("/api/v1/entities/{ent_id}")),
        ("DELETE", format!("/api/v1/entities/{ent_id}")),
        ("DELETE", format!("/api/v1/user_bank_accounts/{bank_acc_id}")),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(&uri)
                    .header(AUTHORIZATION, format!("Bearer {}", user_b.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "expected 404 for User B {method} {uri}, got {}",
            resp.status()
        );
    }

    let archived_ctx_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, scenario_key, archived_at, created_at, updated_at) \
         VALUES ($1, 'Archived', false, $2, NOW(), NOW(), NOW()) RETURNING id",
    )
    .bind(user_a.user_id)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(&pool)
    .await
    .unwrap();

    for (uri, body) in [
        (
            "/api/v1/cash_transactions",
            json!({
                "description": "Blocked Cash",
                "date": "2027-01-10",
                "price": -1000,
                "installments_count": 1
            }),
        ),
        (
            "/api/v1/budgets",
            json!({
                "year": 2027,
                "month": 1,
                "value": -10000
            }),
        ),
        (
            "/api/v1/subscriptions",
            json!({
                "description": "Blocked Sub",
                "subscription_kind": "expense",
                "status": "active"
            }),
        ),
        ("/api/v1/health_check/repair_all", json!({})),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header(AUTHORIZATION, format!("Bearer {}", user_a.token))
                    .header("X-Context-Id", archived_ctx_id.to_string())
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            resp.status().is_client_error(),
            "expected 4xx for archived context write POST {uri}, got {}",
            resp.status()
        );
    }

    cleanup_user(&pool, user_a.user_id).await;
    cleanup_user(&pool, user_b.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn paid_history_guards_noncredit_installment_guard_and_builtin_protection() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to postgres");
    let user = seed_user(&pool, &config.jwt_secret).await;
    let (bank_id, card_id) = ensure_bank_and_card_ids(&pool).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let cash_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/cash_transactions")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "description": "Paid Cash Guard",
                        "date": "2026-01-10",
                        "price": -3000,
                        "installments_count": 1,
                        "paid": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cash_resp.status(), StatusCode::CREATED);
    let cash_id = json_body(cash_resp).await["transaction"]["id"].as_i64().unwrap();

    let blocked_del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/cash_transactions/{cash_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked_del.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let confirmed_del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!(
                    "/api/v1/cash_transactions/{cash_id}?historical_correction_confirmation=true"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(confirmed_del.status(), StatusCode::NO_CONTENT);

    let bank_acc_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_bank_accounts (user_id, bank_id, user_bank_account_name, active, balance, created_at, updated_at) \
         VALUES ($1, $2, 'Debit Checking', true, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user.user_id)
    .bind(bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let debit_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards (user_id, card_id, user_card_name, card_kind, user_bank_account_id, active, created_at, updated_at) \
         VALUES ($1, $2, 'Debit Card', 'debit', $3, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user.user_id)
    .bind(card_id)
    .bind(bank_acc_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let debit_inst_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/card_transactions")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "user_card_id": debit_card_id,
                        "description": "Invalid Debit Installments",
                        "date": "2027-01-10",
                        "price": -3000,
                        "installments_count": 3
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(debit_inst_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let builtin_cat_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'EXCHANGE', true, true, '#112233', 'automatic', 0, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let del_builtin = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/categories/{builtin_cat_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_builtin.status(), StatusCode::UNPROCESSABLE_ENTITY);

    cleanup_user(&pool, user.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn health_check_detects_and_repairs_exchange_trio_exchange_return_and_piggy_bank_via_repair_all()
{
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to postgres");
    let user = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let _exchange_return_cat: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'EXCHANGE RETURN', true, true, '#224466', 'automatic', 0, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let ex_ret_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions (user_id, context_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_transaction_type, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'Missing Cat Return', '2027-01-10 12:00:00', 1, 2027, 5000, 5000, false, false, 'ExchangeReturn', 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user.user_id)
    .bind(user.context_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let ent_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, avatar_name, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'Friend', false, true, 'user.png', 0, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(user.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, \
             price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 99999, 99, 100.0, NOW(), NOW())",
    )
    .bind(ent_id)
    .bind(ex_ret_tx_id)
    .execute(&pool)
    .await
    .unwrap();

    let pb_src_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions (user_id, context_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'PB Src', '2027-01-01 12:00:00', 1, 2027, -10000, -10000, true, false, 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user.user_id)
    .bind(user.context_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let pb_ret_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions (user_id, context_id, description, date, month, year, starting_price, price, \
             paid, imported, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'PB Ret', '2027-02-01 12:00:00', 2, 2027, 10500, 10500, false, false, 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user.user_id)
    .bind(user.context_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO piggy_banks (source_cash_transaction_id, return_cash_transaction_id, return_date, return_price, created_at, updated_at) \
         VALUES ($1, $2, '2027-02-01 12:00:00', 10000, NOW(), NOW())",
    )
    .bind(pb_src_id)
    .bind(pb_ret_id)
    .execute(&pool)
    .await
    .unwrap();

    let before_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health_check/diagnostics")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(before_resp.status(), StatusCode::OK);
    let before = json_body(before_resp).await;
    for key in ["exchange_trio", "exchange_return", "piggy_bank"] {
        let item = before["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"] == key)
            .unwrap();
        assert!(
            item["issues_count"].as_u64().unwrap_or(0) >= 1,
            "expected findings for {key}, got {item}"
        );
    }

    let repair_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/health_check/repair_all")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(repair_resp.status(), StatusCode::OK);
    let repaired = json_body(repair_resp).await;
    assert!(repaired["total_repaired"].as_u64().unwrap_or(0) >= 3);

    let after_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health_check/diagnostics")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_resp.status(), StatusCode::OK);
    let after = json_body(after_resp).await;
    assert_eq!(after["total_findings"].as_u64(), Some(0));

    cleanup_user(&pool, user.user_id).await;
}
