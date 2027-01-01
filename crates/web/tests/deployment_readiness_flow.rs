use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use finance_db::{AppConfig, AppEnv, PoolSettings, connect_pool};
use finance_web::{AppState, build_router};
use serde_json::Value;
use std::path::PathBuf;
use tower::ServiceExt;

fn test_config(test_name: &str) -> AppConfig {
    let mut cfg = AppConfig::from_env().expect("failed to load test config");
    cfg.env = AppEnv::Test;
    cfg.storage_root = std::env::temp_dir().join(format!(
        "finance_rb_readiness_{test_name}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&cfg.storage_root).expect("failed to create temp storage_root");
    cfg
}

async fn json_body(resp: axum::response::Response) -> Value {
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn health_and_readiness_aliases_return_200_with_storage_ok() {
    let config = test_config("aliases");
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");
    let app = build_router(AppState::new(config.clone(), pool));

    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    let health_json = json_body(health_resp).await;
    assert_eq!(health_json["status"], "ok");

    for path in ["/up", "/api/v1/health/ready", "/api/v1/readiness"] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "expected 200 for {path}");
        let body = json_body(resp).await;
        assert_eq!(body["status"], "ready");
        assert_eq!(body["database"], "ok");
        assert_eq!(body["storage"], "ok");
    }

    let _ = std::fs::remove_dir_all(&config.storage_root);
}

#[tokio::test]
async fn readiness_returns_503_in_production_when_storage_root_missing() {
    let mut config = test_config("missing_storage");
    let temp_dir = config.storage_root.clone();
    config.env = AppEnv::Production;
    config.storage_root = PathBuf::from("/nonexistent/finance-rb-missing-storage-root");

    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");
    let app = build_router(AppState::new(config, pool));

    let resp = app
        .oneshot(Request::builder().uri("/up").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = json_body(resp).await;
    assert_eq!(body["error_key"], "storage_unavailable");

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn production_cors_allows_expected_origins_and_blocks_unknown_origins() {
    let mut config = test_config("cors");
    let temp_dir = config.storage_root.clone();
    config.env = AppEnv::Production;
    config.app_host = Some("rust.30fev.com".to_owned());

    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");
    let app = build_router(AppState::new(config, pool));

    for allowed in [
        "https://rust.30fev.com",
        "https://30fev.com",
        "tauri://localhost",
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/api/v1/health")
                    .header(header::ORIGIN, allowed)
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let allow_origin = resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok());
        assert_eq!(
            allow_origin,
            Some(allowed),
            "expected CORS allow-origin for {allowed}"
        );
    }

    let blocked_resp = app
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/api/v1/health")
                .header(header::ORIGIN, "https://evil.example.com")
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let blocked_origin = blocked_resp
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .and_then(|v| v.to_str().ok());
    assert_eq!(blocked_origin, None);

    let _ = std::fs::remove_dir_all(&temp_dir);
}
