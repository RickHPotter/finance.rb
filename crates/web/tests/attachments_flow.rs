use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_fiscal::sharded_blob_path;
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
    vars.insert("JWT_SECRET".to_owned(), "attachments-secret".to_owned());
    vars.insert(
        "STORAGE_ROOT".to_owned(),
        storage_root.to_string_lossy().into_owned(),
    );
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

struct SeedUser {
    user_id: i64,
    context_id: i64,
    cash_tx_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeedUser {
    let unique = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, public_id, created_at, updated_at) \
         VALUES ($1, 'hash', $2, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(format!("att_{unique}@example.com"))
    .bind(&unique[..16])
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
         VALUES ($1, $2, 'Receipt Test', '2026-12-01 12:00:00', 12, 2026, -2500, -2500, true, 1, timezone('UTC', now()), timezone('UTC', now())) \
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

    SeedUser {
        user_id,
        context_id,
        cash_tx_id,
        token,
    }
}

async fn cleanup_user(pool: &PgPool, user_id: i64, context_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM active_storage_attachments WHERE record_type = 'CashTransaction' \
         AND record_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query(
        "DELETE FROM active_storage_blobs WHERE id NOT IN (SELECT blob_id FROM active_storage_attachments)",
    )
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

fn multipart_body(
    boundary: &str,
    record_type: &str,
    record_id: i64,
    filename: &str,
    file_ct: &str,
    file_bytes: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    let header_fields = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"record_type\"\r\n\r\n{record_type}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"record_id\"\r\n\r\n{record_id}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
         Content-Type: {file_ct}\r\n\r\n"
    );
    out.extend_from_slice(header_fields.as_bytes());
    out.extend_from_slice(file_bytes);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

async fn send_multipart(
    app: &axum::Router,
    token: &str,
    boundary: &str,
    body: Vec<u8>,
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/attachments")
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("build multipart request");

    let resp = app.clone().oneshot(req).await.expect("execute request");
    let status = resp.status();
    let raw = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let json = serde_json::from_slice(&raw).unwrap_or(serde_json::Value::Null);
    (status, json)
}

async fn send_authed(app: &axum::Router, method: &str, uri: &str, token: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("build authed request");
    let resp = app.clone().oneshot(req).await.expect("execute request");
    let status = resp.status();
    let body = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes()
        .to_vec();
    (status, body)
}

async fn verify_sharded_blob(pool: &PgPool, storage_root: &Path, blob_id: i64) -> String {
    let blob_key: String =
        sqlx::query_scalar("SELECT key FROM active_storage_blobs WHERE id = $1")
            .bind(blob_id)
            .fetch_one(pool)
            .await
            .expect("query blob key");
    let rel_path = sharded_blob_path(&blob_key).expect("sharded path");
    assert!(storage_root.join(&rel_path).is_file());
    rel_path
}

async fn upload_for_cash(
    app: &axum::Router,
    token: &str,
    cash_tx_id: i64,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> (StatusCode, serde_json::Value) {
    let boundary = "----boundary7d9a2b";
    let body = multipart_body(
        boundary,
        "CashTransaction",
        cash_tx_id,
        filename,
        content_type,
        bytes,
    );
    send_multipart(app, token, boundary, body).await
}

#[tokio::test]
async fn attachment_upload_sharded_storage_download_isolation_and_delete() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("finance_attachments_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let owner = seed_user(&pool, &cfg.jwt_secret).await;
    let other = seed_user(&pool, &cfg.jwt_secret).await;

    let xml_payload = b"<nfeProc><NFe><infNFe/></NFe></nfeProc>";
    let (status, created) = upload_for_cash(
        &app,
        &owner.token,
        owner.cash_tx_id,
        "cupom.xml",
        "application/xml",
        xml_payload,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "unexpected: {created}");
    let attachment_id = created["id"].as_i64().expect("attachment id");
    let blob_id = created["blob_id"].as_i64().expect("blob id");
    assert_eq!(created["filename"], "cupom.xml");
    assert_eq!(created["content_type"], "application/xml");
    assert_eq!(
        created["byte_size"],
        i64::try_from(xml_payload.len()).expect("len")
    );
    let rel_path = verify_sharded_blob(&pool, &storage_root, blob_id).await;

    let (bad_status, bad_body) = upload_for_cash(
        &app,
        &owner.token,
        owner.cash_tx_id,
        "malware.exe",
        "application/x-msdownload",
        b"MZ",
    )
    .await;
    assert_eq!(bad_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad_body["error_key"], "unsupported_content_type");

    let (list_status, list_bytes) = send_authed(
        &app,
        "GET",
        &format!(
            "/api/v1/attachments?record_type=CashTransaction&record_id={}",
            owner.cash_tx_id
        ),
        &owner.token,
    )
    .await;
    assert_eq!(list_status, StatusCode::OK);
    let list_json: serde_json::Value =
        serde_json::from_slice(&list_bytes).expect("parse attachment list");
    assert_eq!(list_json["attachments"].as_array().expect("arr").len(), 1);

    let (steal_status, _) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{attachment_id}"),
        &other.token,
    )
    .await;
    assert_eq!(steal_status, StatusCode::NOT_FOUND);

    let (fetch_status, fetched_bytes) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{attachment_id}"),
        &owner.token,
    )
    .await;
    assert_eq!(fetch_status, StatusCode::OK);
    assert_eq!(fetched_bytes.as_slice(), xml_payload);

    let (remove_status, _) = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/attachments/{attachment_id}"),
        &owner.token,
    )
    .await;
    assert_eq!(remove_status, StatusCode::NO_CONTENT);
    assert!(!storage_root.join(&rel_path).exists());

