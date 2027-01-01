use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};
pub use finance_domain::ReferenceMergeMode;
use finance_domain::{
    APP_TIMEZONE, AuditSource, CardKind, MutationSource, add_months_clamped,
    brasilia_naive_to_utc_naive,
};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, GraphSnapshotItem, RecordAuditVersionInput, begin_audit_operation_tx,
    build_graph_diff_versions, record_audit_version_tx, record_graph_diff_audit_tx,
    snapshot_cash_tx_graph_tx, snapshot_row_tx,
};
use crate::repos::card_transactions::{
    create_projection_cash_tx, refresh_projection_cash_transaction_tx,
};
use crate::repos::cards_and_banks::{ReferenceRecord, UserCardRecord, find_owned_user_card};
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::repos::exchanges::{
    find_or_create_card_bound_exchange_cash_tx, resync_card_bound_exchange_projection_tx,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceMergeError {
    UserCardNotFound,
    NotCreditCard,
    InvalidMonthYear,
    NotAdjacent,
    NotForwardAdjacent,
    MissingRoot,
    EmptyShift,
    PaidInstallmentsLocked,
    PaidInvoicesLocked,
    DuplicateInvoices,
}

#[derive(Debug, Clone)]
pub struct ReferenceMergeInput {
    pub source_month: i32,
    pub source_year: i32,
    pub target_month: i32,
    pub target_year: i32,
    pub mode: ReferenceMergeMode,
}

#[derive(Debug, Clone)]
pub struct ReferenceMergeOutcome {
    pub mode: ReferenceMergeMode,
    pub moved_installments_count: usize,
    pub target_reference: ReferenceRecord,
}

#[derive(Debug, Clone)]
pub struct UpdateReferenceInput {
    pub reference_date: Option<NaiveDate>,
    pub reference_closing_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, FromRow)]
struct InvoiceRow {
    id: i64,
    month: i32,
    year: i32,
    paid: Option<bool>,
    has_paid_cash_installments: bool,
}

#[derive(Debug, Clone, FromRow)]
struct CardInstShiftRow {
    id: i64,
    card_transaction_id: i64,
    cash_transaction_id: Option<i64>,
    month: i32,
    year: i32,
    paid: Option<bool>,
}

#[must_use]
pub fn first_of_month(year: i32, month: i32) -> Option<NaiveDate> {
    let m_u32 = u32::try_from(month).ok()?;
    if !(1..=12).contains(&m_u32) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, m_u32, 1)
}

#[must_use]
pub fn are_months_adjacent(source: NaiveDate, target: NaiveDate) -> bool {
    add_months_clamped(source, 1, 1) == Some(target)
        || add_months_clamped(target, 1, 1) == Some(source)
}

#[must_use]
pub fn is_forward_adjacent(source: NaiveDate, target: NaiveDate) -> bool {
    add_months_clamped(source, 1, 1) == Some(target)
}

