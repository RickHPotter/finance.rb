use chrono::Utc;
use finance_domain::AuditEventKind;
use serde_json::json;
use sqlx::{FromRow, PgPool};
use thiserror::Error;

use crate::pool::DbError;
use crate::repos::audits::{SimpleAuditEntry, record_simple_audit_tx};

#[derive(Debug, Clone)]
pub struct HealthCheckFindingRecord {
    pub record_type: String,
    pub record_id: i64,
    pub label: String,
    pub detail: String,
    pub link_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HealthCheckResultRecord {
    pub key: String,
    pub severity: String,
    pub repairable: bool,
    pub issues_count: usize,
    pub findings: Vec<HealthCheckFindingRecord>,
}

#[derive(Debug, Clone)]
pub struct HealthCheckDashboardRecord {
    pub checked_at: String,
    pub total_checks: usize,
    pub passing_checks: usize,
    pub total_findings: usize,
    pub checks: Vec<HealthCheckResultRecord>,
}

#[derive(Debug, Clone)]
pub struct HealthCheckRepairOutcome {
    pub check_key: String,
    pub repaired_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HealthCheckError {
    #[error("unknown health check key")]
    UnknownCheckKey,
    #[error("health check is not repairable")]
    NotRepairable,
}

#[derive(Debug, FromRow)]
struct FindingRow {
    record_type: String,
    record_id: i64,
    label: String,
    detail: String,
}

pub async fn run_health_check_diagnostics(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckDashboardRecord, DbError> {
    let exchange_trio = check_exchange_trio(pool, user_id, context_id).await?;
    let exchange_return = check_exchange_return(pool, user_id, context_id).await?;
    let card_exchange_projection = check_card_exchange_projection(pool, user_id, context_id).await?;
    let misplaced_exchange_intent =
        check_misplaced_exchange_intent(pool, user_id, context_id).await?;
    let piggy_bank = check_piggy_bank(pool, user_id, context_id).await?;
    let allocation_rollups = check_allocation_rollups(pool, user_id).await?;

    let checks = vec![
        exchange_trio,
        exchange_return,
        card_exchange_projection,
        misplaced_exchange_intent,
        piggy_bank,
        allocation_rollups,
    ];
    let total_checks = checks.len();
    let passing_checks = checks.iter().filter(|c| c.issues_count == 0).count();
    let total_findings = checks.iter().map(|c| c.issues_count).sum();

    Ok(HealthCheckDashboardRecord {
        checked_at: Utc::now().to_rfc3339(),
        total_checks,
        passing_checks,
        total_findings,
        checks,
    })
}

pub async fn repair_health_check(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    check_key: &str,
) -> Result<Result<HealthCheckRepairOutcome, HealthCheckError>, DbError> {
    let repaired_count = match check_key {
        "exchange_trio" => repair_exchange_trio(pool, user_id, context_id).await?,
        "exchange_return" => repair_exchange_return(pool, user_id, context_id).await?,
        "misplaced_exchange_intent" => {
            repair_misplaced_exchange_intent(pool, user_id, context_id).await?
        }
        "piggy_bank" => repair_piggy_bank(pool, user_id, context_id).await?,
        "allocation_rollups" => repair_allocation_rollups(pool, user_id).await?,
        "card_exchange_projection" => return Ok(Err(HealthCheckError::NotRepairable)),
        _ => return Ok(Err(HealthCheckError::UnknownCheckKey)),
    };

    if repaired_count > 0 {
        let mut audit_tx = pool.begin().await?;
        record_simple_audit_tx(
            &mut audit_tx,
            SimpleAuditEntry {
                user_id,
                context_id: Some(context_id),
                action: "health_check_repair",
                item_type: "HealthCheck",
                item_id: context_id,
                event: AuditEventKind::Update,
                object: Some(json!({
                    "check_key": check_key,
                    "repaired_count": repaired_count,
                })),
                object_changes: None,
            },
        )
        .await?;
        audit_tx.commit().await?;
    }

    Ok(Ok(HealthCheckRepairOutcome {
        check_key: check_key.to_owned(),
        repaired_count,
    }))
}

pub async fn repair_all_health_checks(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Vec<HealthCheckRepairOutcome>, DbError> {
    let mut outcomes = Vec::new();
    for key in [
        "exchange_trio",
        "exchange_return",
        "misplaced_exchange_intent",
        "piggy_bank",
        "allocation_rollups",
    ] {
        if let Ok(outcome) = repair_health_check(pool, user_id, context_id, key).await? {
            outcomes.push(outcome);
        }
    }
    Ok(outcomes)
}

fn link_for_record(record_type: &str, record_id: i64) -> Option<String> {
    match record_type {
        "CardTransaction" => Some(format!("/card-transactions/{record_id}/edit")),
        "CashTransaction" => Some(format!("/cash/{record_id}/edit")),
        "Category" => Some(format!("/categories/{record_id}")),
        "Entity" => Some(format!("/entities/{record_id}")),
        "Investment" | "PiggyBank" => Some("/piggy-banks".to_owned()),
        _ => None,
    }
}

fn build_check_result(
    key: &str,
    severity: &str,
    repairable: bool,
    rows: Vec<FindingRow>,
) -> HealthCheckResultRecord {
    let findings: Vec<HealthCheckFindingRecord> = rows
        .into_iter()
        .map(|r| {
            let link_path = link_for_record(&r.record_type, r.record_id);
            HealthCheckFindingRecord {
                record_type: r.record_type,
                record_id: r.record_id,
                label: r.label,
                detail: r.detail,
                link_path,
            }
        })
        .collect();
    HealthCheckResultRecord {
        key: key.to_owned(),
        severity: severity.to_owned(),
        repairable,
        issues_count: findings.len(),
        findings,
    }
}

async fn check_exchange_trio(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT et.transactable_type AS record_type, \
                et.transactable_id AS record_id, \
                COALESCE(e.entity_name, 'Entity') AS label, \
                format('stored count=%s actual=%s; stored return=%s actual=%s', \
                       COALESCE(et.exchanges_count, 0), COUNT(ex.id), \
                       COALESCE(et.price_to_be_returned, 0), COALESCE(SUM(ex.price), 0)) AS detail \
         FROM entity_transactions et \
         INNER JOIN entities e ON e.id = et.entity_id \
         LEFT JOIN exchanges ex ON ex.entity_transaction_id = et.id \
         LEFT JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND ct.id = et.transactable_id \
         LEFT JOIN cash_transactions cst ON et.transactable_type = 'CashTransaction' AND cst.id = et.transactable_id \
         WHERE e.user_id = $1 \
           AND ((ct.id IS NOT NULL AND ct.context_id = $2) OR (cst.id IS NOT NULL AND cst.context_id = $2)) \
         GROUP BY et.id, et.transactable_type, et.transactable_id, e.entity_name, et.exchanges_count, et.price_to_be_returned \
         HAVING COALESCE(et.exchanges_count, 0) <> COUNT(ex.id) \
             OR COALESCE(et.price_to_be_returned, 0) <> COALESCE(SUM(ex.price), 0) \
         LIMIT 50",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(build_check_result("exchange_trio", "error", true, rows))
}

async fn check_exchange_return(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT 'CashTransaction'::text AS record_type, \
                ct.id AS record_id, \
                ct.description AS label, \
                'ExchangeReturn cash transaction is missing EXCHANGE RETURN category'::text AS detail \
         FROM cash_transactions ct \
         WHERE ct.user_id = $1 AND ct.context_id = $2 \
           AND ct.cash_transaction_type = 'ExchangeReturn' \
           AND NOT EXISTS ( \
               SELECT 1 FROM category_transactions ctx \
               INNER JOIN categories cat ON cat.id = ctx.category_id \
               WHERE ctx.transactable_type = 'CashTransaction' \
                 AND ctx.transactable_id = ct.id \
                 AND cat.user_id = $1 \
                 AND cat.built_in = true \
                 AND UPPER(cat.category_name) = 'EXCHANGE RETURN' \
           ) \
         LIMIT 50",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(build_check_result("exchange_return", "error", true, rows))
}

async fn check_card_exchange_projection(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT 'CardTransaction'::text AS record_type, \
                ct.id AS record_id, \
                ct.description AS label, \
                format('Card-bound exchange %04d-%02d missing CardInstallment cash projection', ex.year, ex.month) AS detail \
         FROM exchanges ex \
         INNER JOIN entity_transactions et ON et.id = ex.entity_transaction_id \
         INNER JOIN card_transactions ct ON ct.id = et.transactable_id \
         WHERE et.transactable_type = 'CardTransaction' \
           AND ex.bound_type = 'card_bound' \
           AND ct.user_id = $1 AND ct.context_id = $2 \
           AND NOT EXISTS ( \
               SELECT 1 FROM cash_transactions cst \
               WHERE cst.user_id = $1 AND cst.context_id = $2 \
                 AND cst.cash_transaction_type = 'CardInstallment' \
                 AND cst.user_card_id = ct.user_card_id \
                 AND cst.year = ex.year AND cst.month = ex.month \
           ) \
         LIMIT 50",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(build_check_result(
        "card_exchange_projection",
        "warning",
        false,
        rows,
    ))
}

async fn check_misplaced_exchange_intent(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT DISTINCT et.transactable_type AS record_type, \
                et.transactable_id AS record_id, \
                COALESCE(ct.description, cst.description) AS label, \
                'Transaction has exchanges but is missing built-in EXCHANGE category'::text AS detail \
         FROM entity_transactions et \
         LEFT JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND ct.id = et.transactable_id \
         LEFT JOIN cash_transactions cst ON et.transactable_type = 'CashTransaction' AND cst.id = et.transactable_id \
         WHERE COALESCE(et.exchanges_count, 0) > 0 \
           AND ((ct.id IS NOT NULL AND ct.user_id = $1 AND ct.context_id = $2) \
             OR (cst.id IS NOT NULL AND cst.user_id = $1 AND cst.context_id = $2 \
                 AND COALESCE(cst.cash_transaction_type, '') NOT IN ('ExchangeReturn', 'CardInstallment', 'CardAdvance', 'CardPayment'))) \
           AND NOT EXISTS ( \
               SELECT 1 FROM category_transactions ctx \
               INNER JOIN categories cat ON cat.id = ctx.category_id \
               WHERE ctx.transactable_type = et.transactable_type \
                 AND ctx.transactable_id = et.transactable_id \
                 AND cat.user_id = $1 \
                 AND cat.built_in = true \
                 AND UPPER(cat.category_name) = 'EXCHANGE' \
           ) \
         LIMIT 50",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(build_check_result(
        "misplaced_exchange_intent",
        "warning",
        true,
        rows,
    ))
}

