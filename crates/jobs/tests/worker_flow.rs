use bytes::Bytes;
use chrono::{Datelike, Duration, NaiveDate, Utc};
use finance_db::{
    AppConfig, AttachmentRecordType, CreateAttachmentInput, PoolSettings, connect_pool,
    create_blob_and_attach, create_ocr_draft_with_status, find_fiscal_draft,
};
use finance_fiscal::{LocalBlobStore, compute_md5_base64, generate_blob_key, sharded_blob_path};
use finance_jobs::{
    run_due_payments_notifications, run_due_payments_scan, run_ocr_extraction_pass,
    run_purge_unattached_blobs_pass, run_recalculate_balances_for_user,
};
use sqlx::PgPool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
    vars.insert("JWT_SECRET".to_owned(), "jobs-worker-secret".to_owned());
    vars.insert(
        "STORAGE_ROOT".to_owned(),
        storage_root.to_string_lossy().into_owned(),
    );
    AppConfig::from_lookup(|k| vars.get(k).cloned()).expect("failed to build test AppConfig")
}

async fn seed_user_and_context(pool: &PgPool) -> (i64, i64) {
    let tag = Uuid::new_v4().simple().to_string();
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, encrypted_password, public_id, created_at, updated_at) \
         VALUES ($1, 'hash', $2, timezone('UTC', now()), timezone('UTC', now())) RETURNING id",
    )
    .bind(format!("worker_{tag}@example.com"))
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

    (user_id, context_id)
}

