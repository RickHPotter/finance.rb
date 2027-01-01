use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_fiscal::{compute_md5_base64, sharded_blob_path};
use finance_web::{AppState, build_router, build_router_with_embedded_spa};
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
    vars.insert("JWT_SECRET".to_owned(), "parity-suite-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn seed_devise_user(pool: &PgPool, email: &str, password: &str) -> (i64, i64) {
    // Devise uses `$2a$` prefix for bcrypt (cost 12 in prod; cost 4 for fast parity testing, both verified identically)
    let hashed = bcrypt::hash(password, 4)
        .expect("bcrypt hash")
        .replacen("$2b$", "$2a$", 1);
    let tag = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, public_id, created_at, updated_at) \
         VALUES ($1, $2, timezone('UTC', now()), $3, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(email)
    .bind(hashed)
    .bind(&tag[..16])
    .fetch_one(pool)
    .await
    .expect("insert user");

    let context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("insert context");

    (user_id, context_id)
}

async fn cleanup_user(pool: &PgPool, user_id: i64, context_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM line_items WHERE transactable_type IN ('CashTransaction', 'CardTransaction') \
         AND (transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1) \
         OR transactable_id IN (SELECT id FROM card_transactions WHERE context_id = $1))",
    )
    .bind(context_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1) \
         OR card_transaction_id IN (SELECT id FROM card_transactions WHERE context_id = $1)",
    )
    .bind(context_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM card_transactions WHERE context_id = $1")
        .bind(context_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE context_id = $1")
        .bind(context_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM \"references\" WHERE user_card_id IN (SELECT id FROM user_cards WHERE user_id = $1)",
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
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    payload: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(AUTHORIZATION, format!("Bearer {tok}"));
    }
    let body = match payload {
        Some(v) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app
        .clone()
        .oneshot(builder.body(body).expect("build req"))
        .await
        .expect("exec req");
    let status = resp.status();
    let json = serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
        .unwrap_or(serde_json::Value::Null);
    (status, json)
}

async fn create_category(
    app: &axum::Router,
    tok: &str,
    name: &str,
    colour: &str,
    parent_id: Option<i64>,
) -> i64 {
    let payload = match parent_id {
        Some(pid) => serde_json::json!({
            "category_name": name,
            "colour": colour,
            "parent_category_id": pid,
        }),
        None => serde_json::json!({ "category_name": name, "colour": colour }),
    };
    let (status, body) = send_json(app, "POST", "/api/v1/categories", Some(tok), Some(payload)).await;
    assert_eq!(status, StatusCode::CREATED, "create category {name}: {body}");
    body["id"].as_i64().expect("category id")
}

#[tokio::test]
async fn kamal_up_and_devise_bcrypt_login_parity() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router_with_embedded_spa(AppState::new(cfg.clone(), pool.clone()));

    let (up_status, up_body) = send_json(&app, "GET", "/up", None, None).await;
    assert_eq!(up_status, StatusCode::OK);
    assert_eq!(up_body["status"], "ready");
    assert_eq!(up_body["database"], "ok");

    let email = format!("parity_{}@example.com", Uuid::new_v4().simple());
    let (user_id, context_id) = seed_devise_user(&pool, &email, "s3cr3tPass!").await;

    let (login_status, login_json) = send_json(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(serde_json::json!({ "email": email, "password": "s3cr3tPass!" })),
    )
    .await;
    assert_eq!(login_status, StatusCode::OK, "login failed: {login_json}");
    let access_token = login_json["access_token"].as_str().expect("access_token");
    let refresh_token = login_json["refresh_token"].as_str().expect("refresh_token");

    let (me_status, me_json) =
        send_json(&app, "GET", "/api/v1/auth/me", Some(access_token), None).await;
    assert_eq!(me_status, StatusCode::OK);
    assert_eq!(me_json["user"]["id"], user_id);
    assert_eq!(me_json["active_context"]["id"], context_id);

    let (ref_status, ref_json) = send_json(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        None,
        Some(serde_json::json!({ "refresh_token": refresh_token })),
    )
    .await;
    assert_eq!(ref_status, StatusCode::OK);
    assert!(ref_json["access_token"].as_str().is_some());

    cleanup_user(&pool, user_id, context_id).await;
}

#[tokio::test]
async fn ledger_installment_split_and_line_item_analysis_parity() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let email = format!("ledger_{}@example.com", Uuid::new_v4().simple());
    let (user_id, context_id) = seed_devise_user(&pool, &email, "s3cr3tPass!").await;
    let (_, login_json) = send_json(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(serde_json::json!({ "email": email, "password": "s3cr3tPass!" })),
    )
    .await;
    let tok = login_json["access_token"].as_str().expect("token");

    // 2-level hierarchy: Food -> Market, Dining
    let food_id = create_category(&app, tok, "Food", "#0f172a", None).await;
    let market_id = create_category(&app, tok, "Market", "#1e293b", Some(food_id)).await;
    let dining_id = create_category(&app, tok, "Dining", "#334155", Some(food_id)).await;

    // Cash transaction split across 3 installments (-10000 -> -3334, -3333, -3333)
    let (tx_status, created_tx) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        Some(tok),
        Some(serde_json::json!({
            "description": "Shared Grocery",
            "date": "2027-04-05",
            "price": -10000,
            "installments_count": 3,
            "category_ids": [market_id],
        })),
    )
    .await;
    assert_eq!(tx_status, StatusCode::CREATED, "tx: {created_tx}");
    let tx_id = created_tx["transaction"]["id"].as_i64().expect("tx id");
    let inst_prices: Vec<i64> = created_tx["installments"]
        .as_array()
        .expect("installments")
        .iter()
        .map(|i| i["price"].as_i64().expect("price"))
        .collect();
    assert_eq!(inst_prices.iter().sum::<i64>(), -10_000);
    assert_eq!(inst_prices.len(), 3);

    // Replace line items routing splits to Market (-6000) & Dining (-4000)
    let (li_st, _) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        Some(tok),
        Some(serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": tx_id,
            "items": [
                { "description": "Groceries part", "item_kind": "product", "price": -6000, "category_id": market_id },
                { "description": "Deli part", "item_kind": "product", "price": -4000, "category_id": dining_id },
            ],
        })),
    )
    .await;
    assert_eq!(li_st, StatusCode::OK);

    // Monthly analysis reflects April first installment (-3334) routed proportionally (60%/40%)
    let (ma_st, ma_json) = send_json(
        &app,
        "GET",
        "/api/v1/monthly_analysis?year=2027&month=4",
        Some(tok),
        None,
    )
    .await;
    assert_eq!(ma_st, StatusCode::OK);
    assert_eq!(ma_json["outcome"]["total"], 3334);
    assert_eq!(ma_json["net"], -3334);
    let cats = ma_json["outcome"]["categories"]
        .as_array()
        .expect("outcome categories");
    assert_eq!(cats.len(), 2);
    assert_eq!(cats[0]["label"], "Market");
    assert_eq!(cats[0]["amount"], 2000);
    assert_eq!(cats[1]["label"], "Dining");
    assert_eq!(cats[1]["amount"], 1334);

    cleanup_user(&pool, user_id, context_id).await;
}