    let remaining_blobs: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM active_storage_blobs WHERE id = $1")
            .bind(blob_id)
            .fetch_one(&pool)
            .await
            .expect("count blob");
    assert_eq!(remaining_blobs, 0);

    cleanup_user(&pool, other.user_id, other.context_id).await;
    cleanup_user(&pool, owner.user_id, owner.context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}

#[tokio::test]
async fn entity_avatar_saves_full_original_and_downscaled_thumb_variant() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("finance_avatar_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let owner = seed_user(&pool, &cfg.jwt_secret).await;
    let entity_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, created_at, updated_at) \
         VALUES ($1, 'AvatarTestEnt', false, true, NOW(), NOW()) RETURNING id",
    )
    .bind(owner.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Build a 600x400 PNG in memory
    let mut raw_png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(600, 400, image::Rgba([30, 120, 200, 255]))
        .write_to(&mut raw_png, image::ImageFormat::Png)
        .unwrap();
    let png_bytes = raw_png.into_inner();

    let boundary = "----FinanceAvatarBoundary";
    let body = multipart_body(
        boundary,
        "Entity",
        entity_id,
        "avatar.png",
        "image/png",
        &png_bytes,
    );
    let (status, created) = send_multipart(&app, &owner.token, boundary, body).await;
    assert_eq!(status, StatusCode::CREATED, "unexpected: {created}");
    let attachment_id = created["id"].as_i64().unwrap();
    let blob_id = created["blob_id"].as_i64().unwrap();
    assert_eq!(created["name"], "avatar");

    // Full download preserves exact 600x400 original
    let (full_st, full_bytes) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{attachment_id}"),
        &owner.token,
    )
    .await;
    assert_eq!(full_st, StatusCode::OK);
    let full_img = image::load_from_memory(&full_bytes).unwrap();
    assert_eq!((full_img.width(), full_img.height()), (600, 400));

    // Thumb variant returns crisp downscaled image <= 256px preserving aspect ratio
    let (thumb_st, thumb_bytes) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{attachment_id}?variant=thumb"),
        &owner.token,
    )
    .await;
    assert_eq!(thumb_st, StatusCode::OK);
    let thumb_img = image::load_from_memory(&thumb_bytes).unwrap();
    assert_eq!(thumb_img.width(), 256);
    assert!(thumb_img.height() > 160 && thumb_img.height() < 180);

    // Both main blob and thumb blob live in sharded storage and are deleted on destroy
    let metadata: String =
        sqlx::query_scalar("SELECT metadata FROM active_storage_blobs WHERE id = $1")
            .bind(blob_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let meta_json: serde_json::Value = serde_json::from_str(&metadata).unwrap();
    let thumb_key = meta_json["thumb_key"].as_str().unwrap().to_owned();
    let thumb_rel = PathBuf::from(&thumb_key[0..2])
        .join(&thumb_key[2..4])
        .join(&thumb_key);
    assert!(storage_root.join(&thumb_rel).exists());

    let (del_st, _) = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/attachments/{attachment_id}"),
        &owner.token,
    )
    .await;
    assert_eq!(del_st, StatusCode::NO_CONTENT);
    assert!(!storage_root.join(&thumb_rel).exists());

    let _ = sqlx::query("DELETE FROM entities WHERE id = $1")
        .bind(entity_id)
        .execute(&pool)
        .await;
    cleanup_user(&pool, owner.user_id, owner.context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn accepted_friend_can_read_friend_profile_avatar_but_stranger_cannot_and_friend_cannot_delete() {
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("finance_friend_avatar_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let app = build_router(AppState::new(cfg.clone(), pool.clone()));

    let owner = seed_user(&pool, &cfg.jwt_secret).await;
    let friend = seed_user(&pool, &cfg.jwt_secret).await;
    let stranger = seed_user(&pool, &cfg.jwt_secret).await;

    let owner_profile_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_profiles (user_id, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, 'en', 'UTC', 'not_specified', NOW(), NOW()) RETURNING id",
    )
    .bind(owner.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let friendship_id: i64 = sqlx::query_scalar(
        "INSERT INTO friendships (user_id, friend_id, state, public_id, policies, created_at, updated_at) \
         VALUES ($1, $2, 'accepted', $3, '{}'::jsonb, NOW(), NOW()) RETURNING id",
    )
    .bind(friend.user_id)
    .bind(owner.user_id)
    .bind(format!("fr-{}", Uuid::new_v4().simple()))
    .fetch_one(&pool)
    .await
    .unwrap();

    let friend_entity_id: i64 = sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, friendship_id, avatar_name, created_at, updated_at) \
         VALUES ($1, 'OwnerFriend', false, true, $2, 'default', NOW(), NOW()) RETURNING id",
    )
    .bind(friend.user_id)
    .bind(friendship_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut raw_png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(300, 300, image::Rgba([10, 200, 90, 255]))
        .write_to(&mut raw_png, image::ImageFormat::Png)
        .unwrap();
    let boundary = "----FinanceFriendAvatar";
    let body = multipart_body(
        boundary,
        "UserProfile",
        owner_profile_id,
        "me.png",
        "image/png",
        &raw_png.into_inner(),
    );
    let (up_st, created) = send_multipart(&app, &owner.token, boundary, body).await;
    assert_eq!(up_st, StatusCode::CREATED, "unexpected: {created}");
    let avatar_id = created["id"].as_i64().unwrap();

    // Accepted friend CAN download the thumb variant
    let (fr_st, fr_bytes) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{avatar_id}?variant=thumb"),
        &friend.token,
    )
    .await;
    assert_eq!(fr_st, StatusCode::OK);
    let thumb = image::load_from_memory(&fr_bytes).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (256, 256));

    // Stranger CANNOT download friend's avatar
    let (st_st, _) = send_authed(
        &app,
        "GET",
        &format!("/api/v1/attachments/{avatar_id}?variant=thumb"),
        &stranger.token,
    )
    .await;
    assert_eq!(st_st, StatusCode::NOT_FOUND);

    // Accepted friend CANNOT delete friend's avatar
    let (del_st, _) = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/attachments/{avatar_id}"),
        &friend.token,
    )
    .await;
    assert_eq!(del_st, StatusCode::NOT_FOUND);

    // GET /api/v1/entities resolves friend_avatar_attachment_id and avatar_attachment_id
    let (ent_st, ent_bytes) = send_authed(&app, "GET", "/api/v1/entities", &friend.token).await;
    assert_eq!(ent_st, StatusCode::OK);
    let ent_json: serde_json::Value = serde_json::from_slice(&ent_bytes).unwrap();
    let ent = ent_json["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == friend_entity_id)
        .expect("friend entity present");
    assert_eq!(ent["friend_avatar_attachment_id"], avatar_id);
    assert_eq!(ent["avatar_attachment_id"], avatar_id);
    assert!(ent["custom_avatar_attachment_id"].is_null());

    // Cleanup
    let _ = send_authed(
        &app,
        "DELETE",
        &format!("/api/v1/attachments/{avatar_id}"),
        &owner.token,
    )
    .await;
    let _ = sqlx::query("DELETE FROM entities WHERE id = $1")
        .bind(friend_entity_id)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM friendships WHERE id = $1")
        .bind(friendship_id)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM user_profiles WHERE id = $1")
        .bind(owner_profile_id)
        .execute(&pool)
        .await;
    cleanup_user(&pool, stranger.user_id, stranger.context_id).await;
    cleanup_user(&pool, friend.user_id, friend.context_id).await;
    cleanup_user(&pool, owner.user_id, owner.context_id).await;
    let _ = std::fs::remove_dir_all(&storage_root);
}
