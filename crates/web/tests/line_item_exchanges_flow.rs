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
    vars.insert("JWT_SECRET".to_owned(), "li-exch-secret".to_owned());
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

struct SeededFriends {
    alice_id: i64,
    bob_id: i64,
    alice_token: String,
    bob_token: String,
    friendship_id: i64,
    alice_credit_card_id: i64,
}

async fn seed_user(pool: &PgPool, tag: Uuid, label: &str) -> (i64, i64) {
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("li-ex-{label}-{tag}@example.com"))
    .bind(format!("{label}-{tag}"))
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

    (user_id, ctx_id)
}

async fn seed_friends(pool: &PgPool, secret: &str) -> SeededFriends {
    let tag = Uuid::new_v4();
    let (alice_id, alice_ctx) = seed_user(pool, tag, "alice").await;
    let (bob_id, bob_ctx) = seed_user(pool, tag, "bob").await;

    let friendship_id: i64 = sqlx::query_scalar(
        "INSERT INTO friendships (user_id, friend_id, state, public_id, created_at, updated_at) \
         VALUES ($1, $2, 'accepted', $3, NOW(), NOW()) RETURNING id",
    )
    .bind(alice_id)
    .bind(bob_id)
    .bind(Uuid::new_v4().to_string())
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

    let alice_credit_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards \
            (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
             min_spend, credit_limit, active, card_transactions_count, card_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, 'Visa', 'credit', 10, 7, 0, 500000, true, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(alice_id)
    .bind(card_id)
    .fetch_one(pool)
    .await
    .unwrap();

    SeededFriends {
        alice_id,
        bob_id,
        alice_token: issue_token(secret, alice_id, Some(alice_ctx), TokenKind::Access, Duration::hours(1)).unwrap(),
        bob_token: issue_token(secret, bob_id, Some(bob_ctx), TokenKind::Access, Duration::hours(1)).unwrap(),
        friendship_id,
        alice_credit_card_id,
    }
}

async fn cleanup_friends(pool: &PgPool, alice_id: i64, bob_id: i64) {
    let _ = sqlx::query("DELETE FROM message_actions WHERE actor_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM messages WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM conversation_participants WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM conversations WHERE owner_a_id IN ($1, $2) OR owner_b_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id IN (SELECT id FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id IN ($1, $2)))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM line_items WHERE transactable_id IN (SELECT id FROM cash_transactions WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM line_items WHERE transactable_id IN (SELECT id FROM card_transactions WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM category_transactions WHERE category_id IN (SELECT id FROM categories WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM installments WHERE card_transaction_id IN (SELECT id FROM card_transactions WHERE user_id IN ($1, $2))")
        .bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM card_transactions WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM user_cards WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM entities WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM friendships WHERE user_id IN ($1, $2) OR friend_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM users WHERE id IN ($1, $2)").bind(alice_id).bind(bob_id).execute(pool).await;
}

#[tokio::test]
async fn line_item_exchange_splits_notification_intent_and_friend_sync() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, bob_ent) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &seeded.alice_token,
        Some(serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id })),
    )
    .await;
    let bob_entity_id = bob_ent["id"].as_i64().unwrap();

    let (_, food_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &seeded.alice_token,
        Some(serde_json::json!({ "category_name": "Produce" })),
    )
    .await;
    let (_, exch_cat) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &seeded.alice_token,
        Some(serde_json::json!({ "category_name": "EXCHANGE" })),
    )
    .await;

    let (_, cash) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        Some(serde_json::json!({
            "description": "Market + Split",
            "date": "2027-06-01",
            "price": -10_000,
            "installments_count": 1
        })),
    )
    .await;
    let cash_id = cash["transaction"]["id"].as_i64().unwrap();

    // Missing friend_notification_intent on EXCHANGE friend cash line item is rejected
    let (missing_st, missing_err) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        &seeded.alice_token,
        Some(serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": cash_id,
            "items": [
                { "description": "Own Produce", "item_kind": "product", "price": -6_000, "category_id": food_cat["id"] },
                {
                    "description": "Bob Coffee",
                    "item_kind": "product",
                    "price": -4_000,
                    "category_id": exch_cat["id"],
                    "entity_id": bob_entity_id,
                    "exchanges": [{ "bound_type": "standalone", "exchange_type": "monetary", "price": 4_000, "date": "2027-06-15" }]
                }
            ]
        })),
    )
    .await;
    assert_eq!(missing_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing_err["error_key"], "friend_notification_intent_required");

    // Supplying intent creates LineItem, EXCHANGE RETURN projection, and emits friend notification
    let (ok_st, ok_body) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        &seeded.alice_token,
        Some(serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": cash_id,
            "items": [
                { "description": "Own Produce", "item_kind": "product", "price": -6_000, "category_id": food_cat["id"] },
                {
                    "description": "Bob Coffee",
                    "item_kind": "product",
                    "price": -4_000,
                    "category_id": exch_cat["id"],
                    "entity_id": bob_entity_id,
                    "friend_notification_intent": "loan",
                    "price_to_be_returned": 4_000,
                    "exchanges": [{ "bound_type": "standalone", "exchange_type": "monetary", "price": 4_000, "date": "2027-06-15" }]
                }
            ]
        })),
    )
    .await;
    assert_eq!(ok_st, StatusCode::OK);
    assert_eq!(ok_body["line_items"][1]["friend_notification_intent"], "loan");
    let li_id = ok_body["line_items"][1]["id"].as_i64().unwrap();

    assert_bob_applies_line_item_notification(&pool, &app, &seeded.bob_token, li_id).await;
    cleanup_friends(&pool, seeded.alice_id, seeded.bob_id).await;
}

