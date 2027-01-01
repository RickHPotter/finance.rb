use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_fiscal::verify_identity_token;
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
    vars.insert("JWT_SECRET".to_owned(), "fiscal-imports-secret".to_owned());
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

struct SeedData {
    user_id: i64,
    context_id: i64,
    cash_tx_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeedData {
    let tag = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, public_id, created_at, updated_at) \
         VALUES ($1, 'hash', $2, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(format!("fiscal_{tag}@example.com"))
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

    let cash_tx_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
         (user_id, context_id, description, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'NF-e Linked Tx', '2026-12-01 12:00:00', 12, 2026, -10995, -10995, true, 1, timezone('UTC', now()), timezone('UTC', now())) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_one(pool)
    .await
    .expect("insert cash_tx");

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
        cash_tx_id,
        token,
    }
}

async fn cleanup_user(pool: &PgPool, user_id: i64, context_id: i64) {
    let _ = sqlx::query("DELETE FROM fiscal_document_links WHERE user_id = $1")
        .bind(user_id)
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
    uri: &str,
    token: &str,
    payload: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .expect("build json req");
    let resp = app.clone().oneshot(req).await.expect("exec json req");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

#[tokio::test]
async fn fiscal_xml_multipart_parse_identity_token_and_duplicate_link_detection() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));
    let seed = seed_user(&pool, &cfg.jwt_secret).await;

    let xml_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/fixtures/files/fiscal_naruto_07/discount_55.xml");
    let xml_bytes = std::fs::read(&xml_path).expect("read discount_55.xml");

    let boundary = "----fiscalboundary123";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"discount_55.xml\"\r\n\
             Content-Type: application/xml\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(&xml_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/fiscal_imports/parse")
        .header(AUTHORIZATION, format!("Bearer {}", seed.token))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("build multipart");
    let resp = app.clone().oneshot(req).await.expect("exec");
    assert_eq!(resp.status(), StatusCode::OK);
    let first: serde_json::Value =
        serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
            .expect("json");
    assert_eq!(first["duplicate_transaction"], false);
    assert_eq!(first["draft"]["total_cents"], 10995);
    assert_eq!(first["draft"]["discount_cents"], 1000);
    assert_eq!(first["draft"]["difference_cents"], 0);

    let access_key = first["resolved_access_key"].as_str().expect("access key");
    let token_str = first["draft"]["identity_token"].as_str().expect("token");
    assert_eq!(
        verify_identity_token(&cfg.jwt_secret, token_str, seed.user_id)
            .expect("verified")
            .as_str(),
        access_key
    );

    let (link_status, _) = send_json(
        &app,
        "/api/v1/fiscal_document_links",
        &seed.token,
        serde_json::json!({
            "access_key": access_key,
            "transactable_type": "CashTransaction",
            "transactable_id": seed.cash_tx_id,
        }),
    )
    .await;
    assert_eq!(link_status, StatusCode::CREATED);

    // Re-parsing the same XML reports duplicate_transaction = true
    let (dup_status, second) = send_json(
        &app,
        "/api/v1/fiscal_imports/parse",
        &seed.token,
        serde_json::json!({ "xml": String::from_utf8(xml_bytes).expect("utf8") }),
    )
    .await;
    assert_eq!(dup_status, StatusCode::OK);
    assert_eq!(second["duplicate_transaction"], true);

    // Model 55 raw key without XML rejected
    let (m55_status, m55_body) = send_json(
        &app,
        "/api/v1/fiscal_imports/parse",
        &seed.token,
        serde_json::json!({ "source": access_key }),
    )
    .await;
    assert_eq!(m55_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(m55_body["error_key"], "nfe_xml_required");

    cleanup_user(&pool, seed.user_id, seed.context_id).await;
}

async fn post_multipart_file(
    app: &axum::Router,
    token: &str,
    filename: &str,
    content_type: &str,
    file_bytes: &[u8],
) -> (StatusCode, serde_json::Value) {
    let boundary = "----ocrboundary998";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
             Content-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/fiscal_imports/parse")
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("build ocr multipart req");
    let resp = app.clone().oneshot(req).await.expect("exec");
    let status = resp.status();
    let json = serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
        .unwrap_or(serde_json::Value::Null);
    (status, json)
}

#[tokio::test]
async fn ocr_multipart_parse_extracts_cupom_and_rejects_unreadable() {
    let cfg = test_config();
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));
    let seed = seed_user(&pool, &cfg.jwt_secret).await;

    let ocr_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/fixtures/files/ocr_naruto_08");
    let clear_bytes = std::fs::read(ocr_dir.join("clear_cupom.jpg")).expect("clear_cupom.jpg");
    let (clear_status, clear_json) = post_multipart_file(
        &app,
        &seed.token,
        "clear_cupom.jpg",
        "image/jpeg",
        &clear_bytes,
    )
    .await;
    assert_eq!(clear_status, StatusCode::OK);
    assert_eq!(clear_json["draft"]["source"], "ocr");
    assert_eq!(clear_json["draft"]["total_cents"], 8529);
    assert!(clear_json["ocr_review"]["field_confidences"].is_object());

    let bad_bytes = std::fs::read(ocr_dir.join("unreadable.jpg")).expect("unreadable.jpg");
    let (bad_status, bad_json) = post_multipart_file(
        &app,
        &seed.token,
        "unreadable.jpg",
        "image/jpeg",
        &bad_bytes,
    )
    .await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_json["error_key"], "ocr_empty_output");

    cleanup_user(&pool, seed.user_id, seed.context_id).await;
}
