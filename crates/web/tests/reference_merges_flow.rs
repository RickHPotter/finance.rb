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
        "ref-merge-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededRefUser {
    user_id: i64,
    credit_card_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededRefUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("refmerge-{tag}@example.com"))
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
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 888, NOW(), NOW()) RETURNING id",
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
    .bind(format!("MergeCard-{tag}"))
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

    SeededRefUser {
        user_id,
        credit_card_id,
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
async fn combine_into_target_merges_adjacent_bills_and_preserves_closing_date() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // Feb 2027 purchase (-400) + Mar 2027 purchase (-600)
    let (s1, _) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Feb item",
            "date": "2027-02-01",
            "price": -400,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    assert_eq!(s1, StatusCode::CREATED);

    let (s2, _) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Mar item",
            "date": "2027-03-01",
            "price": -600,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    assert_eq!(s2, StatusCode::CREATED);

    // Non-adjacent merge rejected
    let (bad_status, bad_body) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 2,
            "source_year": 2027,
            "target_month": 4,
            "target_year": 2027,
            "merge_mode": "combine_into_target"
        }),
    )
    .await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_body["error_key"], "not_adjacent");

    // Combine Feb -> Mar
    let (ok_status, merged) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 2,
            "source_year": 2027,
            "target_month": 3,
            "target_year": 2027,
            "merge_mode": "combine_into_target"
        }),
    )
    .await;
    assert_eq!(ok_status, StatusCode::OK);
    assert_eq!(merged["moved_installments_count"], 1);
    assert_eq!(merged["target_reference"]["month"], 3);
    assert_eq!(merged["target_reference"]["reference_closing_date"], "2027-02-03");

    let (_, cash_list) = get_json(&app, "/api/v1/cash_transactions?year=2027", &seeded.token).await;
    let txs = cash_list["transactions"].as_array().unwrap();
    assert_eq!(txs.len(), 1);
    assert_eq!(txs[0]["month"], 3);
    assert_eq!(txs[0]["price"], -1000);

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
async fn reallocate_installments_cascades_forward_and_guards_paid_history() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // 2-installment purchase spanning Feb & Mar 2027
    let (s1, card_tx) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Two months",
            "date": "2027-02-01",
            "price": -1000,
            "installments_count": 2,
            "paid": false
        }),
    )
    .await;
    assert_eq!(s1, StatusCode::CREATED);
    let card_tx_id = card_tx["transaction"]["id"].as_i64().unwrap();
    let inst1_id = card_tx["installments"][0]["id"].as_i64().unwrap();

    // Backward shift rejected in reallocate_installments mode
    let (back_status, back_body) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 3,
            "source_year": 2027,
            "target_month": 2,
            "target_year": 2027,
            "merge_mode": "reallocate_installments"
        }),
    )
    .await;
    assert_eq!(back_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(back_body["error_key"], "not_forward_adjacent");

    // Forward shift Feb -> Mar cascades Feb->Mar and Mar->Apr
    let (ok_status, shifted) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 2,
            "source_year": 2027,
            "target_month": 3,
            "target_year": 2027,
            "merge_mode": "reallocate_installments"
        }),
    )
    .await;
    assert_eq!(ok_status, StatusCode::OK);
    assert_eq!(shifted["moved_installments_count"], 2);

    let (_, detail) = get_json(&app, &format!("/api/v1/card_transactions/{card_tx_id}"), &seeded.token).await;
    assert_eq!(detail["transaction"]["month"], 3);
    assert_eq!(detail["installments"][0]["month"], 3);
    assert_eq!(detail["installments"][1]["month"], 4);

    // Mark inst1 paid, seed Apr ref if missing, then try shifting Mar -> Apr -> blocked by paid installment!
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/card_transactions/{card_tx_id}/installments/{inst1_id}/toggle_paid"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let (paid_status, paid_body) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 3,
            "source_year": 2027,
            "target_month": 4,
            "target_year": 2027,
            "merge_mode": "reallocate_installments"
        }),
    )
    .await;
    assert_eq!(paid_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(paid_body["error_key"], "paid_installments_locked");

    cleanup(&pool, seeded.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn reference_merge_and_update_shift_card_bound_exchanges_and_record_full_audits() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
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

    // Create 2-installment card tx in Feb & Mar 2027 with card_bound exchanges for LALA
    let (s1, card_tx) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Shared Purchase",
            "date": "2027-02-01",
            "price": -1000,
            "installments_count": 2,
            "paid": false,
            "category_ids": [ex_cat_id],
            "entity_ids": [ent_id]
        }),
    )
    .await;
    assert_eq!(s1, StatusCode::CREATED);
    let card_tx_id = card_tx["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": card_tx_id,
            "entity_id": ent_id,
            "price": -1000,
            "price_to_be_returned": 1000,
            "exchanges": [
                {
                    "bound_type": "card_bound",
                    "exchange_type": "monetary",
                    "price": 500,
                    "date": "2027-02-10",
                    "month": 2,
                    "year": 2027
                },
                {
                    "bound_type": "card_bound",
                    "exchange_type": "monetary",
                    "price": 500,
                    "date": "2027-03-10",
                    "month": 3,
                    "year": 2027
                }
            ]
        }),
    )
    .await;
    assert!(ex_status.is_success(), "expected exchange upsert success, got {ex_status}");

    // Also add a standalone exchange in Feb 2027 on a separate card tx — must NOT move on merge
    let (s_st, st_tx) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.token,
        serde_json::json!({
            "user_card_id": seeded.credit_card_id,
            "description": "Standalone Exchange",
            "date": "2027-02-02",
            "price": -300,
            "installments_count": 1,
            "paid": false,
            "category_ids": [ex_cat_id],
            "entity_ids": [ent_id]
        }),
    )
    .await;
    assert_eq!(s_st, StatusCode::CREATED);
    let st_tx_id = st_tx["transaction"]["id"].as_i64().unwrap();
    let (standalone_ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": st_tx_id,
            "entity_id": ent_id,
            "price": -300,
            "price_to_be_returned": 300,
            "exchanges": [
                {
                    "bound_type": "standalone",
                    "exchange_type": "monetary",
                    "price": 300,
                    "date": "2027-02-15",
                    "month": 2,
                    "year": 2027
                }
            ]
        }),
    )
    .await;
    assert!(standalone_ex_status.is_success(), "expected standalone exchange upsert success, got {standalone_ex_status}");

    // Reallocate Feb -> Mar: cascades Feb->Mar and Mar->Apr for BOTH CardInstallment and card_bound Exchanges
    let (ok_status, merged) = post_json(
        &app,
        &format!("/api/v1/user_cards/{}/references/merge", seeded.credit_card_id),
        &seeded.token,
        serde_json::json!({
            "source_month": 2,
            "source_year": 2027,
            "target_month": 3,
            "target_year": 2027,
            "merge_mode": "reallocate_installments"
        }),
    )
    .await;
    assert_eq!(ok_status, StatusCode::OK);
    let mar_ref_id = merged["target_reference"]["id"].as_i64().unwrap();

    // Verify card_bound exchanges shifted to Mar & Apr while standalone stayed in Feb
    let ex_months: Vec<(String, i32, i32)> = sqlx::query_as(
        "SELECT e.bound_type, e.year, e.month \
         FROM exchanges e \
         JOIN entity_transactions et ON et.id = e.entity_transaction_id \
         JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND et.transactable_id = ct.id \
         WHERE ct.user_card_id = $1 \
         ORDER BY e.bound_type ASC, e.year ASC, e.month ASC",
    )
    .bind(seeded.credit_card_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        ex_months,
        vec![
            ("card_bound".to_owned(), 2027, 3),
            ("card_bound".to_owned(), 2027, 4),
            ("standalone".to_owned(), 2027, 2),
        ]
    );

    // Verify full graph audit with reference_merge_mode metadata
    let (op_id, op_meta): (uuid::Uuid, serde_json::Value) = sqlx::query_as(
        "SELECT id, metadata FROM audit_operations \
         WHERE actor_id = $1 AND metadata->>'reference_merge_mode' = 'reallocate_installments' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(seeded.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(op_meta["user_card_id"], seeded.credit_card_id);
    assert_eq!(op_meta["source_reference"], "2027-02-01");
    assert_eq!(op_meta["target_reference"], "2027-03-01");

    let item_types: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT item_type FROM audit_versions WHERE operation_id = $1",
    )
    .bind(op_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    for expected in ["Reference", "Installment", "Exchange", "CashTransaction"] {
        assert!(
            item_types.iter().any(|t| t == expected),
            "expected {expected} in merge audit_versions, got {item_types:?}"
        );
    }

    // PATCH Mar reference due date to 2027-03-18 -> updates BOTH CARD PAYMENT and EXCHANGE RETURN dates + audits diff
    let patch_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/user_cards/{}/references/{mar_ref_id}",
                    seeded.credit_card_id
                ))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "reference_closing_date": "2027-02-12",
                        "reference_date": "2027-03-18"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_res.status(), StatusCode::OK);

    let updated_dates: Vec<(String, chrono::NaiveDateTime)> = sqlx::query_as(
        "SELECT cash_transaction_type, date FROM cash_transactions \
         WHERE user_id = $1 AND user_card_id = $2 AND year = 2027 AND month = 3 \
         ORDER BY cash_transaction_type ASC",
    )
    .bind(seeded.user_id)
    .bind(seeded.credit_card_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(updated_dates.len(), 2);
    for (_, dt) in updated_dates {
        assert_eq!(dt.format("%Y-%m-%d %H:%M:%S").to_string(), "2027-03-19 02:59:59");
    }

    let ref_chg: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT object_changes FROM audit_versions \
         WHERE owner_id = $1 AND item_type = 'Reference' AND item_id = $2 AND event = 'update' \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(seeded.user_id)
    .bind(mar_ref_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(ref_chg.is_some_and(|c| c["reference_date"].is_array()));

    cleanup(&pool, seeded.user_id).await;
}
