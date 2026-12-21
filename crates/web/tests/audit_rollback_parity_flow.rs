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
    vars.insert("JWT_SECRET".to_owned(), "audit-rb-parity-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: &str,
    payload: Option<Value>,
) -> (StatusCode, Value) {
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
    let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, parsed)
}

async fn seed_user_env(pool: &PgPool, secret: &str) -> (i64, i64, i64, i64, i64, String) {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("arb-{tag}@example.com"))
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

    let bank_id: i64 = match sqlx::query_scalar("SELECT id FROM banks ORDER BY id ASC LIMIT 1")
        .fetch_optional(pool)
        .await
        .unwrap()
    {
        Some(id) => id,
        None => sqlx::query_scalar(
            "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) \
             VALUES ($1, 999, NOW(), NOW()) RETURNING id",
        )
        .bind(format!("Bank-{tag}"))
        .fetch_one(pool)
        .await
        .unwrap(),
    };

    let card_id: i64 = match sqlx::query_scalar("SELECT id FROM cards ORDER BY id ASC LIMIT 1")
        .fetch_optional(pool)
        .await
        .unwrap()
    {
        Some(id) => id,
        None => sqlx::query_scalar(
            "INSERT INTO cards (card_name, bank_id, created_at, updated_at) \
             VALUES ($1, $2, NOW(), NOW()) RETURNING id",
        )
        .bind(format!("Card-{tag}"))
        .bind(bank_id)
        .fetch_one(pool)
        .await
        .unwrap(),
    };

    let inv_type_id: i64 =
        match sqlx::query_scalar("SELECT id FROM investment_types ORDER BY id ASC LIMIT 1")
            .fetch_optional(pool)
            .await
            .unwrap()
        {
            Some(id) => id,
            None => sqlx::query_scalar(
                "INSERT INTO investment_types (investment_type_name_fallback, built_in, created_at, updated_at) \
                 VALUES ($1, false, NOW(), NOW()) RETURNING id",
            )
            .bind(format!("InvType-{tag}"))
            .fetch_one(pool)
            .await
            .unwrap(),
        };

    // Ensure built-in CARD PAYMENT category & entity exist for credit card projection
    let _: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, created_at, updated_at) \
         VALUES ($1, 'CARD PAYMENT', true, true, '#94a3b8', NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token =
        issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::hours(1)).unwrap();
    (user_id, ctx_id, bank_id, card_id, inv_type_id, token)
}