#[allow(clippy::too_many_lines)]
pub async fn update_reference_dates(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    reference_id: i64,
    input: UpdateReferenceInput,
) -> Result<Option<Result<ReferenceRecord, ReferenceMergeError>>, DbError> {
    let Some(card) = find_owned_user_card(pool, user_id, user_card_id).await? else {
        return Ok(None);
    };
    if CardKind::parse(&card.card_kind) != Some(CardKind::Credit) {
        return Ok(Some(Err(ReferenceMergeError::NotCreditCard)));
    }

    let existing = sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE id = $1 AND user_card_id = $2 AND context_id = $3 LIMIT 1"#,
    )
    .bind(reference_id)
    .bind(user_card_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let Some(existing) = existing else {
        return Ok(None);
    };

    let next_ref_date = input.reference_date.unwrap_or(existing.reference_date);
    let next_closing_date = input
        .reference_closing_date
        .unwrap_or(existing.reference_closing_date);

    let mut tx = pool.begin().await?;

    let unpaid_invoice_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND user_card_id = $3 \
           AND cash_transaction_type = 'CardInstallment' AND month = $4 AND year = $5 \
           AND COALESCE(paid, false) = false",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_card_id)
    .bind(existing.month)
    .bind(existing.year)
    .fetch_all(&mut *tx)
    .await?;

    let unpaid_ex_insts: Vec<(i64, i64, i32)> = sqlx::query_as(
        "SELECT i.id, ct.id, COALESCE(ct.cash_installments_count, 1) \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         JOIN category_transactions cat_t \
           ON cat_t.transactable_type = 'CashTransaction' AND cat_t.transactable_id = ct.id \
         JOIN categories c ON c.id = cat_t.category_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.user_id = $1 AND ct.context_id = $2 AND ct.user_card_id = $3 \
           AND i.month = $4 AND i.year = $5 \
           AND c.built_in = true AND UPPER(c.category_name) = 'EXCHANGE RETURN' \
           AND COALESCE(i.paid, false) = false",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_card_id)
    .bind(existing.month)
    .bind(existing.year)
    .fetch_all(&mut *tx)
    .await?;

    let mut touched_cash_ids: BTreeSet<i64> = unpaid_invoice_ids.iter().copied().collect();
    for &(_, cash_id, _) in &unpaid_ex_insts {
        touched_cash_ids.insert(cash_id);
    }

    let mut before_graph = Vec::new();
    if let Some(r) = snapshot_row_tx(&mut tx, "Reference", reference_id).await? {
        before_graph.push(r);
    }
    before_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);

    let updated = sqlx::query_as::<_, ReferenceRecord>(
        r#"UPDATE "references"
           SET reference_date = $1, reference_closing_date = $2, updated_at = NOW()
           WHERE id = $3
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(next_ref_date)
    .bind(next_closing_date)
    .bind(reference_id)
    .fetch_one(&mut *tx)
    .await?;

    let due_ts = brasilia_naive_to_utc_naive(
        next_ref_date
            .and_hms_opt(23, 59, 59)
            .unwrap_or_else(|| next_ref_date.and_hms_opt(12, 0, 0).unwrap_or_default()),
    );

    for invoice_id in unpaid_invoice_ids {
        sqlx::query("UPDATE cash_transactions SET date = $1, updated_at = NOW() WHERE id = $2")
            .bind(due_ts)
            .bind(invoice_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "UPDATE installments SET date = $1, updated_at = NOW() \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
        )
        .bind(due_ts)
        .bind(invoice_id)
        .execute(&mut *tx)
        .await?;
    }

    for (inst_id, cash_id, inst_count) in unpaid_ex_insts {
        sqlx::query("UPDATE installments SET date = $1, updated_at = NOW() WHERE id = $2")
            .bind(due_ts)
            .bind(inst_id)
            .execute(&mut *tx)
            .await?;
        if inst_count == 1 {
            sqlx::query("UPDATE cash_transactions SET date = $1, updated_at = NOW() WHERE id = $2")
                .bind(due_ts)
                .bind(cash_id)
                .execute(&mut *tx)
                .await?;
        }
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    let mut after_graph = Vec::new();
    if let Some(r) = snapshot_row_tx(&mut tx, "Reference", updated.id).await? {
        after_graph.push(r);
    }
    after_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "update_reference",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(updated)))
}

pub async fn merge_user_card_references(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    input: ReferenceMergeInput,
) -> Result<Result<ReferenceMergeOutcome, ReferenceMergeError>, DbError> {
    let Some(card) = find_owned_user_card(pool, user_id, user_card_id).await? else {
        return Ok(Err(ReferenceMergeError::UserCardNotFound));
    };
    if CardKind::parse(&card.card_kind) != Some(CardKind::Credit) {
        return Ok(Err(ReferenceMergeError::NotCreditCard));
    }

    let Some(source_month_date) = first_of_month(input.source_year, input.source_month) else {
        return Ok(Err(ReferenceMergeError::InvalidMonthYear));
    };
    let Some(target_month_date) = first_of_month(input.target_year, input.target_month) else {
        return Ok(Err(ReferenceMergeError::InvalidMonthYear));
    };

    match input.mode {
        ReferenceMergeMode::CombineIntoTarget => {
            if !are_months_adjacent(source_month_date, target_month_date) {
                return Ok(Err(ReferenceMergeError::NotAdjacent));
            }
            apply_combine_into_target(pool, &card, context_id, source_month_date, target_month_date)
                .await
        }
        ReferenceMergeMode::ReallocateInstallments => {
            if !is_forward_adjacent(source_month_date, target_month_date) {
                return Ok(Err(ReferenceMergeError::NotForwardAdjacent));
            }
            apply_reallocate_installments(
                pool,
                &card,
                context_id,
                source_month_date,
                target_month_date,
            )
            .await
        }
    }
}

