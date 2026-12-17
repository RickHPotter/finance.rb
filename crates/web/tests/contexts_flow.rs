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
        "contexts-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct TestAccount {
    user_id: i64,
    main_context_id: i64,
    token: String,
}

async fn seed_account(pool: &PgPool, secret: &str) -> TestAccount {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("ctx-{tag}@example.com"))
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

    sqlx::query(
        "INSERT INTO user_preferences (user_id, active_context_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), NOW())",
    )
    .bind(user_id)
    .bind(i32::try_from(main_context_id).unwrap())
    .execute(pool)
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

    TestAccount {
        user_id,
        main_context_id,
        token,
    }
}

async fn cleanup_account(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' \
         AND cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM budgets WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_preferences WHERE user_id = $1")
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

async fn send_authed(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    payload: Option<serde_json::Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));

    let body = if let Some(json) = payload {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(json.to_string())
    } else {
        Body::empty()
    };

    app.clone().oneshot(builder.body(body).unwrap()).await.unwrap()
}

#[tokio::test]
async fn context_create_duplicate_and_switch_flow() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_account(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let create_resp = send_authed(
        &app,
        "POST",
        "/api/v1/contexts",
        &alice.token,
        Some(serde_json::json!({
            "name": "Scenario 2027",
            "description": "What-if budget",
            "source_context_id": alice.main_context_id
        })),
    )
    .await;
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created = json_body(create_resp).await;
    let derived_id = created["id"].as_i64().unwrap();
    assert_eq!(created["main"], false);
    assert!(created["scenario_key"].as_str().is_some());

    let dup_resp = send_authed(
        &app,
        "POST",
        "/api/v1/contexts",
        &alice.token,
        Some(serde_json::json!({ "name": "Scenario 2027" })),
    )
    .await;
    assert_eq!(dup_resp.status(), StatusCode::CONFLICT);
    assert_eq!(json_body(dup_resp).await["error_key"], "context_name_taken");

    let switch_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{derived_id}/switch"),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(switch_resp.status(), StatusCode::OK);
    assert_eq!(
        json_body(switch_resp).await["active_context"]["id"],
        derived_id
    );

    cleanup_account(&pool, alice.user_id).await;
}

#[tokio::test]
async fn context_archive_unarchive_and_delete_guards() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_account(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let create_resp = send_authed(
        &app,
        "POST",
        "/api/v1/contexts",
        &alice.token,
        Some(serde_json::json!({ "name": "Disposable" })),
    )
    .await;
    let derived_id = json_body(create_resp).await["id"].as_i64().unwrap();

    // Switch to derived, then archive -> resets active_context_id to main
    let _ = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{derived_id}/switch"),
        &alice.token,
        None,
    )
    .await;

    let del_unarchived = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/contexts/{derived_id}"),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(del_unarchived.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(del_unarchived).await["error_key"],
        "context_archive_required"
    );

    let archive_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{derived_id}/archive"),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(archive_resp.status(), StatusCode::OK);
    assert!(json_body(archive_resp).await["archived_at"].as_str().is_some());

    let pref_active: Option<i32> =
        sqlx::query_scalar("SELECT active_context_id FROM user_preferences WHERE user_id = $1")
            .bind(alice.user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pref_active.map(i64::from), Some(alice.main_context_id));

    let unarchive_resp = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{derived_id}/unarchive"),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(unarchive_resp.status(), StatusCode::OK);
    assert!(json_body(unarchive_resp).await["archived_at"].is_null());

    // Archive again and delete -> 204
    let _ = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{derived_id}/archive"),
        &alice.token,
        None,
    )
    .await;
    let del_ok = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/contexts/{derived_id}"),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(del_ok.status(), StatusCode::NO_CONTENT);

    let archive_main = send_authed(
        &app,
        "PATCH",
        &format!("/api/v1/contexts/{}/archive", alice.main_context_id),
        &alice.token,
        None,
    )
    .await;
    assert_eq!(archive_main.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(archive_main).await["error_key"],
        "main_context_forbidden"
    );

    cleanup_account(&pool, alice.user_id).await;
}

