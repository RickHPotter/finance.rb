use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{
    AuditEventKind, AuditSource, Cents, IofStatus, MutationSource, default_iof_exempt_on,
    evaluate_iof_status, now_brasilia,
};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};
use crate::repos::card_transactions::cash_transaction_has_paid_history_tx;
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct PiggyBankRow {
    pub id: i64,
    pub source_cash_transaction_id: i64,
    pub return_cash_transaction_id: Option<i64>,
    pub return_date: NaiveDateTime,
    pub return_price: i32,
    pub iof_exempt_on: Option<NaiveDate>,
    pub source_description: String,
    pub source_date: NaiveDateTime,
    pub source_price: i32,
    pub source_paid: Option<bool>,
    pub return_description: Option<String>,
    pub return_paid: Option<bool>,
    pub return_total_price: Option<i32>,
    pub return_paid_cents: i64,
    pub return_remaining_cents: i64,
}

#[derive(Debug, Clone)]
pub struct PiggyBankDetail {
    pub id: i64,
    pub source_cash_transaction_id: i64,
    pub return_cash_transaction_id: Option<i64>,
    pub return_date: NaiveDateTime,
    pub return_price: i32,
    pub iof_exempt_on: Option<NaiveDate>,
    pub iof_status: IofStatus,
    pub days_until_iof_exempt: Option<i64>,
    pub source_description: String,
    pub source_date: NaiveDateTime,
    pub source_price: i32,
    pub source_paid: bool,
    pub return_description: Option<String>,
    pub return_paid: bool,
    pub return_total_price: Option<i32>,
    pub return_paid_cents: i64,
    pub return_remaining_cents: i64,
}