async fn assert_bob_applies_line_item_notification(
    pool: &PgPool,
    app: &axum::Router,
    bob_token: &str,
    line_item_id: i64,
) {
    let (_, convs) = send_json(app, "GET", "/api/v1/conversations", bob_token, None).await;
    let conv_pub = convs["conversations"][0]["public_id"].as_str().unwrap();
    let (_, detail) = send_json(app, "GET", &format!("/api/v1/conversations/{conv_pub}"), bob_token, None).await;
    let msg = &detail["messages"][0];
    assert_eq!(msg["kind"], "transaction_notification");
    assert_eq!(msg["action_state"], "pending");

    let msg_id = msg["id"].as_i64().unwrap();
    let (ref_type, ref_id, raw_headers): (Option<String>, Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT reference_transactable_type, reference_transactable_id, headers FROM messages WHERE id = $1",
    )
    .bind(msg_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ref_type.as_deref(), Some("LineItem"));
    assert_eq!(ref_id, Some(line_item_id));
    let headers: serde_json::Value = serde_json::from_str(raw_headers.as_deref().unwrap()).unwrap();
    assert_eq!(headers["intent"], "loan");

    let (act_st, outcome) = send_json(
        app,
        "POST",
        &format!("/api/v1/conversations/{conv_pub}/messages/{msg_id}/actions"),
        bob_token,
        Some(serde_json::json!({ "action": "apply" })),
    )
    .await;
    assert_eq!(act_st, StatusCode::OK);
    assert_eq!(outcome["outcome"], "succeeded");
    assert!(outcome["local_cash_transaction_id"].as_i64().is_some());
}

#[tokio::test]
async fn line_item_card_bound_exchange_and_schedule_guard() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, bob_ent) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &seeded.alice_token,
        Some(serde_json::json!({ "entity_name": "BobCard" })),
    )
    .await;
    let bob_entity_id = bob_ent["id"].as_i64().unwrap();

    let (ct_st, card_tx) = send_json(
        &app,
        "POST",
        "/api/v1/card_transactions",
        &seeded.alice_token,
        Some(serde_json::json!({
            "user_card_id": seeded.alice_credit_card_id,
            "description": "Electronics Store",
            "date": "2027-07-05",
            "price": -12_000,
            "installments_count": 1
        })),
    )
    .await;
    assert_eq!(ct_st, StatusCode::CREATED);
    let card_tx_id = card_tx["transaction"]["id"].as_i64().unwrap();

    let (li_st, li_res) = send_json(
        &app,
        "PUT",
        "/api/v1/line_items",
        &seeded.alice_token,
        Some(serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": card_tx_id,
            "items": [
                { "description": "Headphones", "item_kind": "product", "price": -8_000 },
                { "description": "Bob Cable", "item_kind": "product", "price": -4_000 }
            ]
        })),
    )
    .await;
    assert_eq!(li_st, StatusCode::OK);
    let cable_id = li_res["line_items"][1]["id"].as_i64().unwrap();

    // Schedule sum mismatch on LineItem is rejected
    let (bad_st, bad_err) = send_json(
        &app,
        "POST",
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        Some(serde_json::json!({
            "transactable_type": "LineItem",
            "transactable_id": cable_id,
            "entity_id": bob_entity_id,
            "price": -4_000,
            "price_to_be_returned": 4_000,
            "exchanges": [{ "bound_type": "card_bound", "exchange_type": "monetary", "price": 3_000, "date": "2027-08-10" }]
        })),
    )
    .await;
    assert_eq!(bad_st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_err["error_key"], "exchange_schedule_mismatch");

    // Matching card_bound monetary exchange on LineItem creates CARD BOUND projection
    let (saved_status, saved_et) = send_json(
        &app,
        "POST",
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        Some(serde_json::json!({
            "transactable_type": "LineItem",
            "transactable_id": cable_id,
            "entity_id": bob_entity_id,
            "price": -4_000,
            "price_to_be_returned": 4_000,
            "exchanges": [{ "bound_type": "card_bound", "exchange_type": "monetary", "price": 4_000, "date": "2027-08-10" }]
        })),
    )
    .await;
    assert_eq!(saved_status, StatusCode::OK);
    let ret_cash_id = saved_et["exchanges"][0]["cash_transaction_id"].as_i64().unwrap();
    let proj_desc: String = sqlx::query_scalar("SELECT description FROM cash_transactions WHERE id = $1")
        .bind(ret_cash_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(proj_desc, "[ 08/2027 ] BobCard - Visa");

    cleanup_friends(&pool, seeded.alice_id, seeded.bob_id).await;
}