async fn check_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT 'PiggyBank'::text AS record_type, \
                pb.id AS record_id, \
                src.description AS label, \
                CASE \
                    WHEN ret.id IS NULL THEN 'Missing return cash transaction' \
                    ELSE format('Stored return_price=%s disagrees with return tx price=%s', pb.return_price, ABS(ret.price)) \
                END AS detail \
         FROM piggy_banks pb \
         INNER JOIN cash_transactions src ON src.id = pb.source_cash_transaction_id \
         LEFT JOIN cash_transactions ret ON ret.id = pb.return_cash_transaction_id \
         WHERE src.user_id = $1 AND src.context_id = $2 \
           AND (ret.id IS NULL OR pb.return_price <> ABS(ret.price)) \
         LIMIT 50",
    )
    .bind(user_id)
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    Ok(build_check_result("piggy_bank", "error", true, rows))
}

async fn check_allocation_rollups(
    pool: &PgPool,
    user_id: i64,
) -> Result<HealthCheckResultRecord, DbError> {
    let cat_rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT 'Category'::text AS record_type, \
                c.id AS record_id, \
                c.category_name AS label, \
                format('stored card=(%s, %s) actual=(%s, %s); cash=(%s, %s) actual=(%s, %s)', \
                       c.card_transactions_count, c.card_transactions_total, \
                       COALESCE(live.card_cnt, 0), COALESCE(live.card_sum, 0), \
                       c.cash_transactions_count, c.cash_transactions_total, \
                       COALESCE(live.cash_cnt, 0), COALESCE(live.cash_sum, 0)) AS detail \
         FROM categories c \
         LEFT JOIN LATERAL ( \
             SELECT \
                 COUNT(*) FILTER (WHERE ctx.transactable_type = 'CardTransaction')::int AS card_cnt, \
                 COALESCE(SUM(ct.price) FILTER (WHERE ctx.transactable_type = 'CardTransaction'), 0)::int AS card_sum, \
                 COUNT(*) FILTER (WHERE ctx.transactable_type = 'CashTransaction')::int AS cash_cnt, \
                 COALESCE(SUM(cst.price) FILTER (WHERE ctx.transactable_type = 'CashTransaction'), 0)::int AS cash_sum \
             FROM category_transactions ctx \
             LEFT JOIN card_transactions ct ON ctx.transactable_type = 'CardTransaction' AND ct.id = ctx.transactable_id \
             LEFT JOIN cash_transactions cst ON ctx.transactable_type = 'CashTransaction' AND cst.id = ctx.transactable_id \
             WHERE ctx.category_id = c.id \
         ) live ON true \
         WHERE c.user_id = $1 \
           AND (c.card_transactions_count <> COALESCE(live.card_cnt, 0) \
             OR c.card_transactions_total <> COALESCE(live.card_sum, 0) \
             OR c.cash_transactions_count <> COALESCE(live.cash_cnt, 0) \
             OR c.cash_transactions_total <> COALESCE(live.cash_sum, 0)) \
         LIMIT 25",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let ent_rows: Vec<FindingRow> = sqlx::query_as(
        "SELECT 'Entity'::text AS record_type, \
                e.id AS record_id, \
                e.entity_name AS label, \
                format('stored card=(%s, %s) actual=(%s, %s); cash=(%s, %s) actual=(%s, %s)', \
                       e.card_transactions_count, e.card_transactions_total, \
                       COALESCE(live.card_cnt, 0), COALESCE(live.card_sum, 0), \
                       e.cash_transactions_count, e.cash_transactions_total, \
                       COALESCE(live.cash_cnt, 0), COALESCE(live.cash_sum, 0)) AS detail \
         FROM entities e \
         LEFT JOIN LATERAL ( \
             SELECT \
                 COUNT(*) FILTER (WHERE et.transactable_type = 'CardTransaction')::int AS card_cnt, \
                 COALESCE(SUM(ct.price) FILTER (WHERE et.transactable_type = 'CardTransaction'), 0)::int AS card_sum, \
                 COUNT(*) FILTER (WHERE et.transactable_type = 'CashTransaction')::int AS cash_cnt, \
                 COALESCE(SUM(cst.price) FILTER (WHERE et.transactable_type = 'CashTransaction'), 0)::int AS cash_sum \
             FROM entity_transactions et \
             LEFT JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND ct.id = et.transactable_id \
             LEFT JOIN cash_transactions cst ON et.transactable_type = 'CashTransaction' AND cst.id = et.transactable_id \
             WHERE et.entity_id = e.id \
         ) live ON true \
         WHERE e.user_id = $1 \
           AND (e.card_transactions_count <> COALESCE(live.card_cnt, 0) \
             OR e.card_transactions_total <> COALESCE(live.card_sum, 0) \
             OR e.cash_transactions_count <> COALESCE(live.cash_cnt, 0) \
             OR e.cash_transactions_total <> COALESCE(live.cash_sum, 0)) \
         LIMIT 25",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut rows = cat_rows;
    rows.extend(ent_rows);
    Ok(build_check_result("allocation_rollups", "warning", true, rows))
}