#[derive(Debug, Clone)]
pub struct CreatePiggyBankInput {
    pub source_cash_transaction_id: i64,
    pub return_cash_transaction_id: Option<i64>,
    pub return_date: NaiveDate,
    pub return_price: Cents,
    pub iof_exempt_on: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct UpdatePiggyBankInput {
    pub return_date: Option<NaiveDate>,
    pub return_price: Option<Cents>,
    pub iof_exempt_on: Option<Option<NaiveDate>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PiggyBankError {
    #[error("piggy bank record was not found")]
    NotFound,
    #[error("source cash transaction was not found")]
    SourceTransactionNotFound,
    #[error("source cash transaction already has a piggy bank link")]
    SourceAlreadyLinked,
    #[error("return cash transaction is invalid or closed for grouping")]
    InvalidReturnGroup,
    #[error("return price must be greater than zero")]
    InvalidReturnPrice,
    #[error("return price is insufficient for already paid installments")]
    InsufficientForPaidHistory,
    #[error("paid history locks this piggy bank projection")]
    PaidHistoryLocked,
}

#[derive(Debug, Clone, FromRow)]
struct SourceCashRow {
    id: i64,
    description: String,
    date: NaiveDateTime,
    user_bank_account_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct ReturnGroupLinkRow {
    pub return_date: NaiveDateTime,
    pub return_price: i32,
}

fn enrich_row(row: PiggyBankRow, today: NaiveDate) -> PiggyBankDetail {
    let iof_status = evaluate_iof_status(row.iof_exempt_on, today);
    let days_until_iof_exempt = finance_domain::days_until_iof_exempt(row.iof_exempt_on, today);
    PiggyBankDetail {
        id: row.id,
        source_cash_transaction_id: row.source_cash_transaction_id,
        return_cash_transaction_id: row.return_cash_transaction_id,
        return_date: row.return_date,
        return_price: row.return_price,
        iof_exempt_on: row.iof_exempt_on,
        iof_status,
        days_until_iof_exempt,
        source_description: row.source_description,
        source_date: row.source_date,
        source_price: row.source_price,
        source_paid: row.source_paid.unwrap_or(false),
        return_description: row.return_description,
        return_paid: row.return_paid.unwrap_or(false),
        return_total_price: row.return_total_price,
        return_paid_cents: row.return_paid_cents,
        return_remaining_cents: row.return_remaining_cents,
    }
}

const PIGGY_BANK_SELECT: &str = "SELECT pb.id, pb.source_cash_transaction_id, pb.return_cash_transaction_id, \
    pb.return_date, pb.return_price, pb.iof_exempt_on, \
    src.description AS source_description, src.date AS source_date, src.price AS source_price, src.paid AS source_paid, \
    ret.description AS return_description, ret.paid AS return_paid, ret.price AS return_total_price, \
    COALESCE((SELECT SUM(price) FROM installments WHERE cash_transaction_id = pb.return_cash_transaction_id AND paid = true), 0)::bigint AS return_paid_cents, \
    COALESCE((SELECT SUM(price) FROM installments WHERE cash_transaction_id = pb.return_cash_transaction_id AND paid = false), 0)::bigint AS return_remaining_cents \
    FROM piggy_banks pb \
    JOIN cash_transactions src ON src.id = pb.source_cash_transaction_id \
    LEFT JOIN cash_transactions ret ON ret.id = pb.return_cash_transaction_id ";

pub async fn list_piggy_banks(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Vec<PiggyBankDetail>, DbError> {
    let sql = format!(
        "{PIGGY_BANK_SELECT} WHERE src.user_id = $1 AND src.context_id = $2 ORDER BY pb.return_date ASC, pb.id DESC"
    );
    let rows = sqlx::query_as::<_, PiggyBankRow>(&sql)
        .bind(user_id)
        .bind(context_id)
        .fetch_all(pool)
        .await?;
    let today = now_brasilia().date_naive();
    Ok(rows.into_iter().map(|r| enrich_row(r, today)).collect())
}

pub async fn find_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    piggy_bank_id: i64,
) -> Result<Option<PiggyBankDetail>, DbError> {
    let sql = format!(
        "{PIGGY_BANK_SELECT} WHERE pb.id = $1 AND src.user_id = $2 AND src.context_id = $3 LIMIT 1"
    );
    let row = sqlx::query_as::<_, PiggyBankRow>(&sql)
        .bind(piggy_bank_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(pool)
        .await?;
    let today = now_brasilia().date_naive();
    Ok(row.map(|r| enrich_row(r, today)))
}

pub async fn create_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreatePiggyBankInput,
) -> Result<Result<PiggyBankDetail, PiggyBankError>, DbError> {
    if input.return_price.as_i64() <= 0 {
        return Ok(Err(PiggyBankError::InvalidReturnPrice));
    }
    let Ok(return_price_i32) = cents_to_pg(input.return_price) else {
        return Ok(Err(PiggyBankError::InvalidReturnPrice));
    };

    let mut tx = pool.begin().await?;
    let Some(source) = sqlx::query_as::<_, SourceCashRow>(
        "SELECT id, description, date, user_bank_account_id FROM cash_transactions \
         WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
    )
    .bind(input.source_cash_transaction_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Err(PiggyBankError::SourceTransactionNotFound));
    };

    let already_linked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM piggy_banks WHERE source_cash_transaction_id = $1)",
    )
    .bind(source.id)
    .fetch_one(&mut *tx)
    .await?;
    if already_linked {
        return Ok(Err(PiggyBankError::SourceAlreadyLinked));
    }

    let (return_cash_id, effective_return_date) = match resolve_or_create_return_tx(
        &mut tx,
        user_id,
        context_id,
        &source,
        input.return_cash_transaction_id,
        input.return_date,
        return_price_i32,
    )
    .await?
    {
        Ok(val) => val,
        Err(err) => return Ok(Err(err)),
    };