#[allow(clippy::too_many_lines)]
async fn apply_combine_into_target(
    pool: &PgPool,
    card: &UserCardRecord,
    context_id: i64,
    source_month_date: NaiveDate,
    target_month_date: NaiveDate,
) -> Result<Result<ReferenceMergeOutcome, ReferenceMergeError>, DbError> {
    let mut tx = pool.begin().await?;

    let refs = load_references_tx(&mut tx, card.id, context_id).await?;
    let Some(source_ref) = find_ref_for_month(&refs, source_month_date) else {
        return Ok(Err(ReferenceMergeError::MissingRoot));
    };
    let Some(target_ref) = find_ref_for_month(&refs, target_month_date) else {
        return Ok(Err(ReferenceMergeError::MissingRoot));
    };

    let invoices = load_invoices_tx(&mut tx, card.user_id, card.id, context_id).await?;
    let Some(source_inv) = sole_unpaid_invoice_for(&invoices, source_month_date) else {
        return Ok(Err(ReferenceMergeError::MissingRoot));
    };
    let Some(target_inv) = sole_unpaid_invoice_for(&invoices, target_month_date) else {
        return Ok(Err(ReferenceMergeError::MissingRoot));
    };

    let source_exchanges = load_card_bound_exchanges_from_tx(&mut tx, card.id, context_id, source_month_date)
        .await?
        .into_iter()
        .filter(|e| {
            e.year == source_month_date.year()
                && e.month == i32::try_from(source_month_date.month()).unwrap_or(1)
        })
        .collect::<Vec<_>>();
    if source_exchanges
        .iter()
        .any(|e| e.cash_transaction_paid.unwrap_or(false))
    {
        return Ok(Err(ReferenceMergeError::PaidInvoicesLocked));
    }

    let inst_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM installments \
         WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $1",
    )
    .bind(source_inv.id)
    .fetch_all(&mut *tx)
    .await?;

    let moved_count = inst_ids.len();

    let affected_card_tx_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT card_transaction_id FROM installments \
         WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $1 \
           AND card_transaction_id IS NOT NULL",
    )
    .bind(source_inv.id)
    .fetch_all(&mut *tx)
    .await?;

    let target_month = i32::try_from(target_month_date.month()).unwrap_or(1);
    let target_year = target_month_date.year();

    let mut touched_cash_ids: BTreeSet<i64> = [source_inv.id, target_inv.id].into_iter().collect();
    for ex in &source_exchanges {
        if let Some(cid) = ex.cash_transaction_id {
            touched_cash_ids.insert(cid);
        }
    }
    let dest_existing_ex_cash =
        load_card_bound_exchange_cash_ids_for_month_tx(&mut tx, card.id, context_id, target_month, target_year)
            .await?;
    touched_cash_ids.extend(dest_existing_ex_cash);

    let touched_ex_ids: Vec<i64> = source_exchanges.iter().map(|e| e.id).collect();
    let mut before_graph = Vec::new();
    for rid in [source_ref.id, target_ref.id] {
        if let Some(s) = snapshot_row_tx(&mut tx, "Reference", rid).await? {
            before_graph.push(s);
        }
    }
    before_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);
    before_graph.extend(snapshot_ids_tx(&mut tx, "Installment", &inst_ids).await?);
    before_graph.extend(snapshot_ids_tx(&mut tx, "Exchange", &touched_ex_ids).await?);

    sqlx::query(
        "UPDATE installments \
         SET month = $1, year = $2, cash_transaction_id = $3, updated_at = NOW() \
         WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $4",
    )
    .bind(target_month)
    .bind(target_year)
    .bind(target_inv.id)
    .bind(source_inv.id)
    .execute(&mut *tx)
    .await?;

    refresh_projection_cash_transaction_tx(&mut tx, card, target_inv.id).await?;
    delete_projection_invoice_tx(&mut tx, source_inv.id).await?;

    shift_card_bound_exchanges_tx(
        &mut tx,
        card,
        context_id,
        &target_ref,
        &source_exchanges,
        &mut touched_cash_ids,
    )
    .await?;

    let updated_target_ref = sqlx::query_as::<_, ReferenceRecord>(
        r#"UPDATE "references"
           SET reference_closing_date = $1, updated_at = NOW()
           WHERE id = $2
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(source_ref.reference_closing_date)
    .bind(target_ref.id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(r#"DELETE FROM "references" WHERE id = $1"#)
        .bind(source_ref.id)
        .execute(&mut *tx)
        .await?;

    sync_card_tx_headers_tx(&mut tx, &affected_card_tx_ids).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;

    let mut after_graph = Vec::new();
    if let Some(s) = snapshot_row_tx(&mut tx, "Reference", target_ref.id).await? {
        after_graph.push(s);
    }
    after_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);
    after_graph.extend(snapshot_ids_tx(&mut tx, "Installment", &inst_ids).await?);
    after_graph.extend(snapshot_ids_tx(&mut tx, "Exchange", &touched_ex_ids).await?);

    let earliest = source_month_date.min(target_month_date);
    let latest = source_month_date.max(target_month_date);
    let meta = json!({
        "reference_merge_mode": "combine_into_target",
        "user_card_id": card.id,
        "context_id": context_id,
        "source_reference": source_month_date.to_string(),
        "target_reference": target_month_date.to_string(),
        "earliest_affected_reference": earliest.to_string(),
        "latest_affected_reference": latest.to_string(),
        "tail_reference": latest.to_string(),
    });
    record_reference_merge_audit_tx(&mut tx, card.user_id, context_id, meta, &before_graph, &after_graph).await?;
    tx.commit().await?;

    Ok(Ok(ReferenceMergeOutcome {
        mode: ReferenceMergeMode::CombineIntoTarget,
        moved_installments_count: moved_count,
        target_reference: updated_target_ref,
    }))
}

#[allow(clippy::too_many_lines)]
async fn apply_reallocate_installments(
    pool: &PgPool,
    card: &UserCardRecord,
    context_id: i64,
    source_month_date: NaiveDate,
    target_month_date: NaiveDate,
) -> Result<Result<ReferenceMergeOutcome, ReferenceMergeError>, DbError> {
    let mut tx = pool.begin().await?;

    let refs = load_references_tx(&mut tx, card.id, context_id).await?;
    let invoices = load_invoices_tx(&mut tx, card.user_id, card.id, context_id).await?;
    let installments = load_installments_from_tx(&mut tx, card.id, context_id, source_month_date).await?;
    let exchanges = load_card_bound_exchanges_from_tx(&mut tx, card.id, context_id, source_month_date).await?;

    if let Err(err) = validate_reallocation_plan(
        &refs,
        &invoices,
        &installments,
        source_month_date,
        target_month_date,
    ) {
        return Ok(Err(err));
    }
    if exchanges
        .iter()
        .any(|e| e.cash_transaction_paid.unwrap_or(false))
    {
        return Ok(Err(ReferenceMergeError::PaidInvoicesLocked));
    }

    let source_ref = find_ref_for_month(&refs, source_month_date).expect("validated root");
    let target_ref = find_ref_for_month(&refs, target_month_date).expect("validated root");

    let mut inst_buckets: BTreeMap<NaiveDate, Vec<CardInstShiftRow>> = BTreeMap::new();
    for inst in &installments {
        if let Some(d) = first_of_month(inst.year, inst.month) {
            inst_buckets.entry(d).or_default().push(inst.clone());
        }
    }
    let mut ex_buckets: BTreeMap<NaiveDate, Vec<CardBoundExchangeShiftRow>> = BTreeMap::new();
    for ex in &exchanges {
        if let Some(d) = first_of_month(ex.year, ex.month) {
            ex_buckets.entry(d).or_default().push(ex.clone());
        }
    }

    let latest_occupied = inst_buckets
        .keys()
        .chain(ex_buckets.keys())
        .max()
        .copied()
        .unwrap_or(source_month_date);
    let mut bucket_dates = Vec::new();
    let mut cursor = source_month_date;
    while cursor <= latest_occupied {
        bucket_dates.push(cursor);
        let Some(next) = add_months_clamped(cursor, 1, 1) else {
            break;
        };
        cursor = next;
    }

    let mut touched_cash_ids: BTreeSet<i64> = invoices
        .iter()
        .filter(|inv| {
            first_of_month(inv.year, inv.month).is_some_and(|d| d >= source_month_date)
        })
        .map(|inv| inv.id)
        .collect();
    for ex in &exchanges {
        if let Some(cid) = ex.cash_transaction_id {
            touched_cash_ids.insert(cid);
        }
    }
    let before_ref_ids: Vec<i64> = refs.iter().map(|r| r.id).collect();
    let moved_inst_ids: Vec<i64> = installments.iter().map(|i| i.id).collect();
    let moved_ex_ids: Vec<i64> = exchanges.iter().map(|e| e.id).collect();

    let mut before_graph = Vec::new();
    before_graph.extend(snapshot_ids_tx(&mut tx, "Reference", &before_ref_ids).await?);
    before_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);
    before_graph.extend(snapshot_ids_tx(&mut tx, "Installment", &moved_inst_ids).await?);
    before_graph.extend(snapshot_ids_tx(&mut tx, "Exchange", &moved_ex_ids).await?);

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let mut touched_card_tx_ids = BTreeSet::new();
    let mut moved_count = 0_usize;

    for bucket_date in bucket_dates.into_iter().rev() {
        let Some(dest_date) = add_months_clamped(bucket_date, 1, 1) else {
            continue;
        };
        if let Some(rows) = inst_buckets.get(&bucket_date)
            && !rows.is_empty()
        {
            moved_count += shift_bucket_installments_tx(
                &mut tx,
                card,
                context_id,
                dest_date,
                rows,
                today,
                &mut touched_card_tx_ids,
                &mut touched_cash_ids,
            )
            .await?;
        }
        if let Some(ex_rows) = ex_buckets.get(&bucket_date)
            && !ex_rows.is_empty()
        {
            let dest_ref = ensure_reference_for_month_tx(&mut tx, card, context_id, dest_date).await?;
            shift_card_bound_exchanges_tx(
                &mut tx,
                card,
                context_id,
                &dest_ref,
                ex_rows,
                &mut touched_cash_ids,
            )
            .await?;
        }
    }

    let updated_target_ref = sqlx::query_as::<_, ReferenceRecord>(
        r#"UPDATE "references"
           SET reference_closing_date = $1, updated_at = NOW()
           WHERE id = $2
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(source_ref.reference_closing_date)
    .bind(target_ref.id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(r#"DELETE FROM "references" WHERE id = $1"#)
        .bind(source_ref.id)
        .execute(&mut *tx)
        .await?;

    let card_tx_vec: Vec<i64> = touched_card_tx_ids.into_iter().collect();
    sync_card_tx_headers_tx(&mut tx, &card_tx_vec).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;

    let after_refs = load_references_tx(&mut tx, card.id, context_id).await?;
    let after_ref_ids: Vec<i64> = after_refs.iter().map(|r| r.id).collect();
    let mut after_graph = Vec::new();
    after_graph.extend(snapshot_ids_tx(&mut tx, "Reference", &after_ref_ids).await?);
    after_graph.extend(snapshot_cash_ids_tx(&mut tx, &touched_cash_ids).await?);
    after_graph.extend(snapshot_ids_tx(&mut tx, "Installment", &moved_inst_ids).await?);
    after_graph.extend(snapshot_ids_tx(&mut tx, "Exchange", &moved_ex_ids).await?);

    let tail_date = add_months_clamped(latest_occupied, 1, 1).unwrap_or(latest_occupied);
    let meta = json!({
        "reference_merge_mode": "reallocate_installments",
        "user_card_id": card.id,
        "context_id": context_id,
        "source_reference": source_month_date.to_string(),
        "target_reference": target_month_date.to_string(),
        "earliest_affected_reference": source_month_date.to_string(),
        "latest_affected_reference": latest_occupied.to_string(),
        "tail_reference": tail_date.to_string(),
    });
    record_reference_merge_audit_tx(&mut tx, card.user_id, context_id, meta, &before_graph, &after_graph).await?;
    tx.commit().await?;

    Ok(Ok(ReferenceMergeOutcome {
        mode: ReferenceMergeMode::ReallocateInstallments,
        moved_installments_count: moved_count,
        target_reference: updated_target_ref,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn shift_bucket_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    dest_date: NaiveDate,
    rows: &[CardInstShiftRow],
    today: NaiveDate,
    touched_card_tx_ids: &mut BTreeSet<i64>,
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<usize, DbError> {
    let dest_month = i32::try_from(dest_date.month()).unwrap_or(1);
    let dest_year = dest_date.year();
    let dest_ref = ensure_reference_for_month_tx(tx, card, context_id, dest_date).await?;
    let dest_invoice_id = find_or_create_dest_invoice_tx(
        tx,
        card,
        context_id,
        dest_month,
        dest_year,
        dest_ref.reference_date,
        today,
    )
    .await?;
    touched_cash_ids.insert(dest_invoice_id);

    let source_inv_ids: BTreeSet<i64> = rows.iter().filter_map(|r| r.cash_transaction_id).collect();
    touched_cash_ids.extend(&source_inv_ids);
    for row in rows {
        touched_card_tx_ids.insert(row.card_transaction_id);
        sqlx::query(
            "UPDATE installments SET month = $1, year = $2, cash_transaction_id = $3, updated_at = NOW() WHERE id = $4",
        )
        .bind(dest_month)
        .bind(dest_year)
        .bind(dest_invoice_id)
        .bind(row.id)
        .execute(&mut **tx)
        .await?;
    }

    refresh_projection_cash_transaction_tx(tx, card, dest_invoice_id).await?;
    for old_inv_id in source_inv_ids {
        if old_inv_id != dest_invoice_id {
            refresh_projection_cash_transaction_tx(tx, card, old_inv_id).await?;
        }
    }

    Ok(rows.len())
}

#[derive(Debug, Clone, FromRow)]
struct CardBoundExchangeShiftRow {
    id: i64,
    cash_transaction_id: Option<i64>,
    cash_transaction_paid: Option<bool>,
    entity_id: i64,
    entity_name: String,
    month: i32,
    year: i32,
}

async fn load_card_bound_exchanges_from_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
    source_month_date: NaiveDate,
) -> Result<Vec<CardBoundExchangeShiftRow>, DbError> {
    let m = i32::try_from(source_month_date.month()).unwrap_or(1);
    let y = source_month_date.year();
    sqlx::query_as::<_, CardBoundExchangeShiftRow>(
        "SELECT e.id, e.cash_transaction_id, \
                CASE WHEN e.cash_transaction_id IS NULL THEN false \
                     ELSE (COALESCE(p.paid, false) OR EXISTS( \
                         SELECT 1 FROM installments i \
                         WHERE i.installment_type = 'CashInstallment' \
                           AND i.cash_transaction_id = p.id AND COALESCE(i.paid, false) = true \
                     )) END AS cash_transaction_paid, \
                et.entity_id, ent.entity_name, e.month, e.year \
         FROM exchanges e \
         JOIN entity_transactions et ON et.id = e.entity_transaction_id \
         JOIN entities ent ON ent.id = et.entity_id \
         LEFT JOIN line_items li \
           ON et.transactable_type = 'LineItem' AND li.id = et.transactable_id \
         JOIN card_transactions ct \
           ON (et.transactable_type = 'CardTransaction' AND et.transactable_id = ct.id) \
           OR (li.transactable_type = 'CardTransaction' AND li.transactable_id = ct.id) \
         LEFT JOIN cash_transactions p ON p.id = e.cash_transaction_id \
         WHERE e.bound_type = 'card_bound' \
           AND ct.user_card_id = $1 AND ct.context_id = $2 \
           AND (e.year > $3 OR (e.year = $3 AND e.month >= $4)) \
         ORDER BY e.year ASC, e.month ASC, e.id ASC",
    )
    .bind(user_card_id)
    .bind(context_id)
    .bind(y)
    .bind(m)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn load_card_bound_exchange_cash_ids_for_month_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
    month: i32,
    year: i32,
) -> Result<Vec<i64>, DbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT e.cash_transaction_id \
         FROM exchanges e \
         JOIN entity_transactions et ON et.id = e.entity_transaction_id \
         LEFT JOIN line_items li \
           ON et.transactable_type = 'LineItem' AND li.id = et.transactable_id \
         JOIN card_transactions ct \
           ON (et.transactable_type = 'CardTransaction' AND et.transactable_id = ct.id) \
           OR (li.transactable_type = 'CardTransaction' AND li.transactable_id = ct.id) \
         WHERE e.bound_type = 'card_bound' AND e.cash_transaction_id IS NOT NULL \
           AND ct.user_card_id = $1 AND ct.context_id = $2 \
           AND e.year = $3 AND e.month = $4",
    )
    .bind(user_card_id)
    .bind(context_id)
    .bind(year)
    .bind(month)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn shift_card_bound_exchanges_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    dest_ref: &ReferenceRecord,
    exchanges: &[CardBoundExchangeShiftRow],
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<(), DbError> {
    if exchanges.is_empty() {
        return Ok(());
    }
    let dest_due_ts = brasilia_naive_to_utc_naive(
        dest_ref
            .reference_date
            .and_hms_opt(23, 59, 59)
            .unwrap_or_else(|| dest_ref.reference_date.and_hms_opt(12, 0, 0).unwrap_or_default()),
    );
    let mut groups: BTreeMap<i64, (String, Vec<&CardBoundExchangeShiftRow>)> = BTreeMap::new();
    for ex in exchanges {
        groups
            .entry(ex.entity_id)
            .or_insert_with(|| (ex.entity_name.clone(), Vec::new()))
            .1
            .push(ex);
    }

    for (entity_id, (entity_name, rows)) in groups {
        let dest_cash_id = find_or_create_card_bound_exchange_cash_tx(
            tx,
            card.user_id,
            context_id,
            card.id,
            &card.user_card_name,
            entity_id,
            &entity_name,
            dest_ref.reference_date,
            dest_ref.month,
            dest_ref.year,
        )
        .await?;
        touched_cash_ids.insert(dest_cash_id);

        let mut old_cash_ids = BTreeSet::new();
        for row in rows {
            if let Some(old_cid) = row.cash_transaction_id {
                touched_cash_ids.insert(old_cid);
                old_cash_ids.insert(old_cid);
            }
            sqlx::query(
                "UPDATE exchanges \
                 SET month = $1, year = $2, date = $3, cash_transaction_id = $4, updated_at = NOW() \
                 WHERE id = $5",
            )
            .bind(dest_ref.month)
            .bind(dest_ref.year)
            .bind(dest_due_ts)
            .bind(dest_cash_id)
            .bind(row.id)
            .execute(&mut **tx)
            .await?;
        }

        resync_card_bound_exchange_projection_tx(tx, dest_cash_id, &card.user_card_name, &entity_name)
            .await?;
        for old_cid in old_cash_ids {
            if old_cid != dest_cash_id {
                resync_card_bound_exchange_projection_tx(tx, old_cid, &card.user_card_name, &entity_name)
                    .await?;
            }
        }
    }

    Ok(())
}

async fn snapshot_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_type: &str,
    ids: &[i64],
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    for &id in ids {
        if let Some(s) = snapshot_row_tx(tx, item_type, id).await? {
            items.push(s);
        }
    }
    Ok(items)
}

async fn snapshot_cash_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_ids: &BTreeSet<i64>,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    for &cid in cash_ids {
        items.extend(snapshot_cash_tx_graph_tx(tx, cid).await?);
    }
    Ok(items)
}

async fn record_reference_merge_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    metadata: Value,
    before: &[GraphSnapshotItem],
    after: &[GraphSnapshotItem],
) -> Result<(), DbError> {
    let versions = build_graph_diff_versions(before, after);
    if versions.is_empty() {
        return Ok(());
    }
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
            metadata: metadata.clone(),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    for v in versions {
        record_audit_version_tx(
            tx,
            RecordAuditVersionInput {
                item_type: v.item_type,
                item_subtype: v.item_subtype,
                item_id: v.item_id,
                event: v.event,
                whodunnit: Some(user_id.to_string()),
                object: v.object,
                object_changes: v.object_changes,
                operation_id: op.id,
                owner_id: user_id,
                context_id: Some(context_id),
                mutation_source: MutationSource::Api,
                metadata: metadata.clone(),
            },
        )
        .await?
        .map_err(|_| DbError::InvalidPoolSetting {
            detail: "audit snapshot overflow",
        })?;
    }
    Ok(())
}

fn validate_reallocation_plan(
    refs: &[ReferenceRecord],
    invoices: &[InvoiceRow],
    installments: &[CardInstShiftRow],
    source_month_date: NaiveDate,
    target_month_date: NaiveDate,
) -> Result<(), ReferenceMergeError> {
    if find_ref_for_month(refs, source_month_date).is_none()
        || find_ref_for_month(refs, target_month_date).is_none()
    {
        return Err(ReferenceMergeError::MissingRoot);
    }

    let source_invoices: Vec<&InvoiceRow> = invoices
        .iter()
        .filter(|i| i.year == source_month_date.year() && i.month == i32::try_from(source_month_date.month()).unwrap_or(1))
        .collect();
    let target_invoices: Vec<&InvoiceRow> = invoices
        .iter()
        .filter(|i| i.year == target_month_date.year() && i.month == i32::try_from(target_month_date.month()).unwrap_or(1))
        .collect();

    if source_invoices.len() != 1 || target_invoices.len() != 1 {
        return Err(ReferenceMergeError::MissingRoot);
    }

    if installments.is_empty() {
        return Err(ReferenceMergeError::EmptyShift);
    }

    if installments.iter().any(|i| i.paid.unwrap_or(false)) {
        return Err(ReferenceMergeError::PaidInstallmentsLocked);
    }

    let mut affected_dates = BTreeSet::new();
    let max_date = installments
        .iter()
        .filter_map(|i| first_of_month(i.year, i.month))
        .max()
        .unwrap_or(source_month_date);

    let mut cur = source_month_date;
    while cur <= max_date {
        affected_dates.insert(cur);
        if let Some(next) = add_months_clamped(cur, 1, 1) {
            affected_dates.insert(next);
            cur = next;
        } else {
            break;
        }
    }

    for date in affected_dates {
        let m = i32::try_from(date.month()).unwrap_or(1);
        let y = date.year();
        let matching: Vec<&InvoiceRow> = invoices
            .iter()
            .filter(|inv| inv.year == y && inv.month == m)
            .collect();
        if matching.len() > 1 {
            return Err(ReferenceMergeError::DuplicateInvoices);
        }
        if matching
            .iter()
            .any(|inv| inv.paid.unwrap_or(false) || inv.has_paid_cash_installments)
        {
            return Err(ReferenceMergeError::PaidInvoicesLocked);
        }
    }

    Ok(())
}

async fn load_references_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
) -> Result<Vec<ReferenceRecord>, DbError> {
    sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE user_card_id = $1 AND context_id = $2
           ORDER BY year ASC, month ASC, id ASC"#,
    )
    .bind(user_card_id)
    .bind(context_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn load_invoices_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    user_card_id: i64,
    context_id: i64,
) -> Result<Vec<InvoiceRow>, DbError> {
    sqlx::query_as::<_, InvoiceRow>(
        "SELECT ct.id, ct.month, ct.year, ct.paid, \
                EXISTS(SELECT 1 FROM installments i \
                       WHERE i.installment_type = 'CashInstallment' \
                         AND i.cash_transaction_id = ct.id AND COALESCE(i.paid, false) = true) \
                AS has_paid_cash_installments \
         FROM cash_transactions ct \
         WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.user_card_id = $3 \
           AND ct.cash_transaction_type = 'CardInstallment' \
         ORDER BY ct.year ASC, ct.month ASC, ct.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_card_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn load_installments_from_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
    context_id: i64,
    source_month_date: NaiveDate,
) -> Result<Vec<CardInstShiftRow>, DbError> {
    let m = i32::try_from(source_month_date.month()).unwrap_or(1);
    let y = source_month_date.year();

    sqlx::query_as::<_, CardInstShiftRow>(
        "SELECT i.id, i.card_transaction_id, i.cash_transaction_id, i.month, i.year, i.paid \
         FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.user_card_id = $1 AND ct.context_id = $2 \
           AND (i.year > $3 OR (i.year = $3 AND i.month >= $4)) \
         ORDER BY i.year ASC, i.month ASC, i.id ASC",
    )
    .bind(user_card_id)
    .bind(context_id)
    .bind(y)
    .bind(m)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

fn find_ref_for_month(refs: &[ReferenceRecord], month_date: NaiveDate) -> Option<ReferenceRecord> {
    let m = i32::try_from(month_date.month()).unwrap_or(1);
    refs.iter()
        .find(|r| r.year == month_date.year() && r.month == m)
        .cloned()
}

fn sole_unpaid_invoice_for(invoices: &[InvoiceRow], month_date: NaiveDate) -> Option<&InvoiceRow> {
    let m = i32::try_from(month_date.month()).unwrap_or(1);
    let matching: Vec<&InvoiceRow> = invoices
        .iter()
        .filter(|inv| {
            inv.year == month_date.year()
                && inv.month == m
                && !inv.paid.unwrap_or(false)
                && !inv.has_paid_cash_installments
        })
        .collect();
    if matching.len() == 1 {
        Some(matching[0])
    } else {
        None
    }
}

async fn ensure_reference_for_month_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    month_date: NaiveDate,
) -> Result<ReferenceRecord, DbError> {
    let month = i32::try_from(month_date.month()).unwrap_or(1);
    let year = month_date.year();

    if let Some(existing) = sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE user_card_id = $1 AND context_id = $2 AND year = $3 AND month = $4 LIMIT 1"#,
    )
    .bind(card.id)
    .bind(context_id)
    .bind(year)
    .bind(month)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing);
    }

    let due_day = u32::try_from(card.due_date_day.unwrap_or(10)).unwrap_or(10);
    let days_until = i64::from(card.days_until_due_date.unwrap_or(5).max(0));
    let due_date = add_months_clamped(month_date, 0, due_day).unwrap_or(month_date);
    let closing_date = due_date - chrono::Duration::days(days_until);

    sqlx::query_as::<_, ReferenceRecord>(
        r#"INSERT INTO "references"
               (user_card_id, context_id, month, year, reference_closing_date, reference_date, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(card.id)
    .bind(context_id)
    .bind(month)
    .bind(year)
    .bind(closing_date)
    .bind(due_date)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn find_or_create_dest_invoice_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    month: i32,
    year: i32,
    due_date: NaiveDate,
    today: NaiveDate,
) -> Result<i64, DbError> {
    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND user_card_id = $3 \
           AND cash_transaction_type = 'CardInstallment' AND year = $4 AND month = $5 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(card.user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(year)
    .bind(month)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing_id);
    }

    create_projection_cash_tx(tx, card, context_id, month, year, due_date, today).await
}

