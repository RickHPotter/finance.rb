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
        "actionable-msg-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededFriends {
    alice_id: i64,
    bob_id: i64,
    friendship_id: i64,
    alice_token: String,
    bob_token: String,
}

async fn seed_friends(pool: &PgPool, secret: &str) -> SeededFriends {
    let mut ids = Vec::new();
    let mut tokens = Vec::new();
    for tag_prefix in ["alice-act", "bob-act"] {
        let tag = Uuid::new_v4();
        let uid: i64 = sqlx::query_scalar(
            "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
             VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
        )
        .bind(format!("{tag_prefix}-{tag}@example.com"))
        .bind(tag.to_string())
        .fetch_one(pool)
        .await
        .unwrap();

        let ctx_id: i64 = sqlx::query_scalar(
            "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
             VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
        )
        .bind(uid)
        .fetch_one(pool)
        .await
        .unwrap();

        let tok = issue_token(secret, uid, Some(ctx_id), TokenKind::Access, Duration::minutes(15))
            .unwrap();
        ids.push(uid);
        tokens.push(tok);
    }

    let friendship_id: i64 = sqlx::query_scalar(
        "INSERT INTO friendships (user_id, friend_id, state, public_id, policies, created_at, updated_at) \
         VALUES ($1, $2, 'accepted', $3, '{\"auto_accept_actionable_messages\": false}'::jsonb, NOW(), NOW()) RETURNING id",
    )
    .bind(ids[0])
    .bind(ids[1])
    .bind(Uuid::new_v4())
    .fetch_one(pool)
    .await
    .unwrap();

    SeededFriends {
        alice_id: ids[0],
        bob_id: ids[1],
        friendship_id,
        alice_token: tokens.remove(0),
        bob_token: tokens.remove(0),
    }
}

