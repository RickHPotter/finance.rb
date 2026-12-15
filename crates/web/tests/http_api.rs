use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header::AUTHORIZATION};
use axum::routing::get;
use chrono::Duration;
use finance_db::{AppConfig, PoolSettings, connect_pool};
use finance_web::{
    AppState, BearerAuth, TokenKind, api_routes, build_router, build_router_with_embedded_spa,
    build_router_with_spa, issue_token,
};
use http_body_util::BodyExt;
use sqlx::postgres::PgPoolOptions;
use std::collections::HashMap;
use std::path::Path;
use tower::ServiceExt;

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
    vars.insert("JWT_SECRET".to_owned(), "http-integration-test-secret".to_owned());

    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn liveness_and_unknown_routes_return_structured_json_with_request_id() {
    let config = test_config();
    let lazy_pool = PgPoolOptions::new().connect_lazy(&config.database_url).unwrap();
    let app = build_router(AppState::new(config, lazy_pool));

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get("x-request-id").is_some());
    let body = json_body(response).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["service"], "finance-web");
    assert_eq!(body["env"], "test");

    let not_found = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/nonexistent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);
    let err_body = json_body(not_found).await;
    assert_eq!(err_body["code"], "not_found");
    assert_eq!(err_body["error_key"], "route_not_found");
}

#[tokio::test]
async fn readiness_checks_live_postgres_and_reports_503_when_pool_closed() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");
    let app = build_router(AppState::new(config, pool.clone()));

    let ok_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(ok_resp.status(), StatusCode::OK);
    let ok_json = json_body(ok_resp).await;
    assert_eq!(ok_json["status"], "ready");
    assert_eq!(ok_json["database"], "ok");

    pool.close().await;

    let fail_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(fail_resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let fail_json = json_body(fail_resp).await;
    assert_eq!(fail_json["code"], "database");
    assert_eq!(fail_json["error_key"], "database_unavailable");
}

#[tokio::test]
async fn bearer_auth_extractor_enforces_valid_access_tokens() {
    async fn protected(auth: BearerAuth) -> Json<serde_json::Value> {
        Json(serde_json::json!({
            "user_id": auth.user_id,
            "context_id": auth.context_id,
        }))
    }

    let config = test_config();
    let secret = config.jwt_secret.clone();
    let lazy_pool = PgPoolOptions::new().connect_lazy(&config.database_url).unwrap();
    let state = AppState::new(config, lazy_pool);

    let app = Router::new()
        .nest("/api/v1", api_routes().route("/protected", get(protected)))
        .with_state(state);

    let missing = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/protected")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(missing).await["error_key"], "missing_authorization_header");

    let wrong_scheme = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/protected")
                .header(AUTHORIZATION, "Basic abc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_scheme.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(wrong_scheme).await["error_key"],
        "invalid_authorization_header"
    );

    let refresh_token =
        issue_token(&secret, 99, Some(12), TokenKind::Refresh, Duration::minutes(15)).unwrap();
    let wrong_kind = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/protected")
                .header(AUTHORIZATION, format!("Bearer {refresh_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_kind.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(wrong_kind).await["error_key"], "invalid_token_type");

    let access_token =
        issue_token(&secret, 99, Some(12), TokenKind::Access, Duration::minutes(15)).unwrap();
    let ok = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/protected")
                .header(AUTHORIZATION, format!("Bearer {access_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let body = json_body(ok).await;
    assert_eq!(body["user_id"], 99);
    assert_eq!(body["context_id"], 12);
}

#[tokio::test]
async fn spa_fallback_serves_index_while_api_unknown_routes_stay_json_404() {
    let temp_dir = std::env::temp_dir().join(format!("finance-web-spa-test-{}", std::process::id()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    std::fs::write(temp_dir.join("index.html"), "<!doctype html><div id=\"root\"></div>").unwrap();

    let config = test_config();
    let lazy_pool = PgPoolOptions::new().connect_lazy(&config.database_url).unwrap();
    let app = build_router_with_spa(AppState::new(config, lazy_pool), Some(temp_dir.clone()));

    let spa_resp = app
        .clone()
        .oneshot(Request::builder().uri("/dashboard").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(spa_resp.status(), StatusCode::OK);
    let html = String::from_utf8(
        spa_resp.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(html.contains("<div id=\"root\"></div>"));

    let api_404 = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api_404.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(api_404).await["error_key"], "route_not_found");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn embedded_spa_and_contract_manifest_serve_cleanly() {
    let config = test_config();
    let lazy_pool = PgPoolOptions::new().connect_lazy(&config.database_url).unwrap();
    let app = build_router_with_embedded_spa(AppState::new(config, lazy_pool));

    let contract_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/contract")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(contract_resp.status(), StatusCode::OK);
    let contract = json_body(contract_resp).await;
    assert_eq!(contract["service"], "finance-web");
    assert_eq!(contract["supported_fiscal_models"], serde_json::json!(["55", "65"]));
    assert_eq!(contract["supported_locales"], serde_json::json!(["en", "pt-BR"]));
    assert_eq!(contract["features"]["embedded_spa"], true);
    assert_eq!(contract["features"]["background_worker"], true);

    let root_resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(root_resp.status(), StatusCode::OK);
    let html = String::from_utf8(root_resp.into_body().collect().await.unwrap().to_bytes().to_vec())
        .unwrap();
    assert!(html.contains("<div id=\"root\"></div>"));

    let manifest_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/manifest.webmanifest")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(manifest_resp.status(), StatusCode::OK);

    let api_404 = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/unknown-endpoint")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api_404.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_body(api_404).await["error_key"], "route_not_found");
}