#[tokio::test]
async fn context_isolation_blocks_cross_user_access_and_headers() {
    let config = test_config();
    let secret = config.jwt_secret.clone();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let alice = seed_account(&pool, &secret).await;
    let bob = seed_account(&pool, &secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    // Alice tries to read Bob's context by ID -> 404
    let show_bob = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/contexts/{}", bob.main_context_id))
                .header(AUTHORIZATION, format!("Bearer {}", alice.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(show_bob.status(), StatusCode::NOT_FOUND);

    // Alice tries X-Context-Id set to Bob's context -> 404
    let header_spoof = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/contexts")
                .header(AUTHORIZATION, format!("Bearer {}", alice.token))
                .header("x-context-id", bob.main_context_id.to_string())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(header_spoof.status(), StatusCode::NOT_FOUND);

    // Alice lists her own contexts -> sees only Alice's main context
    let list_alice = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/contexts")
                .header(AUTHORIZATION, format!("Bearer {}", alice.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_alice.status(), StatusCode::OK);
    let body = json_body(list_alice).await;
    assert_eq!(body["active_context_id"], alice.main_context_id);
    assert_eq!(body["contexts"].as_array().unwrap().len(), 1);

    cleanup_account(&pool, alice.user_id).await;
    cleanup_account(&pool, bob.user_id).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cloning_a_context_deep_copies_ledger_transactions_installments_and_budgets() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let seeded = seed_account(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let cash_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (description, date, month, year, starting_price, price, paid, cash_installments_count, user_id, context_id, created_at, updated_at) \
         VALUES ('Main Rent', '2027-02-01', 2, 2027, -10000, -10000, false, 1, $1, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(seeded.user_id)
    .bind(seeded.main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ('CashInstallment', $1, 1, '2027-02-01', 2, 2027, -10000, -10000, false, 1, NOW(), NOW())",
    )
    .bind(cash_tx_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO budgets \
            (description, month, year, value, starting_value, remaining_value, balance, inclusive, active, user_id, context_id, created_at, updated_at) \
         VALUES ('[ Food ]', 2, 2027, -50000, -50000, -50000, 0, true, true, $1, $2, NOW(), NOW())",
    )
    .bind(seeded.user_id)
    .bind(seeded.main_context_id)
    .execute(&pool)
    .await
    .unwrap();

    let clone_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/contexts")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "name": "Scenario Clone",
                        "source_context_id": seeded.main_context_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clone_res.status(), StatusCode::CREATED);
    let cloned_ctx_id = json_body(clone_res).await["id"].as_i64().unwrap();

    let cloned_tx_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE user_id = $1 AND context_id = $2",
    )
    .bind(seeded.user_id)
    .bind(cloned_ctx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cloned_tx_count, 1);

    let cloned_inst_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments i JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE ct.user_id = $1 AND ct.context_id = $2",
    )
    .bind(seeded.user_id)
    .bind(cloned_ctx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cloned_inst_count, 1);

    let cloned_budget_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM budgets WHERE user_id = $1 AND context_id = $2",
    )
    .bind(seeded.user_id)
    .bind(cloned_ctx_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cloned_budget_count, 1);

    // Archive and delete the cloned context -> purges dependent cloned rows while leaving Main intact
    let archive_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/contexts/{cloned_ctx_id}/archive"))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(archive_res.status(), StatusCode::OK);

    let delete_res = app
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/contexts/{cloned_ctx_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(delete_res.status(), StatusCode::NO_CONTENT);

    let ctx_remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM contexts WHERE id = $1")
        .bind(cloned_ctx_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(ctx_remaining, 0);

    let main_tx_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cash_transactions WHERE user_id = $1 AND context_id = $2",
    )
    .bind(seeded.user_id)
    .bind(seeded.main_context_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(main_tx_count, 1);

    cleanup_account(&pool, seeded.user_id).await;
}