async fn cleanup(pool: &PgPool, user_ids: &[i64]) {
    for &uid in user_ids {
        let _ = sqlx::query("DELETE FROM message_actions WHERE actor_id = $1 OR friend_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM messages WHERE user_id = $1 OR conversation_id IN (SELECT conversation_id FROM conversation_participants WHERE user_id = $1)")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM conversation_participants WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query(
            "DELETE FROM exchanges WHERE entity_transaction_id IN \
             (SELECT et.id FROM entity_transactions et JOIN entities e ON e.id = et.entity_id WHERE e.user_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query(
            "DELETE FROM entity_transactions WHERE entity_id IN (SELECT id FROM entities WHERE user_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query(
            "DELETE FROM category_transactions WHERE \
             transactable_type = 'CashTransaction' AND transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query(
            "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
        )
        .bind(uid)
        .execute(pool)
        .await;
        let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM user_preferences WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM user_bank_accounts WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM entities WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
    }
    let _ = sqlx::query("DELETE FROM friendships WHERE user_id = $1 OR friend_id = $1")
        .bind(user_ids[0])
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM conversations WHERE id NOT IN (SELECT conversation_id FROM conversation_participants)")
        .execute(pool)
        .await;
    for &uid in user_ids {
        let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1")
            .bind(uid)
            .execute(pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(pool)
            .await;
    }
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
async fn friend_exchange_emits_notification_and_supports_apply_and_revert() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (e_status, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    assert_eq!(e_status, StatusCode::CREATED);
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    let (_, alice_cash) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "Shared Dinner",
            "date": "2027-02-10",
            "price": -2000,
            "installments_count": 1
        }),
    )
    .await;
    let alice_tx_id = alice_cash["transaction"]["id"].as_i64().unwrap();

    let (exchange_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -1000,
            "price_to_be_returned": 1000,
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 1000, "date": "2027-02-20" }
            ]
        }),
    )
    .await;
    assert_eq!(exchange_status, StatusCode::OK);

    // Bob sees conversation with pending notification
    let (_, convs) = get_json(&app, "/api/v1/conversations", &seeded.bob_token).await;
    assert_eq!(convs["conversations"][0]["kind"], "assistant");
    let conv_pub = convs["conversations"][0]["public_id"].as_str().unwrap();
    let (_, detail) = get_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}"),
        &seeded.bob_token,
    )
    .await;
    let msg_id = detail["messages"][0]["id"].as_i64().unwrap();
    assert_eq!(detail["messages"][0]["action_state"], "pending");

    // Bob applies -> creates counterpart CashTransaction (-1000) in Bob's main context
    let (apply_status, apply_body) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "apply" }),
    )
    .await;
    assert_eq!(apply_status, StatusCode::OK);
    assert_eq!(apply_body["outcome"], "succeeded");
    assert_eq!(apply_body["resulting_state"], "accepted");
    let local_id = apply_body["local_cash_transaction_id"].as_i64().unwrap();

    let (_, bob_tx) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{local_id}"),
        &seeded.bob_token,
    )
    .await;
    assert_eq!(bob_tx["transaction"]["price"], -1000);

    // Re-applying is idempotent
    let (idem_status, idem_body) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "apply" }),
    )
    .await;
    assert_eq!(idem_status, StatusCode::OK);
    assert_eq!(idem_body["outcome"], "idempotent");

    // Revert removes counterpart CashTransaction cleanly
    let (rev_status, rev_body) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "revert" }),
    )
    .await;
    assert_eq!(rev_status, StatusCode::OK);
    assert_eq!(rev_body["resulting_state"], "reverted");

    let (gone_status, _) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{local_id}"),
        &seeded.bob_token,
    )
    .await;
    assert_eq!(gone_status, StatusCode::NOT_FOUND);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn auto_accept_policy_applies_friend_notification_automatically() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    let (_, alice_cash) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "Shared Taxi",
            "date": "2027-02-12",
            "price": -600,
            "installments_count": 1
        }),
    )
    .await;
    let alice_tx_id = alice_cash["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -300,
            "price_to_be_returned": 300,
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 300, "date": "2027-02-12" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    let (_, bob_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    assert_eq!(bob_cash["transactions"].as_array().unwrap().len(), 1);
    assert_eq!(bob_cash["transactions"][0]["price"], -300);

    // Deleting an unpaid shared CardTransaction with a projected exchange CashTransaction
    // auto-deletes Bob's mirrored CashTransaction via the assistant destroy notification
    let uniq = Uuid::new_v4().simple().to_string();
    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("TestBank-{uniq}"))
    .bind(i32::try_from(seeded.alice_id % 900_000 + 100_000).unwrap_or(999_001))
    .fetch_one(&pool)
    .await
    .unwrap();
    let card_id: i64 = sqlx::query_scalar(
        "INSERT INTO cards (card_name, bank_id, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("TestCard-{uniq}"))
    .bind(bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let user_card_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_cards (user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, active, created_at, updated_at) \
         VALUES ($1, $2, 'Alice Visa', 'credit', 10, 5, true, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.alice_id)
    .bind(card_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (_, alice_card) = post_json(
        &app,
        "/api/v1/card_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "user_card_id": user_card_id,
            "description": "Shared Card Lunch",
            "date": "2027-03-05",
            "price": -1000,
            "installments_count": 1
        }),
    )
    .await;
    let alice_card_id = alice_card["transaction"]["id"].as_i64().unwrap();
    let (card_ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CardTransaction",
            "transactable_id": alice_card_id,
            "entity_id": bob_entity_id,
            "price": -500,
            "price_to_be_returned": 500,
            "exchanges": [
                { "bound_type": "card_bound", "exchange_type": "monetary", "price": 500, "date": "2027-03-05" }
            ]
        }),
    )
    .await;
    assert_eq!(card_ex_status, StatusCode::OK);

    let (_, bob_cash_after_card) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    assert_eq!(bob_cash_after_card["transactions"].as_array().unwrap().len(), 2);

    let del_card = Request::builder()
        .method("DELETE")
        .uri(format!("/api/v1/card_transactions/{alice_card_id}"))
        .header("authorization", format!("Bearer {}", seeded.alice_token))
        .body(Body::empty())
        .unwrap();
    let del_card_resp = app.clone().oneshot(del_card).await.unwrap();
    assert_eq!(del_card_resp.status(), StatusCode::NO_CONTENT);

    let (_, bob_cash_after_del) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    assert_eq!(bob_cash_after_del["transactions"].as_array().unwrap().len(), 1);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn shared_loan_mirrors_paid_exchange_and_unpaid_return_without_destroy_on_toggle_paid() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    let (_, alice_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.bob_token,
        serde_json::json!({ "entity_name": "Alice", "friendship_id": seeded.friendship_id }),
    )
    .await;
    assert!(alice_entity["id"].as_i64().is_some());

    // Alice receives a paid +60000 loan on 2026-12-27 with an unpaid -60000 return on 2026-12-30
    let (_, alice_loan) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "QUICKIE",
            "date": "2026-12-27",
            "price": 60000,
            "installments_count": 1
        }),
    )
    .await;
    let alice_loan_id = alice_loan["transaction"]["id"].as_i64().unwrap();
    let alice_inst_id = alice_loan["installments"][0]["id"].as_i64().unwrap();

    sqlx::query("UPDATE cash_transactions SET paid = true, friend_notification_intent = 'loan' WHERE id = $1")
        .bind(alice_loan_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE installments SET paid = true WHERE id = $1")
        .bind(alice_inst_id)
        .execute(&pool)
        .await
        .unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_loan_id,
            "entity_id": bob_entity_id,
            "price": -60000,
            "price_to_be_returned": -60000,
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -60000, "date": "2026-12-30" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    // Bob applies the loan notification
    let (_, convs) = get_json(&app, "/api/v1/conversations", &seeded.bob_token).await;
    let conv_pub = convs["conversations"][0]["public_id"].as_str().unwrap();
    let (_, detail) = get_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}"),
        &seeded.bob_token,
    )
    .await;
    let msg_id = detail["messages"][0]["id"].as_i64().unwrap();

    let (apply_status, apply_body) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "apply" }),
    )
    .await;
    assert_eq!(apply_status, StatusCode::OK);
    let bob_loan_id = apply_body["local_cash_transaction_id"].as_i64().unwrap();

    // Verify Bob got paid -60000 on 2026-12-27 AND unpaid +60000 EXCHANGE RETURN on 2026-12-30
    let (_, bob_loan) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_loan_id}"),
        &seeded.bob_token,
    )
    .await;
    assert_eq!(bob_loan["transaction"]["price"], -60000);
    assert_eq!(bob_loan["transaction"]["paid"], true);
    assert_eq!(bob_loan["installments"][0]["paid"], true);
    assert!(
        bob_loan["transaction"]["date"]
            .as_str()
            .unwrap()
            .starts_with("2026-12-27")
    );

    let (_, bob_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    let txs = bob_cash["transactions"].as_array().unwrap();
    assert_eq!(txs.len(), 2);
    let bob_return = txs
        .iter()
        .find(|t| t["cash_transaction_type"] == "Exchange")
        .expect("expected mirrored EXCHANGE RETURN CashTransaction");
    assert_eq!(bob_return["price"], 60000);
    assert_eq!(bob_return["paid"], false);
    assert!(
        bob_return["date"]
            .as_str()
            .unwrap()
            .starts_with("2026-12-30")
    );

    // Toggling paid on Alice's side must NOT emit any destroy actionable_message to Bob
    let toggle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/cash_transactions/{alice_loan_id}/installments/{alice_inst_id}/toggle_paid"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.alice_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    let destroy_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE kind = 'transaction_destroy_notification' AND user_id = $1",
    )
    .bind(seeded.alice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(destroy_count, 0);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn shared_loan_time_entity_partial_pay_sync_and_intent_switch() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    let (_, alice_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.bob_token,
        serde_json::json!({ "entity_name": "Alice", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let alice_entity_id = alice_entity["id"].as_i64().unwrap();

    let uniq = Uuid::new_v4().simple().to_string();
    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("LoanBank-{uniq}"))
    .bind(i32::try_from(seeded.alice_id % 900_000 + 100_000).unwrap_or(999_002))
    .fetch_one(&pool)
    .await
    .unwrap();
    let alice_bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_bank_accounts (user_id, bank_id, user_bank_account_name, active, balance, created_at, updated_at) \
         VALUES ($1, $2, 'Alice Main', true, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.alice_id)
    .bind(bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // 1. Alice creates a shared loan at 00:01 BRT with 3 exchanges (auto-accepted by Bob)
    let (create_status, alice_loan) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "SHARED 3X LOAN",
            "date": "2026-12-25T00:01",
            "price": -15000,
            "installments_count": 1,
            "paid": true,
            "user_bank_account_id": alice_bank_id
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let alice_loan_id = alice_loan["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_loan_id,
            "entity_id": bob_entity_id,
            "price": -15000,
            "price_to_be_returned": 15000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-01-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-02-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-03-26T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    // 2. Verify Bob's mirrored EXCHANGE preserves 00:01 BRT, auto_applied=true,
    //    and EXCHANGE RETURN has Alice's entity attached (is_payer = false).
    let (_, bob_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    let bob_txs = bob_cash["transactions"].as_array().unwrap();
    assert_eq!(bob_txs.len(), 2);
    let bob_loan_row = bob_txs
        .iter()
        .find(|t| t["cash_transaction_type"].is_null())
        .expect("bob loan parent");
    let bob_return_row = bob_txs
        .iter()
        .find(|t| t["cash_transaction_type"] == "Exchange")
        .expect("bob exchange return");
    assert_eq!(bob_loan_row["date"].as_str().unwrap(), "2026-12-25T00:01");

    let bob_return_id = bob_return_row["id"].as_i64().unwrap();
    let bob_return_entity_links: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM entity_transactions \
         WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 \
           AND entity_id = $2 AND is_payer = false",
    )
    .bind(bob_return_id)
    .bind(alice_entity_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_return_entity_links, 1);

    let (_, convs) = get_json(&app, "/api/v1/conversations", &seeded.bob_token).await;
    let conv_pub = convs["conversations"][0]["public_id"].as_str().unwrap();
    let (_, detail) = get_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}"),
        &seeded.bob_token,
    )
    .await;
    let auto_msg = &detail["messages"][0];
    let auto_msg_id = auto_msg["id"].as_i64().unwrap();
    assert_eq!(auto_msg["action_state"], "accepted");
    assert_eq!(auto_msg["auto_applied"], true);

    // Acknowledge marks acknowledged=true and re-acknowledging is idempotent
    let (ack_status, _) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{auto_msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "acknowledge" }),
    )
    .await;
    assert_eq!(ack_status, StatusCode::OK);
    let (_, detail_after_ack) = get_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}"),
        &seeded.bob_token,
    )
    .await;
    assert_eq!(detail_after_ack["messages"][0]["acknowledged"], true);
    assert_eq!(detail_after_ack["messages"][0]["auto_applied"], true);

    let (reack_status, reack_body) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{auto_msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "acknowledge" }),
    )
    .await;
    assert_eq!(reack_status, StatusCode::OK);
    assert_eq!(reack_body["outcome"], "idempotent");

    // 3. Bob partially pays the 1st installment (-2500 of -5000) using exact frontend payload shape
    let (_, bob_return_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_return_id}"),
        &seeded.bob_token,
    )
    .await;
    let bob_inst_1_id = bob_return_detail["installments"][0]["id"].as_i64().unwrap();
    let (pay_status, _) = post_json(
        &app,
        "/api/v1/cash_installments/pay_multiple",
        &seeded.bob_token,
        serde_json::json!({
            "installment_ids": [bob_inst_1_id],
            "date": "2026-12-30T12:04",
            "price_cents": -2500
        }),
    )
    .await;
    assert_eq!(pay_status, StatusCode::OK);

    // Bob's EXCHANGE RETURN has 4 installments and parent EXCHANGE has 4 exchanges
    let bob_loan_id = bob_loan_row["id"].as_i64().unwrap();
    let bob_return_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(bob_return_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_return_count, 4);
    let bob_parent_ex_count: i32 = sqlx::query_scalar(
        "SELECT exchanges_count FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 AND is_payer = true LIMIT 1",
    )
    .bind(bob_loan_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_parent_ex_count, 4);

    // Alice's EXCHANGE RETURN auto-synced to 4 installments (inst 1 paid = +2500) and parent EXCHANGE has 4 exchanges
    let (_, alice_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.alice_token).await;
    let alice_return_id = alice_cash["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["cash_transaction_type"] == "Exchange")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let (_, alice_return_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{alice_return_id}"),
        &seeded.alice_token,
    )
    .await;
    let alice_insts = alice_return_detail["installments"].as_array().unwrap();
    assert_eq!(alice_insts.len(), 4);
    assert_eq!(alice_insts[0]["price"], 2500);
    assert_eq!(alice_insts[0]["paid"], true);
    assert_eq!(alice_insts[1]["price"], 2500);
    assert_eq!(alice_insts[1]["paid"], false);
    let alice_parent_ex_count: i32 = sqlx::query_scalar(
        "SELECT exchanges_count FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 AND is_payer = true LIMIT 1",
    )
    .bind(alice_loan_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alice_parent_ex_count, 4);

    // Alice's EXCHANGE RETURN inherits Alice's user_bank_account_id
    let alice_return_bank: Option<i64> = sqlx::query_scalar(
        "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1",
    )
    .bind(alice_return_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alice_return_bank, Some(alice_bank_id));

    // Step 5: Bob edits his mirrored EXCHANGE (4 -> 5 exchanges) while inst #1 is paid.
    // Must not fail with FK violation, must preserve paid #1 on both sides,
    // and must update Alice's existing pair in-place without duplicates.
    let put_bob_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/cash_transactions/{bob_loan_id}"))
        .header(AUTHORIZATION, format!("Bearer {}", seeded.bob_token))
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({
                "description": "SHARED 3X LOAN",
                "entity_ids": [alice_entity_id],
                "historical_correction_confirmation": true
            })
            .to_string(),
        ))
        .unwrap();
    let put_bob_resp = app.clone().oneshot(put_bob_req).await.unwrap();
    assert_eq!(put_bob_resp.status(), StatusCode::OK);

    let (bob_up_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.bob_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": bob_loan_id,
            "entity_id": alice_entity_id,
            "price": -15000,
            "price_to_be_returned": -15000,
            "historical_correction_confirmation": true,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -2500, "date": "2026-12-30T12:04" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -2500, "date": "2027-01-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -2500, "date": "2027-02-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -2500, "date": "2027-03-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -5000, "date": "2027-04-26T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(bob_up_status, StatusCode::OK);

    let (_, bob_ret_5) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_return_id}"),
        &seeded.bob_token,
    )
    .await;
    let bob_insts_5 = bob_ret_5["installments"].as_array().unwrap();
    assert_eq!(bob_insts_5.len(), 5);
    assert_eq!(bob_insts_5[0]["paid"], true);
    assert_eq!(bob_insts_5[1]["paid"], false);

    let (_, alice_cash_after_bob_edit) =
        get_json(&app, "/api/v1/cash_transactions", &seeded.alice_token).await;
    assert_eq!(alice_cash_after_bob_edit["transactions"].as_array().unwrap().len(), 2);

    let (_, alice_ret_5) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{alice_return_id}"),
        &seeded.alice_token,
    )
    .await;
    let alice_insts_5 = alice_ret_5["installments"].as_array().unwrap();
    assert_eq!(alice_insts_5.len(), 5);
    assert_eq!(alice_insts_5[0]["paid"], true);
    assert_eq!(alice_insts_5[1]["paid"], false);

    // 4. Full pay on Bob's remaining installments syncs Alice's paid state and emits paid_state_sync
    let (_, bob_ret_4) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_return_id}"),
        &seeded.bob_token,
    )
    .await;
    let unpaid_ids: Vec<i64> = bob_ret_4["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["paid"] == false)
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(unpaid_ids.len(), 4);
    let (full_pay_status, _) = post_json(
        &app,
        "/api/v1/cash_installments/pay_multiple",
        &seeded.bob_token,
        serde_json::json!({
            "installment_ids": unpaid_ids,
            "date": "2027-01-10"
        }),
    )
    .await;
    assert_eq!(full_pay_status, StatusCode::OK);

    let alice_unpaid_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 AND COALESCE(paid, false) = false",
    )
    .bind(alice_return_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alice_unpaid_count, 0);
    let paid_sync_msgs: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE kind = 'paid_state_sync' AND user_id = $1",
    )
    .bind(seeded.bob_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(paid_sync_msgs >= 1);

    // 5. Intent switching on an unpaid shared loan: loan -> reimbursement -> loan
    let (_, alice_loan_2) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "SWITCH TEST",
            "date": "2027-05-01T10:00",
            "price": -4000,
            "installments_count": 1,
            "paid": false
        }),
    )
    .await;
    let loan_2_id = alice_loan_2["transaction"]["id"].as_i64().unwrap();
    let (s1, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": loan_2_id,
            "entity_id": bob_entity_id,
            "price": -4000,
            "price_to_be_returned": 4000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 4000, "date": "2027-05-10" }
            ]
        }),
    )
    .await;
    assert_eq!(s1, StatusCode::OK);
    let bob_child_count_loan: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE user_id = $1 AND description = 'SWITCH TEST' AND cash_transaction_type = 'Exchange'",
    )
    .bind(seeded.bob_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_child_count_loan, 1);

    // Switch loan -> reimbursement removes Bob's child EXCHANGE RETURN
    let (s2, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": loan_2_id,
            "entity_id": bob_entity_id,
            "price": -4000,
            "price_to_be_returned": 4000,
            "friend_notification_intent": "reimbursement",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 4000, "date": "2027-05-10" }
            ]
        }),
    )
    .await;
    assert_eq!(s2, StatusCode::OK);
    let bob_child_count_reimb: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE user_id = $1 AND description = 'SWITCH TEST' AND cash_transaction_type = 'Exchange'",
    )
    .bind(seeded.bob_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_child_count_reimb, 0);

    // Switch reimbursement -> loan recreates Bob's child EXCHANGE RETURN
    let (s3, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": loan_2_id,
            "entity_id": bob_entity_id,
            "price": -4000,
            "price_to_be_returned": 4000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 4000, "date": "2027-05-10" }
            ]
        }),
    )
    .await;
    assert_eq!(s3, StatusCode::OK);
    let bob_child_count_loan_again: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE user_id = $1 AND description = 'SWITCH TEST' AND cash_transaction_type = 'Exchange'",
    )
    .bind(seeded.bob_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(bob_child_count_loan_again, 1);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn shared_reimbursement_recipient_edit_installments_syncs_counterpart() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    // 1. Alice creates a shared reimbursement CashTransaction (-15000, 3 exchanges of +5000)
    let (create_status, alice_tx) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "REIMB 3X",
            "date": "2026-12-30T01:01",
            "price": -15000,
            "installments_count": 1,
            "paid": true,
            "friend_notification_intent": "reimbursement"
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let alice_tx_id = alice_tx["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -15000,
            "price_to_be_returned": 15000,
            "friend_notification_intent": "reimbursement",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-01-28T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-02-28T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 5000, "date": "2027-03-28T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    // 2. Bob got mirrored single reimbursement CashTransaction (-15000, 3 installments)
    let (_, bob_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.bob_token).await;
    let bob_txs = bob_cash["transactions"].as_array().unwrap();
    assert_eq!(bob_txs.len(), 1);
    let bob_tx_id = bob_txs[0]["id"].as_i64().unwrap();
    let (_, bob_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_tx_id}"),
        &seeded.bob_token,
    )
    .await;
    let bob_inst_1_id = bob_detail["installments"][0]["id"].as_i64().unwrap();

    // 3. Bob pays #1 (-5000)
    let (pay1_status, _) = post_json(
        &app,
        "/api/v1/cash_installments/pay_multiple",
        &seeded.bob_token,
        serde_json::json!({
            "installment_ids": [bob_inst_1_id],
            "date": "2026-12-26T01:01",
            "price_cents": -5000
        }),
    )
    .await;
    assert_eq!(pay1_status, StatusCode::OK);

    // 4. Alice partially pays #2 (+2500 of +5000) -> both sides now have 4 installments (#1 & #2 paid)
    let (_, alice_cash) = get_json(&app, "/api/v1/cash_transactions", &seeded.alice_token).await;
    let alice_return_id = alice_cash["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["cash_transaction_type"] == "Exchange")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let (_, alice_ret_detail) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{alice_return_id}"),
        &seeded.alice_token,
    )
    .await;
    let alice_inst_2_id = alice_ret_detail["installments"][1]["id"].as_i64().unwrap();

    let (pay2_status, _) = post_json(
        &app,
        "/api/v1/cash_installments/pay_multiple",
        &seeded.alice_token,
        serde_json::json!({
            "installment_ids": [alice_inst_2_id],
            "date": "2026-12-30T02:02",
            "price_cents": 2500
        }),
    )
    .await;
    assert_eq!(pay2_status, StatusCode::OK);

    // 5. Bob edits his reimbursement CashTransaction 4 -> 5 installments (total -12500 -> -15000)
    // WITHOUT historical_correction_confirmation, because paid installments #1 and #2 are untouched.
    sqlx::query("UPDATE cash_transactions SET price = -12500, starting_price = -12500 WHERE id = $1")
        .bind(bob_tx_id)
        .execute(&pool)
        .await
        .unwrap();

    let (_, bob_detail_4) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_tx_id}"),
        &seeded.bob_token,
    )
    .await;
    let bob_4 = bob_detail_4["installments"].as_array().unwrap();
    assert_eq!(bob_4.len(), 4);

    let patch_req = Request::builder()
        .method("PATCH")
        .uri(format!("/api/v1/cash_transactions/{bob_tx_id}"))
        .header(AUTHORIZATION, format!("Bearer {}", seeded.bob_token))
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({
                "description": "REIMB 3X",
                "price": -15000,
                "installments": [
                    { "id": bob_4[0]["id"], "number": 1, "date": "2026-12-26T01:01", "month": 12, "year": 2026, "price": -5000, "paid": true },
                    { "id": bob_4[1]["id"], "number": 2, "date": "2026-12-30T02:02", "month": 12, "year": 2026, "price": -2500, "paid": true },
                    { "id": bob_4[2]["id"], "number": 3, "date": "2027-02-28T00:00", "month": 2, "year": 2027, "price": -2500, "paid": false },
                    { "id": bob_4[3]["id"], "number": 4, "date": "2027-03-28T09:00", "month": 3, "year": 2027, "price": -2500, "paid": false },
                    { "number": 5, "date": "2027-04-28T09:00", "month": 4, "year": 2027, "price": -2500, "paid": false }
                ]
            })
            .to_string(),
        ))
        .unwrap();
    let patch_resp = app.clone().oneshot(patch_req).await.unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);

    // Assert Bob has -15000 and 5 installments (#1 & #2 still paid)
    let (_, bob_detail_5) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{bob_tx_id}"),
        &seeded.bob_token,
    )
    .await;
    assert_eq!(bob_detail_5["transaction"]["price"], -15000);
    assert_eq!(bob_detail_5["transaction"]["cash_installments_count"], 5);
    let bob_5 = bob_detail_5["installments"].as_array().unwrap();
    assert_eq!(bob_5.len(), 5);
    assert_eq!(bob_5[0]["paid"], true);
    assert_eq!(bob_5[1]["paid"], true);
    assert_eq!(bob_5[4]["paid"], false);
    assert_eq!(bob_5[4]["price"], -2500);

    // Assert notification:update was emitted and auto-applied on Alice's EXCHANGE RETURN & parent EXCHANGE
    let update_msg_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE user_id = $1 AND body = 'notification:update' AND reference_transactable_id = $2",
    )
    .bind(seeded.bob_id)
    .bind(bob_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(update_msg_count, 1);

    let (_, alice_ret_5) = get_json(
        &app,
        &format!("/api/v1/cash_transactions/{alice_return_id}"),
        &seeded.alice_token,
    )
    .await;
    assert_eq!(alice_ret_5["transaction"]["price"], 15000);
    assert_eq!(alice_ret_5["transaction"]["cash_installments_count"], 5);
    let alice_5 = alice_ret_5["installments"].as_array().unwrap();
    assert_eq!(alice_5.len(), 5);
    assert_eq!(alice_5[0]["paid"], true);
    assert_eq!(alice_5[1]["paid"], true);
    assert_eq!(alice_5[4]["paid"], false);
    assert_eq!(alice_5[4]["price"], 2500);

    let alice_parent_ex_count: i32 = sqlx::query_scalar(
        "SELECT exchanges_count FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 AND is_payer = true LIMIT 1",
    )
    .bind(alice_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(alice_parent_ex_count, 5);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn actionable_message_refreshes_bank_account_rollups_on_create_update_and_revert() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));
    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let uniq = Uuid::new_v4().simple().to_string();
    let bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO banks (bank_name, bank_code, created_at, updated_at) VALUES ($1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("RollupBank-{uniq}"))
    .bind(i32::try_from(seeded.bob_id % 800_000 + 150_000).unwrap_or(950_001))
    .fetch_one(&pool)
    .await
    .unwrap();
    let bob_bank_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_bank_accounts (user_id, bank_id, user_bank_account_name, active, balance, cash_transactions_count, cash_transactions_total, created_at, updated_at) \
         VALUES ($1, $2, 'Bob Default', true, 0, 0, 0, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.bob_id)
    .bind(bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_preferences (user_id, default_cash_transaction_user_bank_account_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), NOW()) \
         ON CONFLICT (user_id) DO UPDATE SET default_cash_transaction_user_bank_account_id = EXCLUDED.default_cash_transaction_user_bank_account_id, updated_at = NOW()",
    )
    .bind(seeded.bob_id)
    .bind(i32::try_from(bob_bank_id).unwrap())
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    // 1. Create shared loan (-12000, 2 return exchanges of +6000) -> Bob gets loan (+12000) + return (-12000)
    let (create_status, alice_tx) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "ROLLUP SWITCH",
            "date": "2026-12-25T00:00",
            "price": -12000,
            "installments_count": 1,
            "paid": true,
            "friend_notification_intent": "loan"
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let alice_tx_id = alice_tx["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -12000,
            "price_to_be_returned": 12000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 6000, "date": "2026-12-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 6000, "date": "2027-01-26T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    let (cnt1, tot1): (i32, i32) = sqlx::query_as(
        "SELECT COALESCE(cash_transactions_count, 0), COALESCE(cash_transactions_total, 0) FROM user_bank_accounts WHERE id = $1",
    )
    .bind(bob_bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cnt1, tot1), (2, 0));

    // 2. Switch loan -> reimbursement (-12000): Bob's child EXCHANGE RETURN is deleted, leaving 1 row at -12000
    let (switch_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -12000,
            "price_to_be_returned": 12000,
            "friend_notification_intent": "reimbursement",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 6000, "date": "2026-12-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 6000, "date": "2027-01-26T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(switch_status, StatusCode::OK);

    let (cnt2, tot2): (i32, i32) = sqlx::query_as(
        "SELECT COALESCE(cash_transactions_count, 0), COALESCE(cash_transactions_total, 0) FROM user_bank_accounts WHERE id = $1",
    )
    .bind(bob_bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cnt2, tot2), (1, -12000));

    // 3. Update price on reimbursement (-12000 -> -15000) -> Bob's bank rollup updates to (1, -15000)
    let (upd_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": -15000,
            "price_to_be_returned": 15000,
            "friend_notification_intent": "reimbursement",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 7500, "date": "2026-12-26T09:00" },
                { "bound_type": "standalone", "exchange_type": "monetary", "price": 7500, "date": "2027-01-26T09:00" }
            ]
        }),
    )
    .await;
    assert_eq!(upd_status, StatusCode::OK);

    let (cnt3, tot3): (i32, i32) = sqlx::query_as(
        "SELECT COALESCE(cash_transactions_count, 0), COALESCE(cash_transactions_total, 0) FROM user_bank_accounts WHERE id = $1",
    )
    .bind(bob_bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cnt3, tot3), (1, -15000));

    // 4. Bob reverts the latest accepted message -> mirrored tx deleted, rollup returns to (0, 0)
    let (conv_pub, last_msg_id): (String, i64) = sqlx::query_as(
        "SELECT c.public_id::text, m.id FROM messages m \
         JOIN conversations c ON c.id = m.conversation_id \
         WHERE m.user_id = $1 AND m.action_state = 'accepted' \
         ORDER BY m.id DESC LIMIT 1",
    )
    .bind(seeded.alice_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let (rev_status, _) = post_json(
        &app,
        &format!("/api/v1/conversations/{conv_pub}/messages/{last_msg_id}/actions"),
        &seeded.bob_token,
        serde_json::json!({ "action": "revert" }),
    )
    .await;
    assert_eq!(rev_status, StatusCode::OK);

    let (cnt4, tot4): (i32, i32) = sqlx::query_as(
        "SELECT COALESCE(cash_transactions_count, 0), COALESCE(cash_transactions_total, 0) FROM user_bank_accounts WHERE id = $1",
    )
    .bind(bob_bank_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cnt4, tot4), (0, 0));

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
    let _ = sqlx::query("DELETE FROM banks WHERE id = $1")
        .bind(bank_id)
        .execute(&pool)
        .await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn toggling_unpaid_shared_loan_parent_mirrors_paid_state_to_recipient_parent() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));
    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    // 1. Alice creates an UNPAID shared loan parent (+60000) with 1 return exchange (-60000).
    let (create_status, alice_tx) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "LOAN PARENT SYNC",
            "date": "2026-12-27T23:44",
            "price": 60000,
            "installments_count": 1,
            "paid": false,
            "friend_notification_intent": "loan"
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let alice_tx_id = alice_tx["transaction"]["id"].as_i64().unwrap();
    let alice_inst_id = alice_tx["installments"][0]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": 60000,
            "price_to_be_returned": -60000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -60000, "date": "2026-12-30T21:00" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    let (bob_parent_id, bob_parent_paid): (i64, bool) = sqlx::query_as(
        "SELECT id, COALESCE(paid, false) FROM cash_transactions \
         WHERE user_id = $1 AND reference_transactable_type = 'CashTransaction' \
           AND reference_transactable_id = $2 LIMIT 1",
    )
    .bind(seeded.bob_id)
    .bind(alice_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!bob_parent_paid);

    // 2. Alice toggles paid on her loan parent installment -> Bob's loan parent becomes paid
    //    and an actionable message is emitted for Alice's update.
    let msg_count_before: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE user_id = $1",
    )
    .bind(seeded.alice_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let toggle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/cash_transactions/{alice_tx_id}/installments/{alice_inst_id}/toggle_paid"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.alice_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    let bob_parent_paid_after: bool = sqlx::query_scalar(
        "SELECT COALESCE(paid, false) FROM cash_transactions WHERE id = $1",
    )
    .bind(bob_parent_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        bob_parent_paid_after,
        "recipient loan parent paid state should sync from sender loan parent toggle"
    );

    let bob_inst_paid_after: bool = sqlx::query_scalar(
        "SELECT COALESCE(paid, false) FROM installments \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 LIMIT 1",
    )
    .bind(bob_parent_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(bob_inst_paid_after);

    let msg_count_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE user_id = $1",
    )
    .bind(seeded.alice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        msg_count_after > msg_count_before,
        "toggling sender loan parent paid state should emit an actionable message"
    );

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}