async fn cleanup_user(pool: &PgPool, user_id: i64, context_id: i64) {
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

async fn seed_processing_draft_with_fixture(
    pool: &PgPool,
    store: &LocalBlobStore,
    user_id: i64,
    fixture_name: &str,
) -> i64 {
    let draft = create_ocr_draft_with_status(
        pool,
        user_id,
        "processing",
        serde_json::json!({}),
        None,
    )
    .await
    .expect("create processing draft");

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/fixtures/files/ocr_naruto_08")
        .join(fixture_name);
    let raw = std::fs::read(path).expect("read fixture");
    let key = generate_blob_key();
    let checksum = compute_md5_base64(&raw);
    let byte_size = i64::try_from(raw.len()).expect("len");

    store
        .put_sharded(&key, Bytes::from(raw))
        .await
        .expect("put sharded");

    create_blob_and_attach(
        pool,
        user_id,
        CreateAttachmentInput {
            record_type: AttachmentRecordType::FiscalReceiptDraft,
            record_id: draft.id,
            attachment_name: "source".to_owned(),
            key,
            filename: fixture_name.to_owned(),
            content_type: "image/jpeg".to_owned(),
            byte_size,
            checksum,
            service_name: "local".to_owned(),
            metadata_json: None,
        },
    )
    .await
    .expect("attach draft source");

    draft.id
}

async fn seed_stale_orphan_blob(
    pool: &PgPool,
    store: &LocalBlobStore,
    storage_root: &Path,
) -> (i64, PathBuf) {
    let orphan_key = generate_blob_key();
    store
        .put_sharded(&orphan_key, Bytes::from_static(b"orphan-bytes"))
        .await
        .expect("put orphan");
    let orphan_rel = sharded_blob_path(&orphan_key).expect("shard");
    let full_path = storage_root.join(&orphan_rel);
    assert!(full_path.is_file());
    let orphan_id: i64 = sqlx::query_scalar(
        "INSERT INTO active_storage_blobs \
         (key, filename, content_type, metadata, service_name, byte_size, checksum, created_at) \
         VALUES ($1, 'stale.bin', 'application/json', '{}', 'local', 12, 'abc=', timezone('UTC', now()) - interval '48 hours') \
         RETURNING id",
    )
    .bind(&orphan_key)
    .fetch_one(pool)
    .await
    .expect("insert orphan blob");
    (orphan_id, full_path)
}

async fn seed_overdue_installment(pool: &PgPool, user_id: i64, context_id: i64) {
    let cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
         (user_id, context_id, description, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, 'Overdue Rent', timezone('UTC', now()) - interval '3 days', 12, 2026, -150000, -150000, false, 1, timezone('UTC', now()), timezone('UTC', now())) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_one(pool)
    .await
    .expect("insert overdue tx");
    sqlx::query(
        "INSERT INTO installments \
         (installment_type, cash_transaction_id, number, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ('CashInstallment', $1, 1, timezone('UTC', now()) - interval '3 days', 12, 2026, -150000, -150000, false, 1, timezone('UTC', now()), timezone('UTC', now()))",
    )
    .bind(cash_id)
    .execute(pool)
    .await
    .expect("insert overdue installment");
}

static TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn worker_processes_ocr_queue_purges_orphan_blobs_and_scans_due_payments() {
    let _guard = TEST_MUTEX.lock().await;
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("finance_jobs_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");
    let store = LocalBlobStore::new(&storage_root).expect("init store");

    let (user_id, context_id) = seed_user_and_context(&pool).await;
    let cupom_id =
        seed_processing_draft_with_fixture(&pool, &store, user_id, "clear_cupom.jpg").await;
    let broken_id =
        seed_processing_draft_with_fixture(&pool, &store, user_id, "unreadable.jpg").await;
    let (orphan_id, orphan_path) = seed_stale_orphan_blob(&pool, &store, &storage_root).await;
    seed_overdue_installment(&pool, user_id, context_id).await;

    let (ok_count, err_count) =
        run_ocr_extraction_pass(&pool, &storage_root, &cfg.jwt_secret, 10)
            .await
            .expect("ocr pass");
    assert_eq!((ok_count, err_count), (1, 1));

    let cupom = find_fiscal_draft(&pool, user_id, cupom_id)
        .await
        .expect("find cupom");
    assert_eq!(cupom.status, "ready");
    assert_eq!(cupom.payload["total_cents"], 8529);

    let broken = find_fiscal_draft(&pool, user_id, broken_id)
        .await
        .expect("find broken");
    assert_eq!(broken.status, "failed");
    assert!(broken.ocr_error.is_some());

    let purged = run_purge_unattached_blobs_pass(
        &pool,
        &storage_root,
        Utc::now() - Duration::hours(24),
        20,
    )
    .await
    .expect("purge pass");
    assert!(purged >= 1);
    assert!(!orphan_path.exists());
    let remaining: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM active_storage_blobs WHERE id = $1")
            .bind(orphan_id)
            .fetch_one(&pool)
            .await
            .expect("check deleted");
    assert_eq!(remaining, 0);

    let updated_contexts = run_recalculate_balances_for_user(&pool, user_id, None)
        .await
        .expect("recalc balances");
    assert_eq!(updated_contexts, 1);

    let due = run_due_payments_scan(&pool, Utc::now().date_naive())
        .await
        .expect("due scan");
    assert!(
        due.iter()
            .any(|s| s.user_id == user_id && s.overdue_count >= 1)
    );

    cleanup_user(&pool, user_id, context_id).await;
    let _ = sqlx::query(
        "DELETE FROM active_storage_blobs WHERE id NOT IN (SELECT blob_id FROM active_storage_attachments)",
    )
    .execute(&pool)
    .await;
    let _ = std::fs::remove_dir_all(&storage_root);
}

async fn seed_cash_installment_on(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    description: &str,
    due_date: NaiveDate,
) {
    let ts = due_date.and_hms_opt(9, 0, 0).unwrap();
    let month = i32::try_from(due_date.month()).unwrap_or(1);
    let year = due_date.year();
    let cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
         (user_id, context_id, description, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, -5000, -5000, false, 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(description)
    .bind(ts)
    .bind(month)
    .bind(year)
    .fetch_one(pool)
    .await
    .expect("insert cash tx");
    sqlx::query(
        "INSERT INTO installments \
         (installment_type, cash_transaction_id, number, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES ('CashInstallment', $1, 1, $2, $3, $4, -5000, -5000, false, 1, NOW(), NOW())",
    )
    .bind(cash_id)
    .bind(ts)
    .bind(month)
    .bind(year)
    .execute(pool)
    .await
    .expect("insert installment");
}

#[tokio::test]
async fn due_payments_notifications_skips_tomorrow_only_and_counts_overdue_or_today() {
    let _guard = TEST_MUTEX.lock().await;
    let storage_root: PathBuf =
        std::env::temp_dir().join(format!("finance_jobs_due_test_{}", Uuid::new_v4()));
    let cfg = test_config(&storage_root);
    assert!(cfg.smtp.is_none(), "SMTP must be disabled in test env");
    let pool = connect_pool(&cfg, PoolSettings::default())
        .await
        .expect("connect test postgres");

    let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let baseline = run_due_payments_notifications(&pool, &cfg, today)
        .await
        .expect("baseline due payments run");

    let (tomorrow_user, tomorrow_ctx) = seed_user_and_context(&pool).await;
    seed_cash_installment_on(
        &pool,
        tomorrow_user,
        tomorrow_ctx,
        "Tomorrow Only",
        today + Duration::days(1),
    )
    .await;

    let (today_user, today_ctx) = seed_user_and_context(&pool).await;
    seed_cash_installment_on(&pool, today_user, today_ctx, "Due Today", today).await;

    let (overdue_user, overdue_ctx) = seed_user_and_context(&pool).await;
    seed_cash_installment_on(
        &pool,
        overdue_user,
        overdue_ctx,
        "Overdue Bill",
        today - Duration::days(2),
    )
    .await;

    let stats = run_due_payments_notifications(&pool, &cfg, today)
        .await
        .expect("due payments run");
    assert_eq!(stats.users_checked, baseline.users_checked + 3);
    assert_eq!(stats.users_with_due, baseline.users_with_due + 2);
    assert_eq!(stats.emails_sent, 0);
    assert_eq!(stats.emails_failed, 0);

    cleanup_user(&pool, tomorrow_user, tomorrow_ctx).await;
    cleanup_user(&pool, today_user, today_ctx).await;
    cleanup_user(&pool, overdue_user, overdue_ctx).await;
}