    let iof_exempt = input
        .iof_exempt_on
        .unwrap_or_else(|| default_iof_exempt_on(source.date.date()));
    let return_ts = effective_return_date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| effective_return_date.and_hms_opt(0, 0, 0).unwrap_or_default());

    let pb_id: i64 = sqlx::query_scalar(
        "INSERT INTO piggy_banks \
            (source_cash_transaction_id, return_cash_transaction_id, return_date, return_price, iof_exempt_on, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NOW(), NOW()) RETURNING id",
    )
    .bind(source.id)
    .bind(return_cash_id)
    .bind(return_ts)
    .bind(return_price_i32)
    .bind(iof_exempt)
    .fetch_one(&mut *tx)
    .await?;

    let op = begin_pb_op(&mut tx, user_id, context_id, "create_piggy_bank", pb_id).await?;
    record_pb_version(
        &mut tx,
        pb_id,
        AuditEventKind::Create,
        user_id,
        context_id,
        op,
        json!({ "id": pb_id, "source_cash_transaction_id": source.id, "return_price": return_price_i32, "iof_exempt_on": iof_exempt.to_string() }),
    )
    .await?;

    if let Err(err) = sync_return_projection_tx(&mut tx, return_cash_id, op, user_id, context_id).await? {
        return Ok(Err(err));
    }
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let created = find_piggy_bank(pool, user_id, context_id, pb_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "created piggy bank not found",
        })?;
    Ok(Ok(created))
}

pub async fn update_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    piggy_bank_id: i64,
    input: UpdatePiggyBankInput,
) -> Result<Result<PiggyBankDetail, PiggyBankError>, DbError> {
    let mut tx = pool.begin().await?;
    let Some(existing) = fetch_owned_piggy_bank_tx(&mut tx, piggy_bank_id, user_id, context_id).await? else {
        return Ok(Err(PiggyBankError::NotFound));
    };

    let next_price = match input.return_price {
        Some(c) if c.as_i64() <= 0 => return Ok(Err(PiggyBankError::InvalidReturnPrice)),
        Some(c) => match cents_to_pg(c) {
            Ok(v) => v,
            Err(_) => return Ok(Err(PiggyBankError::InvalidReturnPrice)),
        },
        None => existing.return_price,
    };
    let next_date = input.return_date.unwrap_or_else(|| existing.return_date.date());
    let next_iof = match input.iof_exempt_on {
        Some(opt) => opt,
        None => existing.iof_exempt_on,
    };

    if let Some(return_id) = existing.return_cash_transaction_id
        && let Err(err) = check_update_paid_locks_tx(&mut tx, return_id, &existing, next_date, next_iof).await?
    {
        return Ok(Err(err));
    }

    let next_ts = next_date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| next_date.and_hms_opt(0, 0, 0).unwrap_or_default());

    sqlx::query(
        "UPDATE piggy_banks SET return_price = $1, return_date = $2, iof_exempt_on = $3, updated_at = NOW() WHERE id = $4",
    )
    .bind(next_price)
    .bind(next_ts)
    .bind(next_iof)
    .bind(piggy_bank_id)
    .execute(&mut *tx)
    .await?;

    let op = begin_pb_op(&mut tx, user_id, context_id, "update_piggy_bank", piggy_bank_id).await?;
    record_pb_version(
        &mut tx,
        piggy_bank_id,
        AuditEventKind::Update,
        user_id,
        context_id,
        op,
        json!({
            "id": piggy_bank_id,
            "return_price": existing.return_price,
            "return_date": existing.return_date.date().to_string(),
            "iof_exempt_on": existing.iof_exempt_on.map(|d| d.to_string()),
        }),
    )
    .await?;

    if let Some(return_id) = existing.return_cash_transaction_id
        && let Err(err) = sync_return_projection_tx(&mut tx, return_id, op, user_id, context_id).await?
    {
        return Ok(Err(err));
    }
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let updated = find_piggy_bank(pool, user_id, context_id, piggy_bank_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "updated piggy bank not found",
        })?;
    Ok(Ok(updated))
}

