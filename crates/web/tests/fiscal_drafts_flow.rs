use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{
    AppConfig, PoolSettings, connect_pool, create_ocr_draft_with_status,
};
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
    vars.insert("JWT_SECRET".to_owned(), "fiscal-drafts-secret".to_owned());
    vars.insert(
        "STORAGE_ROOT".to_owned(),
        storage_root.to_string_lossy().into_owned(),
    );
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

struct SeedData {
    user_id: i64,
    context_id: i64,
    leaf_category_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeedData {
    let tag = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, public_id, created_at, updated_at) \
         VALUES ($1, 'hash', $2, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(format!("fdraft_{tag}@example.com"))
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

    let leaf_category_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, created_at, updated_at) \
         VALUES ($1, 'Groceries', false, true, '#0f172a', 'automatic', timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("insert category");

    let token = issue_token(
        secret,
        user_id,
        Some(context_id),
        TokenKind::Access,
        Duration::hours(1),
    )
    .expect("issue token");

    SeedData {
        user_id,
        context_id,
        leaf_category_id,
        token,
    }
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
    let _ = sqlx::query("DELETE FROM fiscal_document_links WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM fiscal_receipt_drafts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM line_items WHERE transactable_type = 'CashTransaction' \
         AND transactable_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)",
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
    let _ = sqlx::query("DELETE FROM installments WHERE cash_transaction_id IN (SELECT id FROM cash_transactions WHERE context_id = $1)")
        .bind(context_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE context_id = $1")
        .bind(context_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM active_storage_attachments WHERE record_type = 'CashTransaction' OR record_type = 'FiscalReceiptDraft'")
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM active_storage_blobs WHERE id NOT IN (SELECT blob_id FROM active_storage_attachments)")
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
async fn fiscal_draft_duplicate_guard_and_cash_conversion_with_line_items() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("fiscal_drafts_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));
    let seed = seed_user(&pool, &cfg.jwt_secret).await;

    let xml_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/fixtures/files/fiscal_naruto_07/discount_55.xml");
    let xml = std::fs::read_to_string(xml_path).expect("discount_55.xml");

    let (parse_status, parsed) = send_json(
        &app,
        "POST",
        "/api/v1/fiscal_imports/parse",
        &seed.token,
        Some(serde_json::json!({ "xml": xml })),
    )
    .await;
    assert_eq!(parse_status, StatusCode::OK);
    let draft_payload = parsed["draft"].clone();

    let (create_status, created) = send_json(
        &app,
        "POST",
        "/api/v1/fiscal_drafts",
        &seed.token,
        Some(serde_json::json!({ "draft": draft_payload.clone() })),
    )
    .await;
    assert_eq!(create_status, StatusCode::CREATED, "resp: {created}");
    let draft_id = created["id"].as_i64().expect("draft id");

    // Second unconfirmed save conflicts (409)
    let (dup_status, dup_body) = send_json(
        &app,
        "POST",
        "/api/v1/fiscal_drafts",
        &seed.token,
        Some(serde_json::json!({ "draft": draft_payload.clone() })),
    )
    .await;
    assert_eq!(dup_status, StatusCode::CONFLICT);
    assert_eq!(dup_body["error_key"], "duplicate_fiscal_draft");

    // Confirm conversion to CashTransaction with discount line item sync
    let (conv_status, conv_body) = send_json(
        &app,
        "POST",
        &format!("/api/v1/fiscal_drafts/{draft_id}/convert_cash"),
        &seed.token,
        Some(serde_json::json!({
            "category_id": seed.leaf_category_id,
            "date": "2026-12-01",
            "attach_line_items": true,
        })),
    )
    .await;
    assert_eq!(conv_status, StatusCode::CREATED, "conv: {conv_body}");
    assert_eq!(conv_body["transactable_type"], "CashTransaction");
    assert_eq!(conv_body["line_items_count"], 2);
    assert!(conv_body["linked_access_key"].is_string());

    // Draft removed after consume, list now empty
    let (list_status, list_body) =
        send_json(&app, "GET", "/api/v1/fiscal_drafts", &seed.token, None).await;
    assert_eq!(list_status, StatusCode::OK);
    assert_eq!(list_body["drafts"].as_array().expect("arr").len(), 0);

    cleanup_user(&pool, seed.user_id, seed.context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}

#[tokio::test]
async fn failed_ocr_draft_retry_extracts_attached_cupom_and_becomes_ready() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("fiscal_retry_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));
    let seed = seed_user(&pool, &cfg.jwt_secret).await;

    let failed_row = create_ocr_draft_with_status(
        &pool,
        seed.user_id,
        "failed",
        serde_json::json!({}),
        Some("temporary timeout"),
    )
    .await
    .expect("create failed draft");

    let img_bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/files/ocr_naruto_08/clear_cupom.jpg"),
    )
    .expect("read clear_cupom.jpg");
    let boundary = "----retryboundary111";
    let mut multipart = Vec::new();
    multipart.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"record_type\"\r\n\r\nFiscalReceiptDraft\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"record_id\"\r\n\r\n{}\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nsource\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"clear_cupom.jpg\"\r\n\
             Content-Type: image/jpeg\r\n\r\n",
            failed_row.id
        )
        .as_bytes(),
    );
    multipart.extend_from_slice(&img_bytes);
    multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let up_req = Request::builder()
        .method("POST")
        .uri("/api/v1/attachments")
        .header(AUTHORIZATION, format!("Bearer {}", seed.token))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart))
        .expect("build upload req");
    let up_resp = app.clone().oneshot(up_req).await.expect("upload");
    assert_eq!(up_resp.status(), StatusCode::CREATED);

    let (retry_status, retried) = send_json(
        &app,
        "POST",
        &format!("/api/v1/fiscal_drafts/{}/retry_ocr", failed_row.id),
        &seed.token,
        None,
    )
    .await;
    assert_eq!(retry_status, StatusCode::OK, "retry: {retried}");
    assert_eq!(retried["status"], "ready");
    assert_eq!(retried["payload"]["total_cents"], 8529);

    cleanup_user(&pool, seed.user_id, seed.context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}
