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
    vars.insert("JWT_SECRET".to_owned(), "data-crud-flow-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build AppConfig")
}

struct Seed {
    user_id: i64,
    bank_id: i64,
    card_id: i64,
    token: String,
}

async fn seed(pool: &PgPool, secret: &str) -> Seed {
    let tag = Uuid::new_v4();
    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, 888, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Itau-{tag}"))
    .fetch_one(pool)
    .await
    .unwrap();

    let card_id: i64 = sqlx::query_scalar(
        "INSERT INTO cards (card_name, bank_id, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("Nu-{tag}"))
    .bind(bank_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("dc-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let ctx_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::minutes(15))
        .unwrap();

    Seed {
        user_id,
        bank_id,
        card_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, s: &Seed) {
    for q in [
        "DELETE FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id = $1)",
        "DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id = $1)",
        "DELETE FROM cash_installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
        "DELETE FROM cash_transactions WHERE user_id = $1",
        "DELETE FROM card_installments WHERE card_transaction_id IN (SELECT id FROM card_transactions WHERE user_id = $1)",
        "DELETE FROM card_transactions WHERE user_id = $1",
        "DELETE FROM \"references\" WHERE user_card_id IN (SELECT id FROM user_cards WHERE user_id = $1)",
        "DELETE FROM user_cards WHERE user_id = $1",
        "DELETE FROM user_bank_accounts WHERE user_id = $1",
        "DELETE FROM entities WHERE user_id = $1",
        "DELETE FROM categories WHERE user_id = $1",
        "DELETE FROM audit_versions WHERE owner_id = $1",
        "DELETE FROM audit_operations WHERE actor_id = $1",
        "DELETE FROM contexts WHERE user_id = $1",
        "DELETE FROM users WHERE id = $1",
    ] {
        let _ = sqlx::query(q).bind(s.user_id).execute(pool).await;
    }
    let _ = sqlx::query("DELETE FROM cards WHERE id = $1").bind(s.card_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM banks WHERE id = $1").bind(s.bank_id).execute(pool).await;
}

async fn call_json(
    app: &axum::Router,
    method: &str,
    uri: &str,
    auth: &str,
    body: Option<String>,
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, auth)
        .header(CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, Body::from))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let val = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, val)
}

async fn setup_accounts_cards_and_txs(
    app: &axum::Router,
    s: &Seed,
    auth: &str,
) -> (i64, i64, i64, i64, i64) {
    let (st, acc_created) = call_json(
        app,
        "POST",
        "/api/v1/user_bank_accounts",
        auth,
        Some(format!(
            r#"{{"bank_id":{},"name":"Checking","agency_number":123,"account_number":4567}}"#,
            s.bank_id
        )),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let acc_id = acc_created["id"].as_i64().unwrap();

    let (st_upd, acc_upd) = call_json(
        app,
        "PATCH",
        &format!("/api/v1/user_bank_accounts/{acc_id}"),
        auth,
        Some(r#"{"name":"Checking Updated","agency_number":999}"#.to_owned()),
    )
    .await;
    assert_eq!(st_upd, StatusCode::OK);
    assert_eq!(acc_upd["name"], "Checking Updated");
    assert_eq!(acc_upd["agency_number"], 999);
    assert!(acc_upd["bank_name"].as_str().unwrap().starts_with("Itau-"));

    let (st_c, card_body) = call_json(
        app,
        "POST",
        "/api/v1/user_cards",
        auth,
        Some(format!(
            r#"{{"card_id":{},"name":"Black","card_kind":"credit","due_date_day":10,"days_until_due_date":7,"min_spend":0,"credit_limit":500000}}"#,
            s.card_id
        )),
    )
    .await;
    assert_eq!(st_c, StatusCode::CREATED);
    assert!(card_body["current_due_date"].is_string());
    assert!(card_body["current_closing_date"].is_string());
    let user_card_id = card_body["id"].as_i64().unwrap();

    let (_, cat) = call_json(
        app,
        "POST",
        "/api/v1/categories",
        auth,
        Some(r#"{"category_name":"Dining"}"#.to_owned()),
    )
    .await;
    let cat_id = cat["id"].as_i64().unwrap();

    let (_, e1) = call_json(
        app,
        "POST",
        "/api/v1/entities",
        auth,
        Some(r#"{"entity_name":"Cafe Old"}"#.to_owned()),
    )
    .await;
    let e1_id = e1["id"].as_i64().unwrap();

    let (_, e2) = call_json(
        app,
        "POST",
        "/api/v1/entities",
        auth,
        Some(r#"{"entity_name":"Cafe New"}"#.to_owned()),
    )
    .await;
    let e2_id = e2["id"].as_i64().unwrap();

    call_json(
        app,
        "POST",
        "/api/v1/cash_transactions",
        auth,
        Some(format!(
            r#"{{"description":"Salary","date":"2027-02-01","price":10000,"paid":true,"user_bank_account_id":{acc_id}}}"#
        )),
    )
    .await;
    call_json(
        app,
        "POST",
        "/api/v1/cash_transactions",
        auth,
        Some(format!(
            r#"{{"description":"Coffee","date":"2027-02-02","price":-2500,"paid":true,"user_bank_account_id":{acc_id},"category_ids":[{cat_id}],"entity_ids":[{e1_id}]}}"#
        )),
    )
    .await;
    call_json(
        app,
        "POST",
        "/api/v1/card_transactions",
        auth,
        Some(format!(
            r#"{{"user_card_id":{user_card_id},"description":"Card Lunch","date":"2027-02-03","price":-4000,"category_ids":[{cat_id}],"entity_ids":[{e1_id}]}}"#
        )),
    )
    .await;

    (acc_id, cat_id, e1_id, e2_id, user_card_id)
}

#[tokio::test]
async fn data_group_a_crud_merge_and_ledger_filters_end_to_end() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let s = seed(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config.clone(), pool.clone()));
    let auth = format!("Bearer {}", s.token);

    let (acc_id, cat_id, e1_id, e2_id, _card_id) =
        setup_accounts_cards_and_txs(&app, &s, &auth).await;

    let (_, show_acc) = call_json(
        &app,
        "GET",
        &format!("/api/v1/user_bank_accounts/{acc_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(show_acc["income_total"], 10000);
    assert_eq!(show_acc["outcome_total"], -2500);

    let (del_status, _) = call_json(
        &app,
        "DELETE",
        &format!("/api/v1/user_bank_accounts/{acc_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(del_status, StatusCode::CONFLICT);

    let (_, cash_filtered) = call_json(
        &app,
        "GET",
        &format!(
            "/api/v1/cash_transactions?category_id={cat_id}&entity_id={e1_id}&user_bank_account_id={acc_id}"
        ),
        &auth,
        None,
    )
    .await;
    assert_eq!(cash_filtered["transactions"].as_array().unwrap().len(), 1);

    let (_, card_filtered) = call_json(
        &app,
        "GET",
        &format!("/api/v1/card_transactions?category_id={cat_id}&entity_id={e1_id}"),
        &auth,
        None,
    )
    .await;
    assert_eq!(card_filtered["transactions"].as_array().unwrap().len(), 1);

    let (_, prev) = call_json(
        &app,
        "POST",
        &format!("/api/v1/entities/{e1_id}/merge/preview"),
        &auth,
        Some(format!(r#"{{"destination_id":{e2_id}}}"#)),
    )
    .await;
    assert_eq!(prev["outcome"], "eligible");
    let digest = prev["digest"].as_str().unwrap();

    let (apply_st, apply_body) = call_json(
        &app,
        "POST",
        &format!("/api/v1/entities/{e1_id}/merge"),
        &auth,
        Some(format!(
            r#"{{"destination_id":{e2_id},"digest":"{digest}","confirmed":true}}"#
        )),
    )
    .await;
    assert_eq!(apply_st, StatusCode::OK, "apply failed: {apply_body:?}");
    assert_eq!(apply_body["status"], "applied");

    let (_, show_e2) = call_json(&app, "GET", &format!("/api/v1/entities/{e2_id}"), &auth, None).await;
    assert_eq!(show_e2["cash_transactions_count"], 1);
    assert_eq!(show_e2["card_transactions_count"], 1);

    cleanup(&pool, &s).await;
}