async fn repair_exchange_trio(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<usize, DbError> {
    let res = sqlx::query(
        "UPDATE entity_transactions et \
         SET exchanges_count = sub.actual_cnt, \
             price_to_be_returned = sub.actual_sum, \
             updated_at = NOW() \
         FROM ( \
             SELECT et2.id, \
                    COUNT(ex.id)::int AS actual_cnt, \
                    COALESCE(SUM(ex.price), 0)::int AS actual_sum \
             FROM entity_transactions et2 \
             INNER JOIN entities e ON e.id = et2.entity_id \
             LEFT JOIN exchanges ex ON ex.entity_transaction_id = et2.id \
             LEFT JOIN card_transactions ct ON et2.transactable_type = 'CardTransaction' AND ct.id = et2.transactable_id \
             LEFT JOIN cash_transactions cst ON et2.transactable_type = 'CashTransaction' AND cst.id = et2.transactable_id \
             WHERE e.user_id = $1 \
               AND ((ct.id IS NOT NULL AND ct.context_id = $2) OR (cst.id IS NOT NULL AND cst.context_id = $2)) \
             GROUP BY et2.id \
         ) sub \
         WHERE et.id = sub.id \
           AND (COALESCE(et.exchanges_count, 0) <> sub.actual_cnt \
             OR COALESCE(et.price_to_be_returned, 0) <> sub.actual_sum)",
    )
    .bind(user_id)
    .bind(context_id)
    .execute(pool)
    .await?;
    Ok(usize::try_from(res.rows_affected()).unwrap_or(0))
}

async fn repair_exchange_return(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<usize, DbError> {
    let Some(cat_id): Option<i64> = sqlx::query_scalar(
        "SELECT id FROM categories WHERE user_id = $1 AND built_in = true AND UPPER(category_name) = 'EXCHANGE RETURN' LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(0);
    };

    let res = sqlx::query(
        "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
         SELECT $1, 'CashTransaction', ct.id, NOW(), NOW() \
         FROM cash_transactions ct \
         WHERE ct.user_id = $2 AND ct.context_id = $3 \
           AND ct.cash_transaction_type = 'ExchangeReturn' \
           AND NOT EXISTS ( \
               SELECT 1 FROM category_transactions ctx \
               WHERE ctx.category_id = $1 AND ctx.transactable_type = 'CashTransaction' AND ctx.transactable_id = ct.id \
           )",
    )
    .bind(cat_id)
    .bind(user_id)
    .bind(context_id)
    .execute(pool)
    .await?;
    Ok(usize::try_from(res.rows_affected()).unwrap_or(0))
}

async fn repair_misplaced_exchange_intent(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<usize, DbError> {
    let Some(cat_id): Option<i64> = sqlx::query_scalar(
        "SELECT id FROM categories WHERE user_id = $1 AND built_in = true AND UPPER(category_name) = 'EXCHANGE' LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(0);
    };

    let res = sqlx::query(
        "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
         SELECT DISTINCT $1, et.transactable_type, et.transactable_id, NOW(), NOW() \
         FROM entity_transactions et \
         LEFT JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND ct.id = et.transactable_id \
         LEFT JOIN cash_transactions cst ON et.transactable_type = 'CashTransaction' AND cst.id = et.transactable_id \
         WHERE COALESCE(et.exchanges_count, 0) > 0 \
           AND ((ct.id IS NOT NULL AND ct.user_id = $2 AND ct.context_id = $3) \
             OR (cst.id IS NOT NULL AND cst.user_id = $2 AND cst.context_id = $3 \
                 AND COALESCE(cst.cash_transaction_type, '') NOT IN ('ExchangeReturn', 'CardInstallment', 'CardAdvance', 'CardPayment'))) \
           AND NOT EXISTS ( \
               SELECT 1 FROM category_transactions ctx \
               WHERE ctx.category_id = $1 AND ctx.transactable_type = et.transactable_type AND ctx.transactable_id = et.transactable_id \
           )",
    )
    .bind(cat_id)
    .bind(user_id)
    .bind(context_id)
    .execute(pool)
    .await?;
    Ok(usize::try_from(res.rows_affected()).unwrap_or(0))
}

async fn repair_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<usize, DbError> {
    let res = sqlx::query(
        "UPDATE piggy_banks pb \
         SET return_price = ABS(ret.price), updated_at = NOW() \
         FROM cash_transactions src, cash_transactions ret \
         WHERE pb.source_cash_transaction_id = src.id \
           AND pb.return_cash_transaction_id = ret.id \
           AND src.user_id = $1 AND src.context_id = $2 \
           AND ABS(ret.price) > 0 \
           AND pb.return_price <> ABS(ret.price)",
    )
    .bind(user_id)
    .bind(context_id)
    .execute(pool)
    .await?;
    Ok(usize::try_from(res.rows_affected()).unwrap_or(0))
}

async fn repair_allocation_rollups(pool: &PgPool, user_id: i64) -> Result<usize, DbError> {
    let mut tx = pool.begin().await?;

    let cat_res = sqlx::query(
        "UPDATE categories c \
         SET card_transactions_count = COALESCE(live.card_cnt, 0), \
             card_transactions_total = COALESCE(live.card_sum, 0), \
             cash_transactions_count = COALESCE(live.cash_cnt, 0), \
             cash_transactions_total = COALESCE(live.cash_sum, 0), \
             updated_at = NOW() \
         FROM ( \
             SELECT c2.id, \
                    COUNT(*) FILTER (WHERE ctx.transactable_type = 'CardTransaction')::int AS card_cnt, \
                    COALESCE(SUM(ct.price) FILTER (WHERE ctx.transactable_type = 'CardTransaction'), 0)::int AS card_sum, \
                    COUNT(*) FILTER (WHERE ctx.transactable_type = 'CashTransaction')::int AS cash_cnt, \
                    COALESCE(SUM(cst.price) FILTER (WHERE ctx.transactable_type = 'CashTransaction'), 0)::int AS cash_sum \
             FROM categories c2 \
             LEFT JOIN category_transactions ctx ON ctx.category_id = c2.id \
             LEFT JOIN card_transactions ct ON ctx.transactable_type = 'CardTransaction' AND ct.id = ctx.transactable_id \
             LEFT JOIN cash_transactions cst ON ctx.transactable_type = 'CashTransaction' AND cst.id = ctx.transactable_id \
             WHERE c2.user_id = $1 \
             GROUP BY c2.id \
         ) live \
         WHERE c.id = live.id \
           AND (c.card_transactions_count <> COALESCE(live.card_cnt, 0) \
             OR c.card_transactions_total <> COALESCE(live.card_sum, 0) \
             OR c.cash_transactions_count <> COALESCE(live.cash_cnt, 0) \
             OR c.cash_transactions_total <> COALESCE(live.cash_sum, 0))",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    let ent_res = sqlx::query(
        "UPDATE entities e \
         SET card_transactions_count = COALESCE(live.card_cnt, 0), \
             card_transactions_total = COALESCE(live.card_sum, 0), \
             cash_transactions_count = COALESCE(live.cash_cnt, 0), \
             cash_transactions_total = COALESCE(live.cash_sum, 0), \
             updated_at = NOW() \
         FROM ( \
             SELECT e2.id, \
                    COUNT(*) FILTER (WHERE et.transactable_type = 'CardTransaction')::int AS card_cnt, \
                    COALESCE(SUM(ct.price) FILTER (WHERE et.transactable_type = 'CardTransaction'), 0)::int AS card_sum, \
                    COUNT(*) FILTER (WHERE et.transactable_type = 'CashTransaction')::int AS cash_cnt, \
                    COALESCE(SUM(cst.price) FILTER (WHERE et.transactable_type = 'CashTransaction'), 0)::int AS cash_sum \
             FROM entities e2 \
             LEFT JOIN entity_transactions et ON et.entity_id = e2.id \
             LEFT JOIN card_transactions ct ON et.transactable_type = 'CardTransaction' AND ct.id = et.transactable_id \
             LEFT JOIN cash_transactions cst ON et.transactable_type = 'CashTransaction' AND cst.id = et.transactable_id \
             WHERE e2.user_id = $1 \
             GROUP BY e2.id \
         ) live \
         WHERE e.id = live.id \
           AND (e.card_transactions_count <> COALESCE(live.card_cnt, 0) \
             OR e.card_transactions_total <> COALESCE(live.card_sum, 0) \
             OR e.cash_transactions_count <> COALESCE(live.cash_cnt, 0) \
             OR e.cash_transactions_total <> COALESCE(live.cash_sum, 0))",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let total = cat_res.rows_affected().saturating_add(ent_res.rows_affected());
    Ok(usize::try_from(total).unwrap_or(0))
}
