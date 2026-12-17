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
