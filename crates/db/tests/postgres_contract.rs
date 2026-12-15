use chrono::{NaiveDate, NaiveDateTime};
use finance_db::{
    AppConfig, PoolSettings, cents_from_pg, cents_to_pg, connect_pool, health_check,
    timestamp_from_pg, timestamp_to_pg, verify_schema_contract,
};
use finance_domain::Cents;
use std::collections::HashMap;
use uuid::Uuid;

fn load_env_into(vars: &mut HashMap<String, String>, path: &std::path::Path) {
    if let Ok(iter) = dotenvy::from_path_iter(path) {
        for item in iter.flatten() {
            vars.insert(item.0, item.1);
        }
    }
}

fn test_config() -> AppConfig {
    let mut vars: HashMap<String, String> = HashMap::new();
    let workspace_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    load_env_into(&mut vars, &workspace_root.join(".env"));
    load_env_into(&mut vars, &workspace_root.join(".env.test"));
    load_env_into(&mut vars, std::path::Path::new(".env"));
    load_env_into(&mut vars, std::path::Path::new(".env.test"));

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

    AppConfig::from_lookup(|k| vars.get(k).cloned())
        .expect("failed to build test AppConfig from .env / environment")
}

#[tokio::test]
async fn connects_to_finance_test_and_verifies_schema_contract() {
    let config = test_config();
    assert!(
        config.database_url.ends_with("_test"),
        "integration test must target test DB, got {}",
        config.database_url
    );

    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");

    health_check(&pool).await.expect("SELECT 1 failed");
    verify_schema_contract(&pool)
        .await
        .expect("finance_test schema does not match REQUIRED_SCHEMA_CONTRACT");
}

#[tokio::test]
async fn round_trips_cents_timestamps_uuids_and_jsonb_with_postgres() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");

    let amount = Cents::new(123_456);
    let pg_amount = cents_to_pg(amount).unwrap();
    let naive: NaiveDateTime = NaiveDate::from_ymd_opt(2026, 12, 15)
        .unwrap()
        .and_hms_opt(12, 34, 56)
        .unwrap();
    let utc = timestamp_from_pg(naive);
    let op_id = Uuid::new_v4();
    let payload = serde_json::json!({ "source": "orochimaru-01", "cents": 123_456 });

    let (got_amount, got_ts, got_uuid, got_json): (i32, NaiveDateTime, Uuid, serde_json::Value) =
        sqlx::query_as("SELECT $1::integer, $2::timestamp, $3::uuid, $4::jsonb")
            .bind(pg_amount)
            .bind(timestamp_to_pg(utc))
            .bind(op_id)
            .bind(&payload)
            .fetch_one(&pool)
            .await
            .expect("round-trip query failed");

    assert_eq!(cents_from_pg(got_amount), amount);
    assert_eq!(timestamp_from_pg(got_ts), utc);
    assert_eq!(got_uuid, op_id);
    assert_eq!(got_json, payload);
}