async fn delete_projection_invoice_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM cash_transactions WHERE id = $1")
        .bind(cash_tx_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn sync_card_tx_headers_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_ids: &[i64],
) -> Result<(), DbError> {
    for &card_tx_id in card_transaction_ids {
        let first_ref: Option<(i32, i32)> = sqlx::query_as(
            "SELECT month, year FROM installments \
             WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 \
             ORDER BY number ASC, id ASC LIMIT 1",
        )
        .bind(card_tx_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((month, year)) = first_ref {
            sqlx::query(
                "UPDATE card_transactions SET month = $1, year = $2, updated_at = NOW() WHERE id = $3",
            )
            .bind(month)
            .bind(year)
            .bind(card_tx_id)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_month_parsing_and_adjacency() {
        let feb = first_of_month(2026, 2).unwrap();
        let mar = first_of_month(2026, 3).unwrap();
        let jan = first_of_month(2026, 1).unwrap();
        let dec = first_of_month(2025, 12).unwrap();

        assert!(first_of_month(2026, 13).is_none());
        assert!(are_months_adjacent(feb, mar));
        assert!(are_months_adjacent(mar, feb));
        assert!(are_months_adjacent(dec, jan));
        assert!(!are_months_adjacent(jan, mar));

        assert!(is_forward_adjacent(feb, mar));
        assert!(!is_forward_adjacent(mar, feb));
        assert!(is_forward_adjacent(dec, jan));
    }
}