#[tokio::test]
async fn delete_cash_transaction_with_exchange_child_succeeds_without_fk_error() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_friends(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));
    sqlx::query(
        "UPDATE friendships SET policies = '{\"auto_accept_actionable_messages\": true}'::jsonb WHERE id = $1",
    )
    .bind(seeded.friendship_id)
    .execute(&pool)
    .await
    .unwrap();

    let (_, bob_entity) = post_json(
        &app,
        "/api/v1/entities",
        &seeded.alice_token,
        serde_json::json!({ "entity_name": "Bob", "friendship_id": seeded.friendship_id }),
    )
    .await;
    let bob_entity_id = bob_entity["id"].as_i64().unwrap();

    let (create_status, alice_tx) = post_json(
        &app,
        "/api/v1/cash_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "description": "DELETE WITH EXCHANGE",
            "date": "2026-12-27T23:44",
            "price": 60000,
            "installments_count": 1,
            "paid": true,
            "friend_notification_intent": "loan"
        }),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED);
    let alice_tx_id = alice_tx["transaction"]["id"].as_i64().unwrap();

    let (ex_status, _) = post_json(
        &app,
        "/api/v1/entity_transactions",
        &seeded.alice_token,
        serde_json::json!({
            "transactable_type": "CashTransaction",
            "transactable_id": alice_tx_id,
            "entity_id": bob_entity_id,
            "price": 60000,
            "price_to_be_returned": -60000,
            "friend_notification_intent": "loan",
            "exchanges": [
                { "bound_type": "standalone", "exchange_type": "monetary", "price": -60000, "date": "2026-12-30T21:00" }
            ]
        }),
    )
    .await;
    assert_eq!(ex_status, StatusCode::OK);

    let child_id: i64 = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND reference_transactable_type = 'CashTransaction' \
           AND reference_transactable_id = $2 AND cash_transaction_type = 'Exchange' LIMIT 1",
    )
    .bind(seeded.alice_id)
    .bind(alice_tx_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let del_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!(
                    "/api/v1/cash_transactions/{alice_tx_id}?historical_correction_confirmation=true"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.alice_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE id = ANY($1)",
    )
    .bind(vec![alice_tx_id, child_id])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0);

    cleanup(&pool, &[seeded.alice_id, seeded.bob_id]).await;
}
