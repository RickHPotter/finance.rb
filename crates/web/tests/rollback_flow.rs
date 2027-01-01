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
    vars.insert("JWT_SECRET".to_owned(), "rollback-integration-secret".to_owned());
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

async fn seed_user(pool: &PgPool, secret: &str) -> (i64, String) {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("rb-{tag}@example.com"))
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

    let token = issue_token(secret, user_id, Some(ctx_id), TokenKind::Access, Duration::hours(1)).unwrap();
    (user_id, token)
}

async fn cleanup_user(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM piggy_banks WHERE source_cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM contexts WHERE user_id = $1").bind(user_id).execute(pool).await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(pool).await;
}

#[tokio::test]
async fn rollback_preview_execute_idempotency_and_newer_version_conflict() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (_, cash) = send_json(
        &app,
        "POST",
        "/api/v1/cash_transactions",
        &token,
        Some(serde_json::json!({
            "description": "Reserva Rollback",
            "date": "2027-03-01",
            "price": -20_000,
            "installments_count": 1
        })),
    )
    .await;
    let src_id = cash["transaction"]["id"].as_i64().unwrap();

    let (pb_st, pb) = send_json(
        &app,
        "POST",
        "/api/v1/piggy_banks",
        &token,
        Some(serde_json::json!({
            "source_cash_transaction_id": src_id,
            "return_date": "2027-08-01",
            "return_price": 20_000
        })),
    )
    .await;
    assert_eq!(pb_st, StatusCode::CREATED);
    let pb_id = pb["id"].as_i64().unwrap();

    let (upd_st, _) = send_json(
        &app,
        "PATCH",
        &format!("/api/v1/piggy_banks/{pb_id}"),
        &token,
        Some(serde_json::json!({ "return_price": 25_000 })),
    )
    .await;
    assert_eq!(upd_st, StatusCode::OK);

    assert_rollback_cycle(&app, &token, pb_id).await;
    cleanup_user(&pool, user_id).await;
}

async fn assert_rollback_cycle(app: &axum::Router, token: &str, pb_id: i64) {
    let (_, ops_res) = send_json(app, "GET", "/api/v1/audit_operations", token, None).await;
    let ops = ops_res["operations"].as_array().unwrap();
    let update_op_id = ops[0]["id"].as_str().unwrap().to_owned();
    let create_op_id = ops[1]["id"].as_str().unwrap().to_owned();

    let (conf_st, conf_prev) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{create_op_id}/rollback/preview"),
        token,
        None,
    )
    .await;
    assert_eq!(conf_st, StatusCode::OK);
    assert_eq!(conf_prev["state"], "conflicted");

    let (prev_st, prev) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{update_op_id}/rollback/preview"),
        token,
        None,
    )
    .await;
    assert_eq!(prev_st, StatusCode::OK);
    assert_eq!(prev["state"], "previewable");
    assert_eq!(prev["rows"][0]["action"], "update");
    let digest = prev["preview_digest"].as_str().unwrap().to_owned();

    let (stale_st, stale_res) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{update_op_id}/rollback"),
        token,
        Some(serde_json::json!({ "preview_digest": "bad-digest" })),
    )
    .await;
    assert_eq!(stale_st, StatusCode::CONFLICT);
    assert_eq!(stale_res["reason_code"], "stale_preview");

    let (rb_st, rb_res) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{update_op_id}/rollback"),
        token,
        Some(serde_json::json!({ "preview_digest": digest })),
    )
    .await;
    assert_eq!(rb_st, StatusCode::OK);
    assert_eq!(rb_res["status"], "applied");
    let rb_op_id = rb_res["rollback_operation_id"].as_str().unwrap().to_owned();

    let (_, refreshed_pb) = send_json(app, "GET", &format!("/api/v1/piggy_banks/{pb_id}"), token, None).await;
    assert_eq!(refreshed_pb["return_price"], 20_000);
    assert_eq!(refreshed_pb["return_total_price"], 20_000);

    let (dup_st, dup_res) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{update_op_id}/rollback"),
        token,
        Some(serde_json::json!({ "preview_digest": prev["preview_digest"] })),
    )
    .await;
    assert_eq!(dup_st, StatusCode::OK);
    assert_eq!(dup_res["status"], "duplicate");
    assert_eq!(dup_res["rollback_operation_id"], rb_op_id);

    let (_, rb_prev) = send_json(
        app,
        "POST",
        &format!("/api/v1/audit_operations/{rb_op_id}/rollback/preview"),
        token,
        None,
    )
    .await;
    assert_eq!(rb_prev["state"], "read_only");
}

#[tokio::test]
async fn global_category_and_entity_audits_are_visible_and_rollbackable() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default()).await.unwrap();
    let (user_id, token) = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let (cat_st, cat_res) = send_json(
        &app,
        "POST",
        "/api/v1/categories",
        &token,
        Some(serde_json::json!({ "category_name": "Rollback Cat", "colour": "#336699" })),
    )
    .await;
    assert_eq!(cat_st, StatusCode::CREATED);
    let cat_id = cat_res["id"].as_i64().unwrap();

    let (ent_st, ent_res) = send_json(
        &app,
        "POST",
        "/api/v1/entities",
        &token,
        Some(serde_json::json!({ "entity_name": "Rollback Entity" })),
    )
    .await;
    assert_eq!(ent_st, StatusCode::CREATED);
    let ent_id = ent_res["id"].as_i64().unwrap();

    let (_, ops_res) = send_json(&app, "GET", "/api/v1/audit_operations", &token, None).await;
    let ops = ops_res["operations"].as_array().unwrap();
    let cat_op = ops
        .iter()
        .find(|o| o["metadata"]["action"] == "create_category")
        .expect("create_category audit must be visible")
        .clone();
    let ent_op = ops
        .iter()
        .find(|o| o["metadata"]["action"] == "create_entity")
        .expect("create_entity audit must be visible")
        .clone();

    for (op_id, label) in [
        (cat_op["id"].as_str().unwrap(), "category"),
        (ent_op["id"].as_str().unwrap(), "entity"),
    ] {
        let (prev_st, prev) = send_json(
            &app,
            "POST",
            &format!("/api/v1/audit_operations/{op_id}/rollback/preview"),
            &token,
            None,
        )
        .await;
        assert_eq!(prev_st, StatusCode::OK, "{label} preview status");
        assert_eq!(prev["state"], "previewable", "{label} preview state");
        let digest = prev["preview_digest"].as_str().unwrap();

        let (rb_st, rb_res) = send_json(
            &app,
            "POST",
            &format!("/api/v1/audit_operations/{op_id}/rollback"),
            &token,
            Some(serde_json::json!({ "preview_digest": digest })),
        )
        .await;
        assert_eq!(rb_st, StatusCode::OK, "{label} rollback status");
        assert_eq!(rb_res["status"], "applied", "{label} rollback applied");
    }

    let cat_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM categories WHERE id = $1)")
            .bind(cat_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let ent_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM entities WHERE id = $1)")
            .bind(ent_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!cat_exists);
    assert!(!ent_exists);

    cleanup_user(&pool, user_id).await;
}
