use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_jobs::run_ocr_extraction_pass;
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use sqlx::PgPool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tower::ServiceExt;
use uuid::Uuid;

fn load_env_into(vars: &mut HashMap<String, String>, path: &Path) {
    if let Ok(iter) = dotenvy::from_path_iter(path) {
        for item in iter.flatten() {
            vars.insert(item.0, item.1);
        }
    }
}

fn test_config(storage_root: &Path) -> AppConfig {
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
    vars.insert("JWT_SECRET".to_owned(), "push-async-secret".to_owned());
    vars.insert(
        "STORAGE_ROOT".to_owned(),
        storage_root.to_string_lossy().into_owned(),
    );
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn seed_user_and_context(pool: &PgPool, secret: &str) -> (i64, i64, String) {
    let tag = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, public_id, created_at, updated_at) \
         VALUES ($1, 'hash', $2, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(format!("push_{tag}@example.com"))
    .bind(&tag[..16])
    .fetch_one(pool)
    .await
    .expect("insert user");

    let context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Personal', true, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("insert context");

    let token = issue_token(
        secret,
        user_id,
        Some(context_id),
        TokenKind::Access,
        Duration::hours(1),
    )
    .expect("issue token");

    (user_id, context_id, token)
}

async fn cleanup_user(pool: &PgPool, user_id: i64, context_id: i64) {
    let _ = sqlx::query("DELETE FROM subscriptions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM active_storage_attachments WHERE record_type = 'FiscalReceiptDraft' \
         AND record_id IN (SELECT id FROM fiscal_receipt_drafts WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM fiscal_receipt_drafts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM active_storage_blobs WHERE id NOT IN (SELECT blob_id FROM active_storage_attachments)",
    )
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)",
    )
    .bind(context_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE context_id = $1")
        .bind(context_id)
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
    token: &str,
    payload: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));
    let body = match payload {
        Some(v) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app
        .clone()
        .oneshot(builder.body(body).expect("req"))
        .await
        .expect("exec");
    let status = resp.status();
    let json = serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
        .unwrap_or(serde_json::Value::Null);
    (status, json)
}

#[tokio::test]
async fn push_subscription_lifecycle_and_due_payment_reminders() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("push_flow_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let (user_id, context_id, token) = seed_user_and_context(&pool, &cfg.jwt_secret).await;
    let (other_id, other_ctx, other_token) = seed_user_and_context(&pool, &cfg.jwt_secret).await;

    let (st, created) = send_json(
        &app,
        "POST",
        "/api/v1/push_subscriptions",
        &token,
        Some(serde_json::json!({
            "endpoint": "https://fcm.example.com/push/abc",
            "p256dh": "key-p256dh",
            "auth": "key-auth",
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sub_id = created["id"].as_i64().expect("sub id");

    // Cross-user delete blocked (404)
    let (steal_st, _) = send_json(
        &app,
        "DELETE",
        &format!("/api/v1/push_subscriptions/{sub_id}"),
        &other_token,
        None,
    )
    .await;
    assert_eq!(steal_st, StatusCode::NOT_FOUND);

    // Seed overdue installment and verify reminders endpoint
    let cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
         (user_id, context_id, description, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'Water Bill', timezone('UTC', now()) - interval '2 days', 12, 2026, -7500, -7500, false, 1, timezone('UTC', now()), timezone('UTC', now())) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_one(&pool)
    .await
    .expect("cash_tx");
    sqlx::query(
        "INSERT INTO installments \
         (installment_type, cash_transaction_id, number, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ('CashInstallment', $1, 1, timezone('UTC', now()) - interval '2 days', 12, 2026, -7500, -7500, false, 1, timezone('UTC', now()), timezone('UTC', now()))",
    )
    .bind(cash_id)
    .execute(&pool)
    .await
    .expect("inst");

    let (due_st, due_json) =
        send_json(&app, "GET", "/api/v1/reminders/due_payments", &token, None).await;
    assert_eq!(due_st, StatusCode::OK);
    assert_eq!(due_json["overdue_count"], 1);
    assert_eq!(due_json["items"][0]["bucket"], "overdue");

    cleanup_user(&pool, other_id, other_ctx).await;
    cleanup_user(&pool, user_id, context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}

#[tokio::test]
async fn async_ocr_upload_returns_202_and_worker_completes_draft() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("async_ocr_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let (user_id, context_id, token) = seed_user_and_context(&pool, &cfg.jwt_secret).await;
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/files/ocr_naruto_08/clear_cupom.jpg"),
    )
    .expect("read cupom");

    let boundary = "----asyncocr777";
    let mut multipart = Vec::new();
    multipart.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"clear_cupom.jpg\"\r\n\
             Content-Type: image/jpeg\r\n\r\n"
        )
        .as_bytes(),
    );
    multipart.extend_from_slice(&bytes);
    multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/fiscal_drafts/ocr_upload")
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart))
        .expect("req");
    let resp = app.clone().oneshot(req).await.expect("exec");
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let queued: serde_json::Value =
        serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
            .expect("json");
    assert_eq!(queued["ocr_queued"], true);
    assert_eq!(queued["status"], "processing");
    let draft_id = queued["draft_id"].as_i64().expect("draft_id");

    // Run worker OCR pass asynchronously
    let (ok_cnt, err_cnt) =
        run_ocr_extraction_pass(&pool, &storage_root, &cfg.jwt_secret, 10)
            .await
            .expect("worker ocr");
    assert_eq!((ok_cnt, err_cnt), (1, 0));

    let (show_st, ready) = send_json(
        &app,
        "GET",
        &format!("/api/v1/fiscal_drafts/{draft_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(show_st, StatusCode::OK);
    assert_eq!(ready["status"], "ready");
    assert_eq!(ready["payload"]["total_cents"], 8529);

    cleanup_user(&pool, user_id, context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}