async fn find_latest_op_id(app: &axum::Router, token: &str, action: &str) -> String {
    let (_, ops_res) = send_json(app, "GET", "/api/v1/audit_operations?limit=200", token, None).await;
    ops_res["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["metadata"]["action"] == action)
        .unwrap_or_else(|| panic!("missing audit op for action '{action}'"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn preview_op(app: &axum::Router, token: &str, op_id: &str) -> Value {
    let (st, body) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{op_id}/rollback/preview"),
        token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "preview failed for {op_id}: {body}");
    body
}

async fn execute_rb(app: &axum::Router, token: &str, op_id: &str, digest: &str) -> (StatusCode, Value) {
    send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{op_id}/rollback"),
        token,
        Some(json!({ "preview_digest": digest })),
    )
    .await
}

async fn assert_rb_applies(app: &axum::Router, token: &str, op_id: &str, label: &str) -> String {
    let prev = preview_op(app, token, op_id).await;
    assert_eq!(
        prev["state"], "previewable",
        "{label} expected previewable, got: {prev}"
    );
    let digest = prev["preview_digest"].as_str().unwrap();
    let (st, res) = execute_rb(app, token, op_id, digest).await;
    assert_eq!(st, StatusCode::OK, "{label} rollback status: {res}");
    assert_eq!(res["status"], "applied", "{label} rollback result: {res}");
    res["rollback_operation_id"].as_str().unwrap().to_owned()
}

async fn assert_rb_conflicted(app: &axum::Router, token: &str, op_id: &str, label: &str) {
    let prev = preview_op(app, token, op_id).await;
    assert_eq!(
        prev["state"], "conflicted",
        "{label} expected conflicted, got: {prev}"
    );
    let digest = prev["preview_digest"].as_str().unwrap();
    let (st, res) = execute_rb(app, token, op_id, digest).await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "{label} expected 409 Conflict, got {st}: {res}"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn data_crud_full_audit_and_rollback_recreate_update_and_conflicts() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, _ctx_id, bank_id, card_id, _inv_type_id, token) =
        seed_user_env(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // 1. Category: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(json!({ "category_name": "OrigCat", "colour": "#112233" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let cat_id = cat["id"].as_i64().unwrap();
    let cat_create_op = find_latest_op_id(&app, &token, "create_category").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/categories/{cat_id}"),
        &token,
        Some(json!({ "category_name": "RenamedCat", "colour": "#445566" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let cat_update_op = find_latest_op_id(&app, &token, "update_category").await;
    let cat_rb_op = assert_rb_applies(&app, &token, &cat_update_op, "category update").await;
    let name: String = sqlx::query_scalar("SELECT category_name FROM categories WHERE id = $1")
        .bind(cat_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "OrigCat");

    // Cannot rollback a rollback op itself
    let rb_prev = preview_op(&app, &token, &cat_rb_op).await;
    assert_eq!(rb_prev["state"], "read_only");
    assert!(
        rb_prev["global_issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "rollback_target_not_supported")
    );

    let (st, _) = send_json(&app, "DELETE", &format!("/api/v1/categories/{cat_id}"), &token, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let cat_del_op = find_latest_op_id(&app, &token, "delete_category").await;
    assert_rb_applies(&app, &token, &cat_del_op, "category delete recreate").await;
    let recreated_colour: String = sqlx::query_scalar("SELECT colour FROM categories WHERE id = $1")
        .bind(cat_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(recreated_colour, "#112233");
    assert_rb_conflicted(&app, &token, &cat_create_op, "category create after history").await;

    // 2. Entity: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, ent) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &token,
        Some(json!({ "entity_name": "OrigEnt" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ent_id = ent["id"].as_i64().unwrap();
    let ent_create_op = find_latest_op_id(&app, &token, "create_entity").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/entities/{ent_id}"),
        &token,
        Some(json!({ "entity_name": "RenamedEnt" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ent_upd_op = find_latest_op_id(&app, &token, "update_entity").await;
    assert_rb_applies(&app, &token, &ent_upd_op, "entity update").await;

    let (st, _) = send_json(&app, "DELETE", &format!("/api/v1/entities/{ent_id}"), &token, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let ent_del_op = find_latest_op_id(&app, &token, "delete_entity").await;
    assert_rb_applies(&app, &token, &ent_del_op, "entity delete recreate").await;
    let ent_name: String = sqlx::query_scalar("SELECT entity_name FROM entities WHERE id = $1")
        .bind(ent_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(ent_name, "OrigEnt");
    assert_rb_conflicted(&app, &token, &ent_create_op, "entity create after history").await;

    // 3. UserBankAccount: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, acc) = send_json(
        &app,
        "POST",
        "/api/v1/user_bank_accounts",
        &token,
        Some(json!({ "bank_id": bank_id, "name": "OrigAcct", "initial_balance": 0 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let acc_id = acc["id"].as_i64().unwrap();
    let acc_create_op = find_latest_op_id(&app, &token, "create_user_bank_account").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/user_bank_accounts/{acc_id}"),
        &token,
        Some(json!({ "name": "RenamedAcct" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let acc_upd_op = find_latest_op_id(&app, &token, "update_user_bank_account").await;
    assert_rb_applies(&app, &token, &acc_upd_op, "bank account update").await;

    let (st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/user_bank_accounts/{acc_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let acc_del_op = find_latest_op_id(&app, &token, "delete_user_bank_account").await;
    assert_rb_applies(&app, &token, &acc_del_op, "bank account delete recreate").await;
    let acc_name: String =
        sqlx::query_scalar("SELECT user_bank_account_name FROM user_bank_accounts WHERE id = $1")
            .bind(acc_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(acc_name, "OrigAcct");
    assert_rb_conflicted(&app, &token, &acc_create_op, "bank account create after history").await;

    // 4. UserCard: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, uc) = send_json(
        &app,
        "POST",
        "/api/v1/user_cards",
        &token,
        Some(json!({
            "card_id": card_id,
            "name": "OrigCard",
            "card_kind": "credit",
            "due_date_day": 10,
            "days_until_due_date": 7,
            "credit_limit": 500_000,
            "min_spend": 0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let uc_id = uc["id"].as_i64().unwrap();
    let uc_create_op = find_latest_op_id(&app, &token, "create_user_card").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/user_cards/{uc_id}"),
        &token,
        Some(json!({ "name": "RenamedCard" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let uc_upd_op = find_latest_op_id(&app, &token, "update_user_card").await;
    assert_rb_applies(&app, &token, &uc_upd_op, "user card update").await;

    let (st, _) = send_json(&app, "DELETE", &format!("/api/v1/user_cards/{uc_id}"), &token, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let uc_del_op = find_latest_op_id(&app, &token, "delete_user_card").await;
    assert_rb_applies(&app, &token, &uc_del_op, "user card delete recreate").await;
    let uc_name: String = sqlx::query_scalar("SELECT user_card_name FROM user_cards WHERE id = $1")
        .bind(uc_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(uc_name, "OrigCard");
    assert_rb_conflicted(&app, &token, &uc_create_op, "user card create after history").await;

    let _ = user_id;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn card_tx_full_graph_audit_update_destroy_recreate_and_paid_guard() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (_user_id, _ctx_id, _bank_id, card_id, _inv_type_id, token) =
        seed_user_env(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(json!({ "category_name": "CardCat", "colour": "#224466" })),
    )
    .await;
    let cat_id = cat["id"].as_i64().unwrap();
    let (_, ent) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &token,
        Some(json!({ "entity_name": "CardEnt" })),
    )
    .await;
    let ent_id = ent["id"].as_i64().unwrap();
    let (_, uc) = send_json(
        &app,
        "POST",
        "/api/v1/user_cards",
        &token,
        Some(json!({
            "card_id": card_id,
            "name": "GraphCard",
            "card_kind": "credit",
            "due_date_day": 10,
            "days_until_due_date": 7,
            "credit_limit": 500_000,
            "min_spend": 0
        })),
    )
    .await;
    let uc_id = uc["id"].as_i64().unwrap();

    // 1. Create card tx (1 installment + category + entity)
    let (st, created) = send_json(
        &app,
        "POST",
        "/api/v1/card_transactions",
        &token,
        Some(json!({
            "user_card_id": uc_id,
            "description": "Original Card Tx",
            "date": "2027-02-01T16:02",
            "price": -1000,
            "installments_count": 1,
            "category_ids": [cat_id],
            "entity_ids": [ent_id]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let tx_id = created["transaction"]["id"].as_i64().unwrap();
    let inst1_id = created["installments"][0]["id"].as_i64().unwrap();
    let inst1_m = created["installments"][0]["month"].as_i64().unwrap();
    let inst1_y = created["installments"][0]["year"].as_i64().unwrap();
    let create_op = find_latest_op_id(&app, &token, "create_card_transaction").await;

    let (_, detail) = send_json(
        &app,
        "GET",
        &format!("/api/v1/audit_operations/{create_op}"),
        &token,
        None,
    )
    .await;
    let item_types: Vec<&str> = detail["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["item_type"].as_str().unwrap())
        .collect();
    assert!(item_types.contains(&"CardTransaction"));
    assert!(item_types.contains(&"Installment"));
    assert!(item_types.contains(&"CategoryTransaction"));
    assert!(item_types.contains(&"EntityTransaction"));

    // 2. Update: expand 1 -> 2 installments + rename + price change
    let (next_m, next_y) = if inst1_m == 12 { (1, inst1_y + 1) } else { (inst1_m + 1, inst1_y) };
    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/card_transactions/{tx_id}"),
        &token,
        Some(json!({
            "description": "Updated Card Tx",
            "installments": [
                { "id": inst1_id, "number": 1, "date": "2027-02-01T16:02", "month": inst1_m, "year": inst1_y, "price": -600 },
                { "number": 2, "date": "2027-03-01T16:02", "month": next_m, "year": next_y, "price": -600 }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let update_op = find_latest_op_id(&app, &token, "update_card_transaction").await;

    // Rollback update -> reverts back to 1 installment, "Original Card Tx", -1000
    assert_rb_applies(&app, &token, &update_op, "card tx update").await;
    let (desc, price, count): (String, i32, i32) = sqlx::query_as(
        "SELECT description, price, card_installments_count FROM card_transactions WHERE id = $1",
    )
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(desc, "Original Card Tx");
    assert_eq!(price, -1000);
    assert_eq!(count, 1);
    let inst_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments WHERE card_transaction_id = $1",
    )
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inst_count, 1);

    // 3. Delete -> rollback delete (recreate exact ID + children)
    let (st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/card_transactions/{tx_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let delete_op = find_latest_op_id(&app, &token, "delete_card_transaction").await;

    // Trying to rollback the CREATE audit after destroy must be conflicted (newer_version_exists)
    assert_rb_conflicted(&app, &token, &create_op, "card tx create after destroy").await;

    // Rolling back the DELETE audit recreates the full transaction graph
    assert_rb_applies(&app, &token, &delete_op, "card tx delete recreate").await;
    let (re_desc, re_price): (String, i32) =
        sqlx::query_as("SELECT description, price FROM card_transactions WHERE id = $1")
            .bind(tx_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(re_desc, "Original Card Tx");
    assert_eq!(re_price, -1000);
    let re_cats: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(re_cats, 1);
    let re_ents: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(re_ents, 1);

    // Even after recreate, rolling back the original CREATE audit is still conflicted
    assert_rb_conflicted(&app, &token, &create_op, "card tx create after recreate").await;

    // 4. Paid history guard blocks rolling back a new card tx create once marked paid
    let (st, paid_tx) = send_json(
        &app,
        "POST",
        "/api/v1/card_transactions",
        &token,
        Some(json!({
            "user_card_id": uc_id,
            "description": "Paid Card Tx",
            "date": "2027-02-05T10:00",
            "price": -500,
            "installments_count": 1,
            "paid": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let _paid_tx_id = paid_tx["transaction"]["id"].as_i64().unwrap();
    let paid_create_op = find_latest_op_id(&app, &token, "create_card_transaction").await;
    let paid_prev = preview_op(&app, &token, &paid_create_op).await;
    assert_eq!(paid_prev["state"], "prohibited");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cash_tx_budget_and_investment_full_graph_rollback() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (_user_id, _ctx_id, bank_id, _card_id, inv_type_id, token) =
        seed_user_env(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(json!({ "category_name": "CashCat", "colour": "#336633" })),
    )
    .await;
    let cat_id = cat["id"].as_i64().unwrap();
    let (_, ent) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &token,
        Some(json!({ "entity_name": "CashEnt" })),
    )
    .await;
    let ent_id = ent["id"].as_i64().unwrap();
    let (_, acc) = send_json(
        &app,
        "POST",
        "/api/v1/user_bank_accounts",
        &token,
        Some(json!({ "bank_id": bank_id, "name": "InvAcct", "initial_balance": 0 })),
    )
    .await;
    let acc_id = acc["id"].as_i64().unwrap();

    // 1. CashTransaction: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, cash) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(json!({
            "description": "OrigCash",
            "date": "2027-04-01T14:30",
            "price": -2000,
            "installments_count": 2,
            "user_bank_account_id": acc_id,
            "category_ids": [cat_id],
            "entity_ids": [ent_id]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let cash_id = cash["transaction"]["id"].as_i64().unwrap();
    let cash_create_op = find_latest_op_id(&app, &token, "create_cash_transaction").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/cash_transactions/{cash_id}"),
        &token,
        Some(json!({ "description": "EditedCash", "price": -3000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let cash_upd_op = find_latest_op_id(&app, &token, "update_cash_transaction").await;
    assert_rb_applies(&app, &token, &cash_upd_op, "cash update").await;
    let (cdesc, cprice): (String, i32) =
        sqlx::query_as("SELECT description, price FROM cash_transactions WHERE id = $1")
            .bind(cash_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cdesc, "OrigCash");
    assert_eq!(cprice, -2000);

    let (st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/cash_transactions/{cash_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let cash_del_op = find_latest_op_id(&app, &token, "delete_cash_transaction").await;
    assert_rb_conflicted(&app, &token, &cash_create_op, "cash create after destroy").await;
    assert_rb_applies(&app, &token, &cash_del_op, "cash delete recreate").await;
    let re_insts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments WHERE cash_transaction_id = $1",
    )
    .bind(cash_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(re_insts, 2);

    // 2. Budget: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, b_res) = send_json(
        &app,
        "POST",
        "/api/v1/budgets",
        &token,
        Some(json!({
            "year": 2027,
            "month": 5,
            "value": -50_000,
            "inclusive": false,
            "first_installment_only": false,
            "category_ids": [cat_id],
            "entity_ids": [ent_id]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "budget create: {b_res}");
    let budget_id = b_res["budgets"][0]["id"].as_i64().unwrap();
    let budget_create_op = find_latest_op_id(&app, &token, "create_budget").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/budgets/{budget_id}"),
        &token,
        Some(json!({ "value": -80_000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let budget_upd_op = find_latest_op_id(&app, &token, "update_budget").await;
    assert_rb_applies(&app, &token, &budget_upd_op, "budget update").await;
    let bval: i32 = sqlx::query_scalar("SELECT value FROM budgets WHERE id = $1")
        .bind(budget_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bval, -50_000);

    let (st, _) = send_json(&app, "DELETE", &format!("/api/v1/budgets/{budget_id}"), &token, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let budget_del_op = find_latest_op_id(&app, &token, "delete_budget").await;
    assert_rb_applies(&app, &token, &budget_del_op, "budget delete recreate").await;
    let b_cats: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM budget_categories WHERE budget_id = $1")
        .bind(budget_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(b_cats, 1);
    assert_rb_conflicted(&app, &token, &budget_create_op, "budget create after history").await;

    // 3. Investment: create -> update -> rollback update -> delete -> rollback delete (recreate)
    let (st, inv) = send_json(
        &app,
        "POST",
        "/api/v1/investments",
        &token,
        Some(json!({
            "description": "OrigInv",
            "date": "2027-05-01",
            "price": 100_000,
            "user_bank_account_id": acc_id,
            "investment_type_id": inv_type_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "investment create: {inv}");
    let inv_id = inv["id"].as_i64().unwrap();
    let inv_create_op = find_latest_op_id(&app, &token, "create_investment").await;

    let (st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/investments/{inv_id}"),
        &token,
        Some(json!({ "description": "EditedInv", "price": 150_000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let inv_upd_op = find_latest_op_id(&app, &token, "update_investment").await;
    assert_rb_applies(&app, &token, &inv_upd_op, "investment update").await;

    let (st, _) = send_json(&app, "DELETE", &format!("/api/v1/investments/{inv_id}"), &token, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let inv_del_op = find_latest_op_id(&app, &token, "delete_investment").await;
    assert_rb_applies(&app, &token, &inv_del_op, "investment delete recreate").await;
    let inv_desc: String = sqlx::query_scalar("SELECT description FROM investments WHERE id = $1")
        .bind(inv_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inv_desc, "OrigInv");
    assert_rb_conflicted(&app, &token, &inv_create_op, "investment create after history").await;
}
