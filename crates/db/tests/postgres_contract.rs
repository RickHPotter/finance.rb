use chrono::{NaiveDate, NaiveDateTime};
use finance_db::{
    AppConfig, PoolSettings, cents_from_pg, cents_to_pg, connect_pool, health_check,
    run_migrations, timestamp_from_pg, timestamp_to_pg, verify_schema_contract,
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

#[tokio::test]
async fn run_migrations_is_idempotent_on_existing_db_and_builds_empty_db_from_scratch() {
    let config = test_config();
    let pool = connect_pool(&config, PoolSettings::default())
        .await
        .expect("failed to connect to finance_test");

    // 1. Existing DB: stamps baseline and succeeds idempotently twice in a row.
    run_migrations(&pool)
        .await
        .expect("first run_migrations on existing finance_test failed");
    run_migrations(&pool)
        .await
        .expect("second run_migrations on existing finance_test failed");
    verify_schema_contract(&pool)
        .await
        .expect("schema contract failed after existing-db migrations");

    // 2. Fresh empty DB: runs baseline schema from scratch and satisfies schema contract.
    let replace_db_name = |db_url: &str, new_db: &str| -> String {
        let (base, rest) = db_url.split_once('?').map_or((db_url, ""), |(b, q)| (b, q));
        let (prefix, _) = base.rsplit_once('/').expect("invalid database_url");
        if rest.is_empty() {
            format!("{prefix}/{new_db}")
        } else {
            format!("{prefix}/{new_db}?{rest}")
        }
    };
    let temp_db = format!("finance_test_mig_{}", Uuid::new_v4().simple());
    let mut admin_config = config.clone();
    admin_config.database_url = replace_db_name(&config.database_url, "postgres");
    let admin_pool = connect_pool(&admin_config, PoolSettings::default())
        .await
        .expect("failed to connect to postgres admin db");

    sqlx::query(&format!(r#"CREATE DATABASE "{temp_db}""#))
        .execute(&admin_pool)
        .await
        .expect("failed to create temporary migration test database");

    let mut fresh_config = config.clone();
    fresh_config.database_url = replace_db_name(&config.database_url, &temp_db);

    let test_result = async {
        let fresh_pool = connect_pool(&fresh_config, PoolSettings::default()).await?;
        run_migrations(&fresh_pool).await?;
        verify_schema_contract(&fresh_pool).await?;
        fresh_pool.close().await;
        Ok::<(), finance_db::DbError>(())
    }
    .await;

    // Always clean up the temporary database.
    let _ = sqlx::query(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
         WHERE datname = $1 AND pid <> pg_backend_pid()",
    )
    .bind(&temp_db)
    .execute(&admin_pool)
    .await;
    sqlx::query(&format!(r#"DROP DATABASE IF EXISTS "{temp_db}""#))
        .execute(&admin_pool)
        .await
        .expect("failed to drop temporary migration test database");
    admin_pool.close().await;

    test_result.expect("fresh empty database migration test failed");
}
