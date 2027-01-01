use axum::body::Body;
use axum::http::{
    Request, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::{AppState, TokenKind, build_router, issue_token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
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
        "health-check-integration-secret".to_owned(),
    );

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

struct SeededUser {
    user_id: i64,
    context_id: i64,
    token: String,
}

async fn seed_user(pool: &PgPool, secret: &str) -> SeededUser {
    let tag = Uuid::new_v4();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, 'unused', NOW(), false, $2, NOW(), NOW()) RETURNING id",
    )
    .bind(format!("health-check-{tag}@example.com"))
    .bind(tag.to_string())
    .fetch_one(pool)
    .await
    .unwrap();

    let context_id: i64 = sqlx::query_scalar(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = issue_token(
        secret,
        user_id,
        Some(context_id),
        TokenKind::Access,
        Duration::minutes(15),
    )
    .unwrap();

    SeededUser {
        user_id,
        context_id,
        token,
    }
}

async fn cleanup(pool: &PgPool, user_id: i64, context_id: i64) {
    let _ = sqlx::query("DELETE FROM audit_versions WHERE owner_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM audit_operations WHERE actor_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id IN (SELECT id FROM cash_transactions WHERE user_id = $1)",
    )
    .bind(user_id)
    .execute(pool)
    .await;
    let _ = sqlx::query("DELETE FROM cash_transactions WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM categories WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM balances WHERE context_id = $1")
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

#[tokio::test]
async fn health_check_diagnostics_detects_and_repairs_stale_allocation_rollups_and_audits() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to postgres");
    let user = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let category_id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, text_colour_mode, \
             card_transactions_count, card_transactions_total, cash_transactions_count, cash_transactions_total, \
             created_at, updated_at) \
         VALUES ($1, 'STALE TEST', false, true, '#112233', 'automatic', 1, -99999, 0, 0, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let diag_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health_check/diagnostics")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(diag_resp.status(), StatusCode::OK);
    let diag = json_body(diag_resp).await;
    let rollup_check = diag["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["key"] == "allocation_rollups")
        .expect("allocation_rollups check present");
    assert_eq!(rollup_check["issues_count"].as_u64(), Some(1));
    assert_eq!(rollup_check["findings"][0]["record_type"], "Category");
    assert_eq!(rollup_check["findings"][0]["record_id"], category_id);

    let repair_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/health_check/checks/allocation_rollups/repair")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(repair_resp.status(), StatusCode::OK);
    let repaired = json_body(repair_resp).await;
    assert!(repaired["total_repaired"].as_u64().unwrap_or(0) >= 1);

    let after_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health_check/diagnostics")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_resp.status(), StatusCode::OK);
    let after = json_body(after_resp).await;
    assert_eq!(after["total_findings"].as_u64(), Some(0));

    let audits_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit_operations?limit=20")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(audits_resp.status(), StatusCode::OK);
    let audits = json_body(audits_resp).await;
    assert!(
        audits["operations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|op| op["metadata"]["action"] == "health_check_repair")
    );

    cleanup(&pool, user.user_id, user.context_id).await;
}

#[tokio::test]
async fn cash_transaction_reference_month_year_and_crud_audit_coverage() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("connect to postgres");
    let user = seed_user(&pool, &config.jwt_secret).await;
    let app = build_router(AppState::new(config, pool.clone()));

    let create_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/cash_transactions")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "description": "Audit Coverage Sub",
                        "date": "2027-01-15",
                        "reference_month_year": "2027-05",
                        "price": -5000,
                        "installments_count": 1,
                        "paid": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created = json_body(create_resp).await;
    let tx_id = created["transaction"]["id"].as_i64().unwrap();
    let inst_id = created["installments"][0]["id"].as_i64().unwrap();
    assert_eq!(created["transaction"]["month"].as_i64(), Some(5));
    assert_eq!(created["transaction"]["year"].as_i64(), Some(2027));

    let patch_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/cash_transactions/{tx_id}"))
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "description": "Audit Updated" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_resp.status(), StatusCode::OK);

    let toggle_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!(
                    "/api/v1/cash_transactions/{tx_id}/installments/{inst_id}/toggle_paid"
                ))
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(toggle_resp.status(), StatusCode::OK);

    let audits_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit_operations?limit=20")
                .header(AUTHORIZATION, format!("Bearer {}", user.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(audits_resp.status(), StatusCode::OK);
    let audits = json_body(audits_resp).await;
    let actions: Vec<&str> = audits["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|op| op["metadata"]["action"].as_str())
        .collect();
    assert!(actions.contains(&"create_cash_transaction"));
    assert!(actions.contains(&"update_cash_transaction"));
    assert!(actions.contains(&"toggle_cash_installment_paid"));

    cleanup(&pool, user.user_id, user.context_id).await;
}
