use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta};
use finance_domain::{
    AuditEventKind, AuditSource, Cents, MutationSource, ReconciliationApplyStatus,
    ReconciliationPlanStatus, now_brasilia,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::repos::piggy_banks::sync_return_projection_tx;
use crate::types::cents_to_pg;

const PIGGY_BANK_INVESTMENT_CODE: &str = "outros_cofrinho";

#[derive(Debug, Clone)]
pub struct PreviewReconciliationInput {
    pub return_cash_transaction_id: i64,
    pub observed_net_cents: Cents,
    pub observed_on: NaiveDate,
    pub installment_date: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct ApplyReconciliationInput {
    pub return_cash_transaction_id: i64,
    pub observed_net_cents: Cents,
    pub observed_on: NaiveDate,
    pub installment_date: Option<NaiveDate>,
    pub digest: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReconciliationPlan {
    pub status: ReconciliationPlanStatus,
    pub reason_code: Option<String>,
    pub issues: Vec<String>,
    pub return_cash_transaction_id: i64,
    pub investment_type_id: Option<i64>,
    pub observed_on: NaiveDate,
    pub installment_date: Option<NaiveDate>,
    pub recorded_remaining_cents: i64,
    pub observed_net_cents: i64,
    pub delta_cents: i64,
    pub lifetime_recorded_cents: i64,
    pub paid_cents: i64,
    pub resulting_lifetime_cents: i64,
    pub digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReconciliationApplyResult {
    pub status: ReconciliationApplyStatus,
    pub reason_code: Option<String>,
    pub plan: ReconciliationPlan,
    pub investment_id: Option<i64>,
    pub audit_operation_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
struct ReturnTxRow {
    id: i64,
    user_id: i64,
    context_id: i64,
    cash_transaction_type: Option<String>,
    date: NaiveDateTime,
    price: i32,
    starting_price: i32,
    paid: Option<bool>,
    updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, FromRow)]
struct ReturnInstallmentRow {
    id: i64,
    number: i32,
    date: NaiveDateTime,
    price: i32,
    paid: Option<bool>,
    updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, FromRow)]
struct ReturnLinkGraphRow {
    id: i64,
    return_date: NaiveDateTime,
    return_price: i32,
    updated_at: NaiveDateTime,
    source_user_id: i64,
    source_context_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct ReturnInvestmentRow {
    id: i64,
    price: i32,
    date: NaiveDateTime,
    updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, FromRow)]
struct TimelineItemRow {
    id: i64,
    date: NaiveDateTime,
    year: i32,
    month: i32,
    price: i32,
    balance: Option<i32>,
}

fn invalid_plan(input: &PreviewReconciliationInput, reason: &str, issues: Vec<String>) -> ReconciliationPlan {
    ReconciliationPlan {
        status: ReconciliationPlanStatus::Invalid,
        reason_code: Some(reason.to_owned()),
        issues,
        return_cash_transaction_id: input.return_cash_transaction_id,
        investment_type_id: None,
        observed_on: input.observed_on,
        installment_date: input.installment_date,
        recorded_remaining_cents: 0,
        observed_net_cents: input.observed_net_cents.as_i64(),
        delta_cents: 0,
        lifetime_recorded_cents: 0,
        paid_cents: 0,
        resulting_lifetime_cents: 0,
        digest: None,
    }
}

pub async fn preview_piggy_bank_reconciliation(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: PreviewReconciliationInput,
) -> Result<ReconciliationPlan, DbError> {
    let mut conn = pool.acquire().await?;
    build_plan_with_executor(&mut conn, user_id, context_id, &input).await
}

pub async fn apply_piggy_bank_reconciliation(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: ApplyReconciliationInput,
) -> Result<ReconciliationApplyResult, DbError> {
    let mut tx = pool.begin().await?;

    let locked_tx = sqlx::query_as::<_, ReturnTxRow>(
        "SELECT id, user_id, context_id, cash_transaction_type, \
                date, price, starting_price, paid, updated_at \
         FROM cash_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3 FOR UPDATE",
    )
    .bind(input.return_cash_transaction_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?;

    let preview_in = PreviewReconciliationInput {
        return_cash_transaction_id: input.return_cash_transaction_id,
        observed_net_cents: input.observed_net_cents,
        observed_on: input.observed_on,
        installment_date: input.installment_date,
    };
    let plan = build_plan_from_row(&mut tx, user_id, context_id, &preview_in, locked_tx).await?;

    if plan.status == ReconciliationPlanStatus::Invalid {
        let reason = plan.reason_code.clone();
        return Ok(ReconciliationApplyResult {
            status: ReconciliationApplyStatus::Invalid,
            reason_code: reason,
            plan,
            investment_id: None,
            audit_operation_id: None,
        });
    }

    let expected_digest = plan.digest.as_deref().unwrap_or("");
    if input.digest.is_empty() || input.digest != expected_digest {
        return Ok(ReconciliationApplyResult {
            status: ReconciliationApplyStatus::Stale,
            reason_code: Some("stale_preview".to_owned()),
            plan,
            investment_id: None,
            audit_operation_id: None,
        });
    }

    if plan.status == ReconciliationPlanStatus::Noop {
        return Ok(ReconciliationApplyResult {
            status: ReconciliationApplyStatus::Noop,
            reason_code: None,
            plan,
            investment_id: None,
            audit_operation_id: None,
        });
    }

    let outcome = execute_reconciliation_mutation_tx(&mut tx, user_id, context_id, &input, &plan).await?;
    tx.commit().await?;
    Ok(outcome)
}

async fn execute_reconciliation_mutation_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    input: &ApplyReconciliationInput,
    plan: &ReconciliationPlan,
) -> Result<ReconciliationApplyResult, DbError> {
    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "operation_kind": "piggy_bank_net_reconciliation",
                "return_cash_transaction_id": plan.return_cash_transaction_id,
                "observed_on": plan.observed_on.to_string(),
                "observed_net_cents": plan.observed_net_cents,
                "delta_cents": plan.delta_cents,
                "preview_digest": plan.digest,
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let bank_account_id = resolve_investment_bank_account_tx(tx, user_id, context_id, plan.return_cash_transaction_id).await?;
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| "OBSERVED NET RECONCILIATION".to_owned(), str::to_uppercase);
    let delta_i32 = cents_to_pg(Cents::new(plan.delta_cents)).map_err(|_| DbError::InvalidPoolSetting {
        detail: "delta overflow",
    })?;
    let observed_ts = input
        .observed_on
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| input.observed_on.and_hms_opt(0, 0, 0).unwrap_or_default());

    let investment_id: i64 = sqlx::query_scalar(
        "INSERT INTO investments \
            (user_id, context_id, user_bank_account_id, investment_type_id, \
             piggy_bank_return_cash_transaction_id, description, price, date, month, year, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(bank_account_id)
    .bind(plan.investment_type_id)
    .bind(plan.return_cash_transaction_id)
    .bind(&desc)
    .bind(delta_i32)
    .bind(observed_ts)
    .bind(i32::try_from(input.observed_on.month()).unwrap_or(1))
    .bind(input.observed_on.year())
    .fetch_one(&mut **tx)
    .await?;

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "Investment".to_owned(),
            item_subtype: None,
            item_id: investment_id,
            event: AuditEventKind::Create,
            whodunnit: Some(user_id.to_string()),
            object: Some(json!({ "id": investment_id, "price": delta_i32, "description": desc })),
            object_changes: None,
            operation_id: op.id,
            owner_id: user_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    if let Err(_e) = sync_return_projection_tx(tx, plan.return_cash_transaction_id, op.id, user_id, context_id).await? {
        return Ok(ReconciliationApplyResult {
            status: ReconciliationApplyStatus::Invalid,
            reason_code: Some("insufficient_for_paid_history".to_owned()),
            plan: plan.clone(),
            investment_id: None,
            audit_operation_id: None,
        });
    }

    if let Some(target_date) = plan.installment_date {
        place_unpaid_installments_tx(tx, plan.return_cash_transaction_id, target_date).await?;
    }
    recalculate_context_balances_tx(tx, context_id).await?;

    Ok(ReconciliationApplyResult {
        status: ReconciliationApplyStatus::Applied,
        reason_code: None,
        plan: plan.clone(),
        investment_id: Some(investment_id),
        audit_operation_id: Some(op.id),
    })
}

async fn resolve_investment_bank_account_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    _context_id: i64,
    return_id: i64,
) -> Result<i64, DbError> {
    let from_ret: Option<i64> = sqlx::query_scalar(
        "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(return_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten();
    if let Some(id) = from_ret {
        return Ok(id);
    }

    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM user_bank_accounts WHERE user_id = $1 ORDER BY active DESC, id ASC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    existing.ok_or(DbError::InvalidPoolSetting {
        detail: "missing user_bank_account for piggy bank investment",
    })
}

async fn place_unpaid_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    target_date: NaiveDate,
) -> Result<(), DbError> {
    let unpaid: Vec<(i64, NaiveDateTime)> = sqlx::query_as(
        "SELECT id, date FROM installments WHERE installment_type = 'CashInstallment' \
         AND cash_transaction_id = $1 AND paid = false ORDER BY number ASC",
    )
    .bind(return_id)
    .fetch_all(&mut **tx)
    .await?;

    let Some((_, first_dt)) = unpaid.first() else {
        return Ok(());
    };
    let shift_days = (target_date - first_dt.date()).num_days();
    if shift_days == 0 {
        return Ok(());
    }

    for (inst_id, dt) in unpaid {
        let moved = dt + TimeDelta::days(shift_days);
        sqlx::query(
            "UPDATE installments SET date = $1, month = $2, year = $3, updated_at = NOW() WHERE id = $4",
        )
        .bind(moved)
        .bind(i32::try_from(moved.month()).unwrap_or(1))
        .bind(moved.year())
        .bind(inst_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn build_plan_with_executor(
    conn: &mut sqlx::PgConnection,
    user_id: i64,
    context_id: i64,
    input: &PreviewReconciliationInput,
) -> Result<ReconciliationPlan, DbError> {
    let ret = sqlx::query_as::<_, ReturnTxRow>(
        "SELECT id, user_id, context_id, cash_transaction_type, \
                date, price, starting_price, paid, updated_at \
         FROM cash_transactions WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
    )
    .bind(input.return_cash_transaction_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *conn)
    .await?;

    build_plan_from_row(conn, user_id, context_id, input, ret).await
}

async fn build_plan_from_row(
    conn: &mut sqlx::PgConnection,
    user_id: i64,
    context_id: i64,
    input: &PreviewReconciliationInput,
    ret: Option<ReturnTxRow>,
) -> Result<ReconciliationPlan, DbError> {
    if input.observed_net_cents.as_i64() <= 0 {
        return Ok(invalid_plan(input, "invalid_observed_value", vec![]));
    }
    let Some(ret_tx) = ret else {
        return Ok(invalid_plan(input, "return_not_found", vec![]));
    };
    if ret_tx.cash_transaction_type.as_deref() != Some("PiggyBank") {
        return Ok(invalid_plan(input, "invalid_return", vec![]));
    }

    let installments = fetch_return_installments(conn, ret_tx.id).await?;
    if !installments.iter().any(|i| !i.paid.unwrap_or(false)) {
        return Ok(invalid_plan(input, "settled_return", vec![]));
    }

    let today = now_brasilia().date_naive();
    let inst_date = match input.installment_date {
        Some(d) => Some(d),
        None => Some(calculate_safe_installment_date(conn, context_id, &installments, today).await?),
    };
    if inst_date.is_none_or(|d| d < today) {
        return Ok(invalid_plan(input, "invalid_installment_date", vec![]));
    }

    let links = fetch_return_links(conn, ret_tx.id).await?;
    let investments = fetch_return_investments(conn, ret_tx.id).await?;
    let issues = collect_graph_issues(&ret_tx, &installments, &links, &investments, user_id, context_id);
    if !issues.is_empty() {
        return Ok(invalid_plan(input, "invalid_return_graph", issues));
    }

    let inv_type_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM investment_types WHERE investment_type_code = $1 LIMIT 1",
    )
    .bind(PIGGY_BANK_INVESTMENT_CODE)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(investment_type_id) = inv_type_id else {
        return Ok(invalid_plan(input, "missing_investment_configuration", vec![]));
    };

    Ok(assemble_valid_plan(
        input,
        &ret_tx,
        investment_type_id,
        inst_date,
        &installments,
        &links,
        &investments,
    ))
}

fn assemble_valid_plan(
    input: &PreviewReconciliationInput,
    ret_tx: &ReturnTxRow,
    investment_type_id: i64,
    installment_date: Option<NaiveDate>,
    installments: &[ReturnInstallmentRow],
    links: &[ReturnLinkGraphRow],
    investments: &[ReturnInvestmentRow],
) -> ReconciliationPlan {
    let paid_cents: i64 = installments
        .iter()
        .filter(|i| i.paid.unwrap_or(false))
        .map(|i| i64::from(i.price))
        .sum();
    let recorded_remaining_cents: i64 = installments
        .iter()
        .filter(|i| !i.paid.unwrap_or(false))
        .map(|i| i64::from(i.price))
        .sum();
    let lifetime_recorded_cents = i64::from(ret_tx.price);
    let observed_net = input.observed_net_cents.as_i64();
    let delta_cents = observed_net - recorded_remaining_cents;
    let resulting_lifetime_cents = lifetime_recorded_cents + delta_cents;
    let status = if delta_cents == 0 {
        ReconciliationPlanStatus::Noop
    } else {
        ReconciliationPlanStatus::Ready
    };

    let digest_payload = json!({
        "user_id": ret_tx.user_id,
        "context_id": ret_tx.context_id,
        "return_cash_transaction_id": ret_tx.id,
        "investment_type_id": investment_type_id,
        "observed_on": input.observed_on.to_string(),
        "observed_net_cents": observed_net,
        "delta_cents": delta_cents,
        "recorded_remaining_cents": recorded_remaining_cents,
        "lifetime_recorded_cents": lifetime_recorded_cents,
        "paid_cents": paid_cents,
        "resulting_lifetime_cents": resulting_lifetime_cents,
        "return_tx": {
            "price": ret_tx.price,
            "starting_price": ret_tx.starting_price,
            "paid": ret_tx.paid,
            "date": ret_tx.date.to_string(),
            "updated_at": ret_tx.updated_at.to_string(),
        },
        "installments": installments.iter().map(|i| json!({
            "id": i.id,
            "number": i.number,
            "price": i.price,
            "paid": i.paid,
            "date": i.date.to_string(),
            "updated_at": i.updated_at.to_string(),
        })).collect::<Vec<Value>>(),
        "links": links.iter().map(|l| json!({
            "id": l.id,
            "return_price": l.return_price,
            "return_date": l.return_date.to_string(),
            "updated_at": l.updated_at.to_string(),
        })).collect::<Vec<Value>>(),
        "investments": investments.iter().map(|v| json!({
            "id": v.id,
            "price": v.price,
            "date": v.date.to_string(),
            "updated_at": v.updated_at.to_string(),
        })).collect::<Vec<Value>>(),
    });
    let hash = Sha256::digest(digest_payload.to_string().as_bytes());
    let digest = hex::encode(hash);

    ReconciliationPlan {
        status,
        reason_code: None,
        issues: vec![],
        return_cash_transaction_id: ret_tx.id,
        investment_type_id: Some(investment_type_id),
        observed_on: input.observed_on,
        installment_date,
        recorded_remaining_cents,
        observed_net_cents: observed_net,
        delta_cents,
        lifetime_recorded_cents,
        paid_cents,
        resulting_lifetime_cents,
        digest: Some(digest),
    }
}

fn collect_graph_issues(
    ret_tx: &ReturnTxRow,
    installments: &[ReturnInstallmentRow],
    links: &[ReturnLinkGraphRow],
    investments: &[ReturnInvestmentRow],
    user_id: i64,
    context_id: i64,
) -> Vec<String> {
    let mut issues = Vec::new();
    if links.is_empty() {
        issues.push("missing_contributions".to_owned());
    }
    if links
        .iter()
        .any(|l| l.source_user_id != user_id || l.source_context_id != context_id)
    {
        issues.push("invalid_contribution".to_owned());
    }

    let lifetime: i64 = links.iter().map(|l| i64::from(l.return_price)).sum::<i64>()
        + investments.iter().map(|v| i64::from(v.price)).sum::<i64>();
    if i64::from(ret_tx.price) != lifetime {
        issues.push("return_total_mismatch".to_owned());
    }
    if i64::from(ret_tx.starting_price) != lifetime {
        issues.push("return_starting_total_mismatch".to_owned());
    }
    if installments.is_empty() {
        issues.push("missing_installments".to_owned());
    }
    if installments.iter().any(|i| i.price <= 0) {
        issues.push("invalid_installment_amount".to_owned());
    }
    let inst_sum: i64 = installments.iter().map(|i| i64::from(i.price)).sum();
    if inst_sum != lifetime {
        issues.push("installment_total_mismatch".to_owned());
    }
    if installments.iter().filter(|i| !i.paid.unwrap_or(false)).count() > 1 {
        issues.push("multiple_unpaid_installments".to_owned());
    }
    let all_paid = !installments.is_empty() && installments.iter().all(|i| i.paid.unwrap_or(false));
    if ret_tx.paid.unwrap_or(false) != all_paid {
        issues.push("return_paid_state_mismatch".to_owned());
    }
    issues
}

async fn calculate_safe_installment_date(
    conn: &mut sqlx::PgConnection,
    context_id: i64,
    return_installments: &[ReturnInstallmentRow],
    reference_date: NaiveDate,
) -> Result<NaiveDate, DbError> {
    let excluded_ids: Vec<i64> = return_installments
        .iter()
        .filter(|i| !i.paid.unwrap_or(false))
        .map(|i| i.id)
        .collect();
    let scheduled = return_installments
        .iter()
        .filter(|i| !i.paid.unwrap_or(false))
        .map(|i| i.date.date())
        .min();

    let rows = sqlx::query_as::<_, TimelineItemRow>(
        "SELECT i.id, i.date, i.year, i.month, i.price, i.balance \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE ct.context_id = $1 AND i.installment_type = 'CashInstallment' \
         ORDER BY COALESCE(i.order_id, 0) ASC, i.date ASC, i.id ASC",
    )
    .bind(context_id)
    .fetch_all(&mut *conn)
    .await?;

    let ref_month = (reference_date.year(), i32::try_from(reference_date.month()).unwrap_or(1));
    let mut excluded_total = 0_i64;
    for row in rows {
        if excluded_ids.contains(&row.id) {
            excluded_total += i64::from(row.price);
            continue;
        }
        if (row.year, row.month) < ref_month {
            continue;
        }
        if let Some(bal) = row.balance
            && i64::from(bal) - excluded_total < 0
        {
            return Ok(row.date.date().max(reference_date));
        }
    }

    Ok(scheduled.map_or(reference_date, |d| d.max(reference_date)))
}

async fn fetch_return_installments(
    conn: &mut sqlx::PgConnection,
    return_id: i64,
) -> Result<Vec<ReturnInstallmentRow>, DbError> {
    sqlx::query_as::<_, ReturnInstallmentRow>(
        "SELECT id, number, date, price, paid, updated_at \
         FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
         ORDER BY id ASC",
    )
    .bind(return_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}

async fn fetch_return_links(
    conn: &mut sqlx::PgConnection,
    return_id: i64,
) -> Result<Vec<ReturnLinkGraphRow>, DbError> {
    sqlx::query_as::<_, ReturnLinkGraphRow>(
        "SELECT pb.id, pb.return_date, pb.return_price, pb.updated_at, \
                src.user_id AS source_user_id, src.context_id AS source_context_id \
         FROM piggy_banks pb \
         JOIN cash_transactions src ON src.id = pb.source_cash_transaction_id \
         WHERE pb.return_cash_transaction_id = $1 ORDER BY pb.id ASC",
    )
    .bind(return_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}

async fn fetch_return_investments(
    conn: &mut sqlx::PgConnection,
    return_id: i64,
) -> Result<Vec<ReturnInvestmentRow>, DbError> {
    sqlx::query_as::<_, ReturnInvestmentRow>(
        "SELECT id, price, date, updated_at FROM investments \
         WHERE piggy_bank_return_cash_transaction_id = $1 ORDER BY id ASC",
    )
    .bind(return_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}