pub async fn delete_piggy_bank(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    piggy_bank_id: i64,
) -> Result<Result<(), PiggyBankError>, DbError> {
    let mut tx = pool.begin().await?;
    let Some(existing) = fetch_owned_piggy_bank_tx(&mut tx, piggy_bank_id, user_id, context_id).await? else {
        return Ok(Err(PiggyBankError::NotFound));
    };

    let op = begin_pb_op(&mut tx, user_id, context_id, "delete_piggy_bank", piggy_bank_id).await?;
    record_pb_version(
        &mut tx,
        piggy_bank_id,
        AuditEventKind::Destroy,
        user_id,
        context_id,
        op,
        json!({ "id": piggy_bank_id, "return_price": existing.return_price }),
    )
    .await?;

    sqlx::query("DELETE FROM piggy_banks WHERE id = $1")
        .bind(piggy_bank_id)
        .execute(&mut *tx)
        .await?;

    if let Some(return_id) = existing.return_cash_transaction_id
        && let Err(err) = cleanup_or_resync_return_tx(&mut tx, return_id, op, user_id, context_id).await?
    {
        return Ok(Err(err));
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

async fn resolve_or_create_return_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    source: &SourceCashRow,
    requested_return_id: Option<i64>,
    return_date: NaiveDate,
    return_price_i32: i32,
) -> Result<Result<(i64, NaiveDate), PiggyBankError>, DbError> {
    if let Some(rid) = requested_return_id {
        let existing_ret: Option<(NaiveDateTime, Option<String>)> = sqlx::query_as(
            "SELECT date, cash_transaction_type FROM cash_transactions \
             WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
        )
        .bind(rid)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut **tx)
        .await?;

        let Some((ret_dt, kind)) = existing_ret else {
            return Ok(Err(PiggyBankError::InvalidReturnGroup));
        };
        if kind.as_deref() != Some("PiggyBank") {
            return Ok(Err(PiggyBankError::InvalidReturnGroup));
        }

        let is_open: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM installments WHERE cash_transaction_id = $1 AND paid = false) \
             OR NOT EXISTS(SELECT 1 FROM piggy_banks WHERE return_cash_transaction_id = $1)",
        )
        .bind(rid)
        .fetch_one(&mut **tx)
        .await?;
        if !is_open {
            return Ok(Err(PiggyBankError::InvalidReturnGroup));
        }
        return Ok(Ok((rid, ret_dt.date())));
    }

    let ts = return_date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| return_date.and_hms_opt(0, 0, 0).unwrap_or_default());
    let return_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, user_bank_account_id, description, date, month, year, \
             starting_price, price, paid, imported, cash_transaction_type, cash_installments_count, \
             reference_transactable_type, reference_transactable_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, false, false, 'PiggyBank', 1, 'CashTransaction', $9, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(source.user_bank_account_id)
    .bind(format!("PIGGY BANK RETURN: {}", source.description))
    .bind(ts)
    .bind(i32::try_from(return_date.month()).unwrap_or(1))
    .bind(return_date.year())
    .bind(return_price_i32)
    .bind(source.id)
    .fetch_one(&mut **tx)
    .await?;

    let cat_id = ensure_pb_return_category_tx(tx, user_id).await?;
    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(cat_id)
    .bind(return_id)
    .execute(&mut **tx)
    .await?;

    Ok(Ok((return_id, return_date)))
}

async fn ensure_pb_return_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
) -> Result<i64, DbError> {
    if let Some(cid) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = 'PIGGY BANK RETURN' LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(cid);
    }

    sqlx::query_scalar(
        "INSERT INTO categories \
            (user_id, category_name, built_in, active, colour, text_colour_mode, created_at, updated_at) \
         VALUES ($1, 'PIGGY BANK RETURN', true, true, '#0ea5e9', 'automatic', NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::from)
}