#[tokio::test]
async fn fiscal_xml_naruto_07_and_activestorage_disk_parity() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let email = format!("fiscal_p_{}@example.com", Uuid::new_v4().simple());
    let (user_id, context_id) = seed_devise_user(&pool, &email, "s3cr3tPass!").await;
    let (_, login_json) = send_json(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(serde_json::json!({ "email": email, "password": "s3cr3tPass!" })),
    )
    .await;
    let tok = login_json["access_token"].as_str().expect("token");

    let fixtures_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/fixtures/files/fiscal_naruto_07");
    let cases = [
        ("ordinary_55.xml", 10_000_i64, 0_i64, 0_i64, 0_i64),
        ("discount_55.xml", 10_995, 1_000, 0, 0),
        ("discount_65.xml", 10_995, 1_000, 0, 0),
        ("freight_55.xml", 10_800, 0, 800, 0),
        ("unresolved_55.xml", 10_300, 0, 0, 300),
    ];

    for (file, exp_total, exp_disc, exp_freight, exp_diff) in cases {
        let xml = std::fs::read_to_string(fixtures_dir.join(file)).expect("read xml");
        let (st, parsed) = send_json(
            &app,
            "POST",
            "/api/v1/fiscal_imports/parse",
            Some(tok),
            Some(serde_json::json!({ "xml": xml })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "failed {file}: {parsed}");
        assert_eq!(parsed["draft"]["total_cents"], exp_total, "{file}");
        assert_eq!(parsed["draft"]["discount_cents"], exp_disc, "{file}");
        assert_eq!(parsed["draft"]["freight_cents"], exp_freight, "{file}");
        assert_eq!(parsed["draft"]["difference_cents"], exp_diff, "{file}");
    }

    assert_eq!(
        sharded_blob_path("z9y8x7w6v5u4").expect("shard"),
        "z9/y8/z9y8x7w6v5u4"
    );
    assert_eq!(compute_md5_base64(b"hello"), "XUFAKrxLKna5cZ2REBfFkg==");

    cleanup_user(&pool, user_id, context_id).await;
}
