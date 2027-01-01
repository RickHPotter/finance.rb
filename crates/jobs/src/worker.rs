use chrono::{DateTime, Duration, NaiveDate, Utc};
use finance_db::repos::cash_transactions::recalculate_context_balances_tx;
use finance_db::{
    AppConfig, DbError, parse_auto_accept_policy, perform_message_action_with_initiator,
};
use finance_domain::MessageActionKind;
use finance_fiscal::{
    LocalBlobStore, OcrEngine, SystemTesseractEngine, issue_identity_token, parse_ocr_receipt,
    preprocess_ocr_file,
};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerStats {
    pub ocr_processed: usize,
    pub ocr_failed: usize,
    pub blobs_purged: usize,
    pub auto_applied: usize,
    pub users_with_due_payments: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct WorkerOptions {
    pub blob_retention_hours: i64,
    pub poll_interval_secs: u64,
    pub batch_limit: i64,
}

impl Default for WorkerOptions {
    fn default() -> Self {
        Self {
            blob_retention_hours: 24,
            poll_interval_secs: 15,
            batch_limit: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDuePaymentSummary {
    pub user_id: i64,
    pub main_context_id: i64,
    pub overdue_count: usize,
    pub due_today_count: usize,
    pub due_tomorrow_count: usize,
    pub push_subscription_count: usize,
}

#[derive(Debug, FromRow)]
struct ProcessingDraftJob {
    id: i64,
    user_id: i64,
}

#[derive(Debug, FromRow)]
struct DraftSourceBlob {
    key: String,
    filename: String,
}

#[derive(Debug, FromRow)]
struct OrphanBlobRow {
    id: i64,
    key: String,
}

#[derive(Debug, FromRow)]
struct PendingAutoApplyRow {
    message_id: i64,
    conversation_public_id: Uuid,
    recipient_user_id: i64,
    main_context_id: i64,
    policies: serde_json::Value,
}

#[derive(FromRow)]
struct DueAggRow {
    user_id: i64,
    main_context_id: i64,
    overdue_count: i64,
    due_today_count: i64,
    due_tomorrow_count: i64,
    push_subscription_count: i64,
}

async fn process_single_ocr_draft(
    pool: &PgPool,
    storage_root: &Path,
    jwt_secret: &str,
    draft_id: i64,
    user_id: i64,
) -> Result<bool, String> {
    let source: Option<DraftSourceBlob> = sqlx::query_as(
        "SELECT asb.key, asb.filename \
         FROM active_storage_attachments asa \
         INNER JOIN active_storage_blobs asb ON asb.id = asa.blob_id \
         WHERE asa.record_type = 'FiscalReceiptDraft' AND asa.record_id = $1 AND asa.name = 'source' \
         ORDER BY asa.id ASC LIMIT 1",
    )
    .bind(draft_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    let source = source.ok_or_else(|| "missing source attachment for OCR draft".to_owned())?;
    let store = LocalBlobStore::new(storage_root).map_err(|e| e.to_string())?;
    let bytes = store.get_compat(&source.key).await.map_err(|e| e.to_string())?;

    let ext = Path::new(&source.filename)
        .extension()
        .and_then(|e| e.to_str())
        .map_or_else(|| "jpg".to_owned(), str::to_ascii_lowercase);
    let work_dir = std::env::temp_dir().join(format!("worker_ocr_{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
    let src_file = work_dir.join(format!("source.{ext}"));

    let extracted = std::fs::write(&src_file, &bytes)
        .map_err(|e| e.to_string())
        .and_then(|()| preprocess_ocr_file(&src_file, &work_dir).map_err(|e| e.to_string()))
        .and_then(|pages| SystemTesseractEngine.extract(&pages).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&work_dir);

    let ocr_output = extracted?;
    let parsed = parse_ocr_receipt(&ocr_output);
    let mut payload = serde_json::to_value(parsed.to_fiscal_draft()).map_err(|e| e.to_string())?;
    if let (Some(key), Some(obj)) = (parsed.access_key.as_deref(), payload.as_object_mut())
        && let Ok(token) = issue_identity_token(jwt_secret, user_id, key)
    {
        obj.insert("identity_token".to_owned(), json!(token));
    }

    sqlx::query(
        "UPDATE fiscal_receipt_drafts \
         SET status = 'ready', payload = $2, ocr_error = NULL, updated_at = timezone('UTC', now()) \
         WHERE id = $1 AND user_id = $3",
    )
    .bind(draft_id)
    .bind(payload)
    .bind(user_id)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(true)
}

/// Claims queued `fiscal_receipt_drafts` (`status = 'processing'`) using
/// PostgreSQL `FOR UPDATE SKIP LOCKED` and runs OCR extraction.
pub async fn run_ocr_extraction_pass(
    pool: &PgPool,
    storage_root: &Path,
    jwt_secret: &str,
    batch_limit: i64,
) -> Result<(usize, usize), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let claimed = sqlx::query_as::<_, ProcessingDraftJob>(
        "SELECT id, user_id FROM fiscal_receipt_drafts \
         WHERE status = 'processing' \
         ORDER BY id ASC LIMIT $1 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(batch_limit)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut succeeded = 0_usize;
    let mut failed = 0_usize;

    for job in claimed {
        match process_single_ocr_draft(pool, storage_root, jwt_secret, job.id, job.user_id).await {
            Ok(_) => succeeded += 1,
            Err(err_msg) => {
                sqlx::query(
                    "UPDATE fiscal_receipt_drafts \
                     SET status = 'failed', ocr_error = $2, updated_at = timezone('UTC', now()) \
                     WHERE id = $1 AND user_id = $3",
                )
                .bind(job.id)
                .bind(err_msg)
                .bind(job.user_id)
                .execute(pool)
                .await?;
                failed += 1;
            }
        }
    }

    Ok((succeeded, failed))
}

/// Purges unattached `active_storage_blobs` created before `cutoff` using
/// `FOR UPDATE SKIP LOCKED` and removes their backing objects from disk.
pub async fn run_purge_unattached_blobs_pass(
    pool: &PgPool,
    storage_root: &Path,
    cutoff: DateTime<Utc>,
    batch_limit: i64,
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let orphans = sqlx::query_as::<_, OrphanBlobRow>(
        "SELECT b.id, b.key \
         FROM active_storage_blobs b \
         WHERE NOT EXISTS ( \
             SELECT 1 FROM active_storage_attachments a WHERE a.blob_id = b.id \
         ) AND b.created_at < $1 \
         ORDER BY b.id ASC LIMIT $2 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(cutoff.naive_utc())
    .bind(batch_limit)
    .fetch_all(&mut *tx)
    .await?;

    if orphans.is_empty() {
        tx.rollback().await?;
        return Ok(0);
    }

    let store = LocalBlobStore::new(storage_root)
        .map_err(|err| sqlx::Error::Protocol(format!("storage init error: {err}")))?;

    let mut purged = 0_usize;
    for orphan in orphans {
        if let Err(err) = store.delete_compat(&orphan.key).await {
            tracing::warn!(key = %orphan.key, error = %err, "failed to delete orphan blob from disk");
        }
        sqlx::query("DELETE FROM active_storage_blobs WHERE id = $1")
            .bind(orphan.id)
            .execute(&mut *tx)
            .await?;
        purged += 1;
    }

    tx.commit().await?;
    Ok(purged)
}

/// Recalculates ledger balances for one context or every context owned by `user_id`.
pub async fn run_recalculate_balances_for_user(
    pool: &PgPool,
    user_id: i64,
    context_id: Option<i64>,
) -> Result<usize, DbError> {
    let context_ids: Vec<i64> = match context_id {
        Some(cid) => {
            sqlx::query_scalar("SELECT id FROM contexts WHERE id = $1 AND user_id = $2")
                .bind(cid)
                .bind(user_id)
                .fetch_all(pool)
                .await?
        }
        None => {
            sqlx::query_scalar("SELECT id FROM contexts WHERE user_id = $1 ORDER BY id ASC")
                .bind(user_id)
                .fetch_all(pool)
                .await?
        }
    };

    let mut tx = pool.begin().await?;
    for cid in &context_ids {
        recalculate_context_balances_tx(&mut tx, *cid).await?;
    }
    tx.commit().await?;
    Ok(context_ids.len())
}

/// Scans pending friend notification messages eligible under auto-accept policies.
pub async fn run_actionable_message_auto_apply_pass(
    pool: &PgPool,
    batch_limit: i64,
) -> Result<usize, sqlx::Error> {
    let candidates = sqlx::query_as::<_, PendingAutoApplyRow>(
        "SELECT m.id AS message_id, c.public_id AS conversation_public_id, \
                cp.user_id AS recipient_user_id, ctx.id AS main_context_id, f.policies \
         FROM messages m \
         INNER JOIN conversations c ON c.id = m.conversation_id \
         INNER JOIN friendships f ON f.id = c.friendship_id AND f.state = 'accepted' \
         INNER JOIN conversation_participants cp \
           ON cp.conversation_id = m.conversation_id AND cp.user_id <> m.user_id \
         INNER JOIN contexts ctx \
           ON ctx.user_id = cp.user_id AND ctx.main = true \
         WHERE m.kind IN ('transaction_notification', 'transaction_destroy_notification') \
           AND m.action_state = 'pending' \
         ORDER BY m.id ASC LIMIT $1",
    )
    .bind(batch_limit)
    .fetch_all(pool)
    .await?;

    let mut applied = 0_usize;
    for row in candidates {
        if !parse_auto_accept_policy(&row.policies) {
            continue;
        }
        let Ok(Ok(outcome)) = perform_message_action_with_initiator(
            pool,
            row.recipient_user_id,
            row.main_context_id,
            row.conversation_public_id,
            row.message_id,
            MessageActionKind::Apply,
            "automatic",
        )
        .await
        else {
            continue;
        };
        if outcome.outcome == "succeeded" {
            applied += 1;
        }
    }

    Ok(applied)
}

/// Computes `DuePaymentsNotifier`-equivalent unpaid installment counts (`overdue`,
/// `due_today`, `due_tomorrow`) alongside active Web Push subscription counts.
pub async fn run_due_payments_scan(
    pool: &PgPool,
    today: NaiveDate,
) -> Result<Vec<UserDuePaymentSummary>, sqlx::Error> {
    let today_start = today
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let tomorrow_start = (today + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let day_after_start = (today + Duration::days(2))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();

    let rows = sqlx::query_as::<_, DueAggRow>(
        "SELECT ctx.user_id, ctx.id AS main_context_id, \
         COALESCE(SUM(CASE WHEN i.date < $1 THEN 1 ELSE 0 END), 0) AS overdue_count, \
         COALESCE(SUM(CASE WHEN i.date >= $1 AND i.date < $2 THEN 1 ELSE 0 END), 0) AS due_today_count, \
         COALESCE(SUM(CASE WHEN i.date >= $2 AND i.date < $3 THEN 1 ELSE 0 END), 0) AS due_tomorrow_count, \
         (SELECT COUNT(*) FROM subscriptions s WHERE s.user_id = ctx.user_id) AS push_subscription_count \
         FROM contexts ctx \
         INNER JOIN cash_transactions ct ON ct.context_id = ctx.id \
         INNER JOIN installments i ON i.cash_transaction_id = ct.id AND i.installment_type = 'CashInstallment' \
         WHERE ctx.main = true AND COALESCE(i.paid, false) = false AND i.date < $3 \
         GROUP BY ctx.user_id, ctx.id \
         HAVING COALESCE(SUM(CASE WHEN i.date < $2 THEN 1 ELSE 0 END), 0) > 0 \
         ORDER BY ctx.user_id ASC",
    )
    .bind(today_start)
    .bind(tomorrow_start)
    .bind(day_after_start)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| UserDuePaymentSummary {
            user_id: r.user_id,
            main_context_id: r.main_context_id,
            overdue_count: usize::try_from(r.overdue_count).unwrap_or(0),
            due_today_count: usize::try_from(r.due_today_count).unwrap_or(0),
            due_tomorrow_count: usize::try_from(r.due_tomorrow_count).unwrap_or(0),
            push_subscription_count: usize::try_from(r.push_subscription_count).unwrap_or(0),
        })
        .collect())
}

pub async fn run_worker_pass(
    pool: &PgPool,
    config: &AppConfig,
    options: WorkerOptions,
) -> Result<WorkerStats, sqlx::Error> {
    let (ocr_processed, ocr_failed) = run_ocr_extraction_pass(
        pool,
        &config.storage_root,
        &config.jwt_secret,
        options.batch_limit,
    )
    .await?;

    let cutoff = Utc::now() - Duration::hours(options.blob_retention_hours);
    let blobs_purged = run_purge_unattached_blobs_pass(
        pool,
        &config.storage_root,
        cutoff,
        options.batch_limit,
    )
    .await?;

    let auto_applied = run_actionable_message_auto_apply_pass(pool, options.batch_limit).await?;
    let due_summaries = run_due_payments_scan(pool, Utc::now().date_naive()).await?;

    Ok(WorkerStats {
        ocr_processed,
        ocr_failed,
        blobs_purged,
        auto_applied,
        users_with_due_payments: due_summaries.len(),
    })
}