pub(crate) async fn sync_return_projection_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    op_id: Uuid,
    owner_id: i64,
    context_id: i64,
) -> Result<Result<(), PiggyBankError>, DbError> {
    let links = sqlx::query_as::<_, ReturnGroupLinkRow>(
        "SELECT return_date, return_price FROM piggy_banks WHERE return_cash_transaction_id = $1 ORDER BY id ASC",
    )
    .bind(return_id)
    .fetch_all(&mut **tx)
    .await?;
    let linked_principal: i64 = links.iter().map(|l| i64::from(l.return_price)).sum();
    let valuation_delta: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(price), 0)::bigint FROM investments WHERE piggy_bank_return_cash_transaction_id = $1",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;
    let paid_price: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(price), 0)::bigint FROM installments WHERE cash_transaction_id = $1 AND paid = true",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;

    let grouped_price = linked_principal + valuation_delta;
    let remaining_price = grouped_price - paid_price;
    if grouped_price <= 0 || remaining_price < 0 {
        return Ok(Err(PiggyBankError::InsufficientForPaidHistory));
    }
    let Ok(grouped_i32) = i32::try_from(grouped_price) else {
        return Ok(Err(PiggyBankError::InvalidReturnPrice));
    };
    let Ok(remaining_i32) = i32::try_from(remaining_price) else {
        return Ok(Err(PiggyBankError::InvalidReturnPrice));
    };

    let cur_dt: NaiveDateTime = sqlx::query_scalar("SELECT date FROM cash_transactions WHERE id = $1")
        .bind(return_id)
        .fetch_one(&mut **tx)
        .await?;
    let target_dt = if links.len() == 1 { links[0].return_date } else { cur_dt };
    let target_paid = remaining_i32 == 0;

    sqlx::query(
        "UPDATE cash_transactions SET date = $1, month = $2, year = $3, price = $4, starting_price = $4, \
         paid = $5, updated_at = NOW() WHERE id = $6",
    )
    .bind(target_dt)
    .bind(i32::try_from(target_dt.month()).unwrap_or(1))
    .bind(target_dt.year())
    .bind(grouped_i32)
    .bind(target_paid)
    .bind(return_id)
    .execute(&mut **tx)
    .await?;

    sync_grouped_unpaid_installments_tx(tx, return_id, target_dt, remaining_i32).await?;

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "CashTransaction".to_owned(),
            item_subtype: Some("PiggyBank".to_owned()),
            item_id: return_id,
            event: AuditEventKind::Update,
            whodunnit: Some(owner_id.to_string()),
            object: Some(json!({ "id": return_id, "price": grouped_i32, "paid": target_paid })),
            object_changes: None,
            operation_id: op_id,
            owner_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::PiggyBankSync,
            metadata: json!({}),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    Ok(Ok(()))
}

