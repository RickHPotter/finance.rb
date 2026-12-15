use axum::body::Body;
use axum::http::{Request, StatusCode, header::AUTHORIZATION};
use chrono::Duration;
use finance_db::{
    AppConfig, AuditError, BeginAuditOperationInput, PoolSettings, RecordAuditVersionInput,
    begin_audit_operation_tx, connect_pool, record_audit_version_tx,
};
use finance_domain::{AuditEventKind, AuditSource, MutationSource};
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use serde_json::json;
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
    vars.insert("JWT_SECRET".to_owned(), "audits-integration-secret".to_owned());

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededAuditUser {
    user_id: i64,
    main_context_id: i64,
    derived_context_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededAuditUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("audits-{tag}@example.com"))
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

    let derived_context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, scenario_key, created_at, updated_at) \
         VALUES ($1, 'Derived', false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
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

    SeededAuditUser {
        user_id,
        main_context_id,
        derived_context_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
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

async fn seed_operation_and_version(pool: &PgPool, seeded: &SeededAuditUser) -> Uuid {
    let mut tx = pool.begin().await.unwrap();
    let oversized = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(seeded.user_id),
            context_id: Some(seeded.main_context_id),
            request_id: Some("req-oversized".to_owned()),
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "blob": "a".repeat(20_000) }),
        },
    )
    .await
    .unwrap();
    assert_eq!(oversized.unwrap_err(), AuditError::MetadataTooLarge);

    let op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(seeded.user_id),
            context_id: Some(seeded.main_context_id),
            request_id: Some("req-1".to_owned()),
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "feature": "orochimaru-04" }),
        },
    )
    .await
    .unwrap()
    .unwrap();

    record_audit_version_tx(
        &mut tx,
        RecordAuditVersionInput {
            item_type: "CashTransaction".to_owned(),
            item_subtype: None,
            item_id: 42,
            event: AuditEventKind::Create,
            whodunnit: Some(seeded.user_id.to_string()),
            object: Some(json!({ "id": 42, "price": -500 })),
            object_changes: Some(json!({ "price": [null, -500] })),
            operation_id: op.id,
            owner_id: seeded.user_id,
            context_id: Some(seeded.main_context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await
    .unwrap()
    .unwrap();

    tx.commit().await.unwrap();
    op.id
}

#[tokio::test]
async fn records_operations_versions_and_enforces_context_isolation() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let seeded = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let op_id = seed_operation_and_version(&pool, &seeded).await;

    let list_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit_operations")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let list_body = json_body(list_res).await;
    assert_eq!(list_body["operations"].as_array().unwrap().len(), 1);
    assert_eq!(list_body["operations"][0]["id"], op_id.to_string());

    let show_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/audit_operations/{op_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(show_res.status(), StatusCode::OK);
    let show_body = json_body(show_res).await;
    assert_eq!(show_body["versions"].as_array().unwrap().len(), 1);
    assert_eq!(show_body["versions"][0]["item_id"], 42);

    let isolated_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/audit_operations/{op_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .header("x-context-id", seeded.derived_context_id.to_string())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(isolated_res.status(), StatusCode::NOT_FOUND);

    let versions_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit_versions?item_type=CashTransaction&item_id=42")
                .header(AUTHORIZATION, format!("Bearer {}", seeded.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(versions_res.status(), StatusCode::OK);
    let versions_body = json_body(versions_res).await;
    assert_eq!(versions_body["versions"].as_array().unwrap().len(), 1);

    cleanup(&pool, seeded.user_id).await;
}