async fn sync_grouped_unpaid_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    target_dt: NaiveDateTime,
    remaining_i32: i32,
) -> Result<(), DbError> {
    let unpaid_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM installments WHERE installment_type = 'CashInstallment' \
         AND cash_transaction_id = $1 AND paid = false ORDER BY number ASC, id ASC",
    )
    .bind(return_id)
    .fetch_all(&mut **tx)
    .await?;

    if remaining_i32 == 0 {
        if !unpaid_ids.is_empty() {
            sqlx::query("DELETE FROM installments WHERE id = ANY($1)")
                .bind(&unpaid_ids)
                .execute(&mut **tx)
                .await?;
        }
        return Ok(());
    }

    if let Some(&first_id) = unpaid_ids.first() {
        sqlx::query(
            "UPDATE installments SET date = $1, month = $2, year = $3, price = $4, starting_price = $4, \
             updated_at = NOW() WHERE id = $5",
        )
        .bind(target_dt)
        .bind(i32::try_from(target_dt.month()).unwrap_or(1))
        .bind(target_dt.year())
        .bind(remaining_i32)
        .bind(first_id)
        .execute(&mut **tx)
        .await?;
        if unpaid_ids.len() > 1 {
            sqlx::query("DELETE FROM installments WHERE id = ANY($1)")
                .bind(&unpaid_ids[1..])
                .execute(&mut **tx)
                .await?;
        }
    } else {
        let next_num: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(number), 0) + 1 FROM installments WHERE cash_transaction_id = $1",
        )
        .bind(return_id)
        .fetch_one(&mut **tx)
        .await?;
        sqlx::query(
            "INSERT INTO installments \
                (installment_type, cash_transaction_id, number, date, month, year, starting_price, price, paid, cash_installments_count, created_at, updated_at) \
             VALUES ('CashInstallment', $1, $2, $3, $4, $5, $6, $6, false, $2, NOW(), NOW())",
        )
        .bind(return_id)
        .bind(next_num)
        .bind(target_dt)
        .bind(i32::try_from(target_dt.month()).unwrap_or(1))
        .bind(target_dt.year())
        .bind(remaining_i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn cleanup_or_resync_return_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    op_id: Uuid,
    owner_id: i64,
    context_id: i64,
) -> Result<Result<(), PiggyBankError>, DbError> {
    let remaining_links: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM piggy_banks WHERE return_cash_transaction_id = $1",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;

    if remaining_links > 0 {
        return sync_return_projection_tx(tx, return_id, op_id, owner_id, context_id).await;
    }

    let has_investments: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM investments WHERE piggy_bank_return_cash_transaction_id = $1)",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;
    if has_investments || cash_transaction_has_paid_history_tx(tx, return_id).await? {
        return Ok(Err(PiggyBankError::PaidHistoryLocked));
    }

    sqlx::query("DELETE FROM installments WHERE cash_transaction_id = $1")
        .bind(return_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1")
        .bind(return_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM cash_transactions WHERE id = $1")
        .bind(return_id)
        .execute(&mut **tx)
        .await?;

    Ok(Ok(()))
}

async fn check_update_paid_locks_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    existing: &PiggyBankRow,
    next_date: NaiveDate,
    next_iof: Option<NaiveDate>,
) -> Result<Result<(), PiggyBankError>, DbError> {
    if !cash_transaction_has_paid_history_tx(tx, return_id).await? {
        return Ok(Ok(()));
    }
    if next_iof != existing.iof_exempt_on {
        return Ok(Err(PiggyBankError::PaidHistoryLocked));
    }
    let has_unpaid: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM installments WHERE cash_transaction_id = $1 AND paid = false)",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;
    if !has_unpaid && next_date != existing.return_date.date() {
        return Ok(Err(PiggyBankError::PaidHistoryLocked));
    }
    Ok(Ok(()))
}

async fn fetch_owned_piggy_bank_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    piggy_bank_id: i64,
    user_id: i64,
    context_id: i64,
) -> Result<Option<PiggyBankRow>, DbError> {
    let sql = format!(
        "{PIGGY_BANK_SELECT} WHERE pb.id = $1 AND src.user_id = $2 AND src.context_id = $3 LIMIT 1"
    );
    sqlx::query_as::<_, PiggyBankRow>(&sql)
        .bind(piggy_bank_id)
        .bind(user_id)
        .bind(context_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(DbError::from)
}

async fn begin_pb_op(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: i64,
    context_id: i64,
    action: &str,
    pb_id: i64,
) -> Result<Uuid, DbError> {
    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(actor_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({ "action": action, "piggy_bank_id": pb_id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;
    Ok(op.id)
}

async fn record_pb_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_id: i64,
    event: AuditEventKind,
    owner_id: i64,
    context_id: i64,
    operation_id: Uuid,
    object: Value,
) -> Result<(), DbError> {
    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: "PiggyBank".to_owned(),
            item_subtype: None,
            item_id,
            event,
            whodunnit: Some(owner_id.to_string()),
            object: Some(object),
            object_changes: None,
            operation_id,
            owner_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await?
    .map(|_| ())
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })
}
