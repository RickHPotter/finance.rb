use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use finance_domain::{
    APP_TIMEZONE, AuditSource, CardKind, Cents, InstallmentSnapshot, TextColourMode,
    add_months_clamped, assess_contrast, brasilia_naive_to_utc_naive, calculate_reference_dates,
    can_destroy_with_history, can_edit_unpaid_future_installments, has_paid_history,
    split_installments, to_brasilia, utc_from_naive,
};
use serde_json::json;
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::actionable_messages::{FriendNotificationParams, emit_friend_exchange_notification_tx};
use crate::repos::audits::{
    BeginAuditOperationInput, GraphSnapshotItem, begin_audit_operation_tx,
    record_graph_diff_audit_tx, snapshot_card_tx_graph_tx, snapshot_cash_tx_graph_tx,
    snapshot_row_tx,
};
use crate::repos::cards_and_banks::{ReferenceRecord, UserCardRecord};
use crate::repos::cash_transactions::{
    collect_tx_allocation_ids_tx, default_paid_for_date, recalculate_context_balances_tx,
    sync_card_tx_rollups_tx, sync_cash_tx_rollups_tx, sync_category_and_entity_rollups_tx,
    sync_user_bank_account_counters_tx, validate_description,
};
use crate::repos::exchanges::fetch_exchanges_for_et_tx;
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct CardTransactionRecord {
    pub id: i64,
    pub user_id: i64,
    pub context_id: i64,
    pub user_card_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub starting_price: i32,
    pub price: i32,
    pub paid: Option<bool>,
    pub imported: Option<bool>,
    pub card_installments_count: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct CardInstallmentRecord {
    pub id: i64,
    pub card_transaction_id: Option<i64>,
    pub cash_transaction_id: Option<i64>,
    pub number: i32,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub starting_price: i32,
    pub price: i32,
    pub paid: Option<bool>,
    pub card_installments_count: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct CardTransactionFilter {
    pub user_card_id: Option<i64>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct CardInstallmentMutationInput {
    pub id: Option<i64>,
    pub number: i32,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
}

#[derive(Debug, Clone)]
pub struct CreateCardTransactionInput {
    pub user_card_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub price: Cents,
    pub installments_count: u32,
    pub paid: Option<bool>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
    pub reference_month_year: Option<(i32, i32)>,
    pub custom_installments: Option<Vec<CardInstallmentMutationInput>>,
}

#[derive(Debug, Clone, Default)]
pub struct CardInstallmentIndexFilter {
    pub user_card_id: Option<i64>,
    pub card_transaction_ids: Vec<i64>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Vec<i32>,
    pub all_month_years: bool,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
    pub from_ct_price: Option<Cents>,
    pub to_ct_price: Option<Cents>,
    pub from_price: Option<Cents>,
    pub to_price: Option<Cents>,
    pub from_installments_count: Option<i32>,
    pub to_installments_count: Option<i32>,
    pub exchange_bound_type: Option<String>,
    pub sort: Option<String>,
    pub direction: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct CardInstallmentIndexRow {
    pub installment_id: i64,
    pub card_transaction_id: i64,
    pub user_card_id: i64,
    pub user_card_name: String,
    pub description: String,
    pub comment: Option<String>,
    pub installment_date: NaiveDateTime,
    pub transaction_date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub number: i32,
    pub card_installments_count: i32,
    pub price: i32,
    pub transaction_price: i32,
    pub paid: bool,
    pub transaction_paid: bool,
    pub cash_transaction_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct TxCategoryChip {
    pub id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub colour: String,
    pub resolved_text_colour: String,
    pub parent_category_id: Option<i64>,
    pub parent_category_name: Option<String>,
    pub parent_built_in: bool,
}

#[derive(Debug, Clone)]
pub struct TxEntityChip {
    pub id: i64,
    pub entity_name: String,
    pub avatar_name: String,
    pub avatar_attachment_id: Option<i64>,
    pub exchanges_count: i32,
    pub price_to_be_returned: Cents,
    pub exchange_bound_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TxLineItemChip {
    pub id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub price: Cents,
    pub item_kind: String,
    pub category: Option<TxCategoryChip>,
    pub entity: Option<TxEntityChip>,
}

#[derive(Debug, Clone)]
pub struct MonthYearCount {
    pub year: i32,
    pub month: i32,
    pub month_year: i32,
    pub count: i64,
    pub total_cents: Cents,
}

#[derive(Debug, Clone)]
pub struct PayInAdvanceWindow {
    pub year: i32,
    pub month: i32,
    pub month_year: i32,
    pub available: bool,
    pub min_date: Option<NaiveDate>,
    pub max_date: Option<NaiveDate>,
    pub default_date: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct CardInstallmentIndexResult {
    pub rows: Vec<CardInstallmentIndexRow>,
    pub categories_by_tx: HashMap<i64, Vec<TxCategoryChip>>,
    pub entities_by_tx: HashMap<i64, Vec<TxEntityChip>>,
    pub line_items_by_tx: HashMap<i64, Vec<TxLineItemChip>>,
    pub attachments_count_by_tx: HashMap<i64, usize>,
    pub month_year_counts: Vec<MonthYearCount>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub pay_in_advance_windows: Vec<PayInAdvanceWindow>,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Clone)]
pub struct PayCardInAdvanceInput {
    pub user_card_id: i64,
    pub month: i32,
    pub year: i32,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub price: Cents,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCardTransactionInput {
    pub user_card_id: Option<i64>,
    pub description: Option<String>,
    pub comment: Option<Option<String>>,
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub price: Option<Cents>,
    pub category_ids: Option<Vec<i64>>,
    pub entity_ids: Option<Vec<i64>>,
    pub historical_correction_confirmation: bool,
    pub custom_installments: Option<Vec<CardInstallmentMutationInput>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardTxError {
    InvalidDescription,
    InvalidInstallmentCount,
    InvalidPrice,
    UserCardNotOwned,
    CategoryNotOwned,
    EntityNotOwned,
    CreditCardFieldsMissing,
    NoncreditSingleInstallment,
    CrossKindCardChange,
    NoncreditCardAdvance,
    InvalidPaymentWindow,
    PaidHistoryLocked,
    PaidHistoryDateInvalid,
    PaidHistoryDestroyForbidden,
    AdvanceExceedsBill,
}

#[must_use]
pub fn format_invoice_description(card_name: &str, month: i32, year: i32) -> String {
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let mon = MONTHS
        .get(usize::try_from(month.saturating_sub(1)).unwrap_or(0))
        .copied()
        .unwrap_or("JAN");
    let yy = year.rem_euclid(100);
    format!("CARD PAYMENT [ {card_name} - {mon} <{yy:02}> ]")
}

#[must_use]
pub fn format_invoice_comment(upfront_cents: i64, spread_cents: i64) -> String {
    format!("Upfront: {upfront_cents}, Installments: {spread_cents}")
}

#[must_use]
pub fn compute_propagated_card_unpaid_dates(
    installments: &[CardInstallmentRecord],
    new_parent_date: NaiveDate,
) -> Vec<(i64, NaiveDate)> {
    let anchor_day = new_parent_date.day();
    installments
        .iter()
        .filter(|inst| !inst.paid.unwrap_or(false))
        .filter_map(|inst| {
            let offset = u32::try_from(inst.number.saturating_sub(1)).ok()?;
            let next_date = add_months_clamped(new_parent_date, offset, anchor_day)?;
            Some((inst.id, next_date))
        })
        .collect()
}

pub async fn list_card_transactions(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &CardTransactionFilter,
) -> Result<Vec<CardTransactionRecord>, DbError> {
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    let rows = sqlx::query_as::<_, CardTransactionRecord>(
        "SELECT id, user_id, context_id, user_card_id, description, comment, date, month, year, \
                starting_price, price, paid, imported, card_installments_count \
         FROM card_transactions \
         WHERE user_id = $1 AND context_id = $2 \
           AND ($3::bigint IS NULL OR user_card_id = $3) \
           AND ($4::integer IS NULL OR year = $4) \
           AND ($5::integer IS NULL OR month = $5) \
           AND ($6::boolean IS NULL OR paid = $6) \
           AND ($7::text IS NULL OR unaccent(description) ILIKE unaccent($7) OR unaccent(COALESCE(comment, '')) ILIKE unaccent($7)) \
           AND ($8::bigint IS NULL OR EXISTS ( \
             SELECT 1 FROM category_transactions ct \
             LEFT JOIN categories c ON c.id = ct.category_id \
             WHERE ct.transactable_type = 'CardTransaction' \
               AND ct.transactable_id = card_transactions.id \
               AND (ct.category_id = $8 OR c.parent_category_id = $8) \
           )) \
           AND ($9::bigint IS NULL OR EXISTS ( \
             SELECT 1 FROM entity_transactions et \
             WHERE et.transactable_type = 'CardTransaction' \
               AND et.transactable_id = card_transactions.id \
               AND et.entity_id = $9 \
           )) \
         ORDER BY date DESC, id DESC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(filter.user_card_id)
    .bind(filter.year)
    .bind(filter.month)
    .bind(filter.paid)
    .bind(search_pattern)
    .bind(filter.category_id)
    .bind(filter.entity_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn find_card_transaction_with_installments(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
) -> Result<Option<(CardTransactionRecord, Vec<CardInstallmentRecord>)>, DbError> {
    let tx_row = sqlx::query_as::<_, CardTransactionRecord>(
        "SELECT id, user_id, context_id, user_card_id, description, comment, date, month, year, \
                starting_price, price, paid, imported, card_installments_count \
         FROM card_transactions \
         WHERE id = $1 AND user_id = $2 AND context_id = $3 \
         LIMIT 1",
    )
    .bind(id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let Some(parent) = tx_row else {
        return Ok(None);
    };

    let installments = fetch_installments_for_card_tx(pool, parent.id).await?;
    Ok(Some((parent, installments)))
}

pub async fn fetch_installments_for_card_tx(
    pool: &PgPool,
    card_transaction_id: i64,
) -> Result<Vec<CardInstallmentRecord>, DbError> {
    let rows = sqlx::query_as::<_, CardInstallmentRecord>(
        "SELECT id, card_transaction_id, cash_transaction_id, number, date, month, year, \
                starting_price, price, paid, card_installments_count \
         FROM installments \
         WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 \
         ORDER BY number ASC, id ASC",
    )
    .bind(card_transaction_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

#[allow(clippy::too_many_lines)]
pub async fn create_card_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateCardTransactionInput,
) -> Result<Result<(CardTransactionRecord, Vec<CardInstallmentRecord>), CardTxError>, DbError> {
    let Some(description) = validate_description(&input.description) else {
        return Ok(Err(CardTxError::InvalidDescription));
    };

    let Ok(price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(CardTxError::InvalidPrice));
    };

    let Some(card) = fetch_owned_card(pool, user_id, input.user_card_id).await? else {
        return Ok(Err(CardTxError::UserCardNotOwned));
    };

    let card_kind = CardKind::parse(&card.card_kind).unwrap_or(CardKind::Credit);
    let custom_items = input.custom_installments.as_deref().filter(|v| !v.is_empty());
    let effective_count = custom_items.map_or(input.installments_count, |items| {
        u32::try_from(items.len()).unwrap_or(1)
    });
    if card_kind != CardKind::Credit && effective_count != 1 {
        return Ok(Err(CardTxError::NoncreditSingleInstallment));
    }

    let Ok(plan) = split_installments(input.price, effective_count, input.date) else {
        return Ok(Err(CardTxError::InvalidInstallmentCount));
    };

    if let Err(err) = validate_card_allocations(pool, user_id, card_kind, &input).await? {
        return Ok(Err(err));
    }

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let count_i32 = i32::try_from(effective_count).unwrap_or(1);
    let local_time = input
        .time
        .unwrap_or_else(|| NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default());
    let tx_ts = brasilia_naive_to_utc_naive(input.date.and_time(local_time));

    let mut tx = pool.begin().await?;
    let before_ref_ids = list_card_reference_ids_tx(&mut tx, context_id, card.id).await?;
    let before_proj_map = if card_kind == CardKind::Credit {
        snapshot_unpaid_projection_cash_ids_tx(&mut tx, context_id, card.id).await?
    } else {
        BTreeMap::new()
    };
    let mut touched_cash_ids = BTreeSet::new();

    let scheduled = if let Some(items) = custom_items {
        match build_custom_initial_schedule(
            &mut tx,
            &card,
            card_kind,
            context_id,
            items,
            local_time,
            input.paid,
        )
        .await?
        {
            Ok(items) => items,
            Err(err) => return Ok(Err(err)),
        }
    } else {
        match build_initial_schedule(
            &mut tx,
            &card,
            card_kind,
            context_id,
            &plan,
            local_time,
            input.paid,
            input.reference_month_year,
        )
        .await?
        {
            Ok(items) => items,
            Err(err) => return Ok(Err(err)),
        }
    };

    let parent_month = scheduled
        .first()
        .map_or_else(|| i32::try_from(input.date.month()).unwrap_or(1), |s| s.month);
    let parent_year = scheduled.first().map_or_else(|| input.date.year(), |s| s.year);
    let all_paid = scheduled.iter().all(|s| s.paid);

    let parent = sqlx::query_as::<_, CardTransactionRecord>(
        "INSERT INTO card_transactions \
            (user_id, context_id, user_card_id, description, comment, date, month, year, \
             starting_price, price, paid, imported, card_installments_count, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9, $10, false, $11, NOW(), NOW()) \
         RETURNING id, user_id, context_id, user_card_id, description, comment, date, month, year, \
                   starting_price, price, paid, imported, card_installments_count",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(description)
    .bind(input.comment)
    .bind(tx_ts)
    .bind(parent_month)
    .bind(parent_year)
    .bind(price_i32)
    .bind(all_paid)
    .bind(count_i32)
    .fetch_one(&mut *tx)
    .await?;

    insert_scheduled_card_installments_tx(
        &mut tx,
        &card,
        parent.id,
        context_id,
        count_i32,
        &scheduled,
        today,
        &mut touched_cash_ids,
    )
    .await?;

    attach_card_allocations_tx(&mut tx, parent.id, &input.category_ids, &input.entity_ids).await?;

    for &cash_id in &touched_cash_ids {
        refresh_projection_cash_transaction_tx(&mut tx, &card, cash_id).await?;
    }
    if card_kind == CardKind::Credit {
        recalculate_context_balances_tx(&mut tx, context_id).await?;
    }
    sync_user_card_counters_tx(&mut tx, card.id).await?;
    sync_card_tx_rollups_tx(&mut tx, user_id, parent.id, &[], &[]).await?;
    let after_ref_ids = list_card_reference_ids_tx(&mut tx, context_id, card.id).await?;
    let created_ref_ids: BTreeSet<i64> = after_ref_ids.difference(&before_ref_ids).copied().collect();
    let mut before_graph = Vec::new();
    for &cash_id in &touched_cash_ids {
        if let Some(snaps) = before_proj_map.get(&cash_id) {
            before_graph.extend(snaps.iter().cloned());
        }
    }
    let after_graph = snapshot_card_tx_with_projections_tx(
        &mut tx,
        Some(parent.id),
        &touched_cash_ids,
        &created_ref_ids,
    )
    .await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "create_card_transaction",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    let installments = fetch_installments_for_card_tx(pool, parent.id).await?;
    Ok(Ok((parent, installments)))
}

struct ScheduledCardInstallment {
    number: i32,
    date: NaiveDate,
    time: NaiveTime,
    month: i32,
    year: i32,
    price: i32,
    paid: bool,
    reference_due_date: Option<NaiveDate>,
}

#[allow(clippy::too_many_arguments)]
async fn build_custom_initial_schedule(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    card_kind: CardKind,
    context_id: i64,
    items: &[CardInstallmentMutationInput],
    fallback_time: NaiveTime,
    explicit_paid: Option<bool>,
) -> Result<Result<Vec<ScheduledCardInstallment>, CardTxError>, DbError> {
    let mut scheduled = Vec::with_capacity(items.len());
    let paid = explicit_paid.unwrap_or(false);
    for (idx, item) in items.iter().enumerate() {
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "card installment price overflow",
        })?;
        let number = i32::try_from(idx + 1).unwrap_or(1);
        let time = item.time.unwrap_or(fallback_time);
        if card_kind == CardKind::Credit {
            let reference = match find_or_create_reference_for_month_year_tx(
                tx,
                card,
                context_id,
                item.year,
                item.month,
            )
            .await?
            {
                Ok(r) => r,
                Err(err) => return Ok(Err(err)),
            };
            scheduled.push(ScheduledCardInstallment {
                number,
                date: item.date,
                time,
                month: reference.month,
                year: reference.year,
                price: inst_price,
                paid,
                reference_due_date: Some(reference.reference_date),
            });
        } else {
            scheduled.push(ScheduledCardInstallment {
                number,
                date: item.date,
                time,
                month: item.month,
                year: item.year,
                price: inst_price,
                paid,
                reference_due_date: None,
            });
        }
    }
    Ok(Ok(scheduled))
}

#[allow(clippy::too_many_arguments)]
async fn build_initial_schedule(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    card_kind: CardKind,
    context_id: i64,
    plan: &[finance_domain::InstallmentPlanItem],
    local_time: NaiveTime,
    explicit_paid: Option<bool>,
    reference_month_year: Option<(i32, i32)>,
) -> Result<Result<Vec<ScheduledCardInstallment>, CardTxError>, DbError> {
    let mut scheduled = Vec::with_capacity(plan.len());
    for item in plan {
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "card installment price overflow",
        })?;
        // Match Rails CardInstallment/CardTransaction: card installments default to unpaid on create.
        let paid = explicit_paid.unwrap_or(false);

        let override_ym = reference_month_year.map(|(base_y, base_m)| {
            let base = NaiveDate::from_ymd_opt(base_y, u32::try_from(base_m).unwrap_or(1), 1)
                .unwrap_or(item.date);
            let shifted = base
                .checked_add_months(chrono::Months::new(item.number.saturating_sub(1)))
                .unwrap_or(base);
            (
                shifted.year(),
                i32::try_from(shifted.month()).unwrap_or(1),
            )
        });

        if card_kind == CardKind::Credit {
            let reference = match if let Some((ref_y, ref_m)) = override_ym {
                find_or_create_reference_for_month_year_tx(tx, card, context_id, ref_y, ref_m).await?
            } else {
                find_or_create_reference_tx(tx, card, context_id, item.date).await?
            } {
                Ok(r) => r,
                Err(err) => return Ok(Err(err)),
            };
            scheduled.push(ScheduledCardInstallment {
                number: i32::try_from(item.number).unwrap_or(1),
                date: item.date,
                time: local_time,
                month: reference.month,
                year: reference.year,
                price: inst_price,
                paid,
                reference_due_date: Some(reference.reference_date),
            });
        } else {
            let (inst_year, inst_month) = override_ym.unwrap_or_else(|| {
                (
                    item.date.year(),
                    i32::try_from(item.date.month()).unwrap_or(1),
                )
            });
            scheduled.push(ScheduledCardInstallment {
                number: i32::try_from(item.number).unwrap_or(1),
                date: item.date,
                time: local_time,
                month: inst_month,
                year: inst_year,
                price: inst_price,
                paid,
                reference_due_date: None,
            });
        }
    }
    Ok(Ok(scheduled))
}

#[allow(clippy::too_many_arguments)]
async fn insert_scheduled_card_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    card_transaction_id: i64,
    context_id: i64,
    count_i32: i32,
    scheduled: &[ScheduledCardInstallment],
    today: NaiveDate,
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<(), DbError> {
    for item in scheduled {
        let cash_tx_id = if let Some(due_date) = item.reference_due_date {
            let id = find_or_create_unpaid_projection_cash_tx(
                tx,
                card,
                context_id,
                item.month,
                item.year,
                due_date,
                today,
            )
            .await?;
            touched_cash_ids.insert(id);
            Some(id)
        } else {
            None
        };

        let inst_ts = brasilia_naive_to_utc_naive(item.date.and_time(item.time));

        sqlx::query(
            "INSERT INTO installments \
                (installment_type, card_transaction_id, cash_transaction_id, number, date, \
                 month, year, starting_price, price, paid, card_installments_count, created_at, updated_at) \
             VALUES \
                ('CardInstallment', $1, $2, $3, $4, $5, $6, $7, $7, $8, $9, NOW(), NOW())",
        )
        .bind(card_transaction_id)
        .bind(cash_tx_id)
        .bind(item.number)
        .bind(inst_ts)
        .bind(item.month)
        .bind(item.year)
        .bind(item.price)
        .bind(item.paid)
        .bind(count_i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn attach_card_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    category_ids: &[i64],
    entity_ids: &[i64],
) -> Result<(), DbError> {
    for &cat_id in category_ids {
        sqlx::query(
            "INSERT INTO category_transactions \
                (category_id, transactable_type, transactable_id, created_at, updated_at) \
             VALUES ($1, 'CardTransaction', $2, NOW(), NOW()) ON CONFLICT DO NOTHING",
        )
        .bind(cat_id)
        .bind(card_transaction_id)
        .execute(&mut **tx)
        .await?;
    }

    for &entity_id in entity_ids {
        sqlx::query(
            "INSERT INTO entity_transactions \
                (entity_id, transactable_type, transactable_id, is_payer, status, price, \
                 price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
             VALUES ($1, 'CardTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW()) ON CONFLICT DO NOTHING",
        )
        .bind(entity_id)
        .bind(card_transaction_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
pub async fn update_card_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
    input: UpdateCardTransactionInput,
) -> Result<
    Option<Result<(CardTransactionRecord, Vec<CardInstallmentRecord>), CardTxError>>,
    DbError,
> {
    let Some((existing, installments)) =
        find_card_transaction_with_installments(pool, user_id, context_id, id).await?
    else {
        return Ok(None);
    };

    let Some(current_card) = fetch_owned_card(pool, user_id, existing.user_card_id).await? else {
        return Ok(None);
    };

    let target_card = match resolve_target_card_for_update(pool, user_id, &current_card, &input).await? {
        Ok(card) => card,
        Err(err) => return Ok(Some(Err(err))),
    };

    let target_kind = CardKind::parse(&target_card.card_kind).unwrap_or(CardKind::Credit);
    if let Err(err) =
        validate_update_card_allocations(pool, user_id, &target_card, target_kind, &existing, &input).await?
    {
        return Ok(Some(Err(err)));
    }

    let snapshots: Vec<InstallmentSnapshot> = installments
        .iter()
        .map(|i| InstallmentSnapshot { date: i.date.date(), paid: i.paid.unwrap_or(false) })
        .collect();

    let (next_description, propagated) = match validate_card_update(
        &existing, &current_card, &target_card, &installments, &snapshots, &input,
    ) {
        Ok(v) => v,
        Err(err) => return Ok(Some(Err(err))),
    };

    let next_comment = input.comment.unwrap_or(existing.comment);
    let existing_brt = to_brasilia(utc_from_naive(existing.date));
    let next_date = input.date.unwrap_or_else(|| existing_brt.date_naive());
    let next_time = input.time.unwrap_or_else(|| existing_brt.time());
    let time_changed = input.time.is_some() && next_time != existing_brt.time();
    let next_date_ts = brasilia_naive_to_utc_naive(next_date.and_time(next_time));

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();

    let mut tx = pool.begin().await?;
    let before_ref_ids = list_card_reference_ids_tx(&mut tx, context_id, target_card.id).await?;
    let before_proj_map = snapshot_unpaid_projection_cash_ids_tx(&mut tx, context_id, target_card.id).await?;
    let mut before_graph = snapshot_card_tx_graph_tx(&mut tx, existing.id).await?;
    let mut touched_cash_ids: BTreeSet<i64> = installments
        .iter()
        .filter_map(|i| i.cash_transaction_id)
        .collect();
    let initial_cash_ids = touched_cash_ids.clone();
    for &cid in &initial_cash_ids {
        if let Some(snaps) = before_proj_map.get(&cid) {
            before_graph.extend(snaps.iter().cloned());
        } else {
            before_graph.extend(snapshot_cash_tx_graph_tx(&mut tx, cid).await?);
        }
    }

    let mut override_price_and_count: Option<(i32, i32)> = None;
    if let Some(custom_items) = input.custom_installments.as_deref() {
        if custom_items.is_empty() {
            return Ok(Some(Err(CardTxError::InvalidInstallmentCount)));
        }
        if target_kind != CardKind::Credit && custom_items.len() != 1 {
            return Ok(Some(Err(CardTxError::NoncreditSingleInstallment)));
        }
        match apply_custom_card_installments_tx(
            &mut tx,
            existing.id,
            &installments,
            custom_items,
            &target_card,
            target_kind,
            context_id,
            next_time,
            input.historical_correction_confirmation,
            today,
            &mut touched_cash_ids,
        )
        .await?
        {
            Ok(summary) => override_price_and_count = Some(summary),
            Err(err) => return Ok(Some(Err(err))),
        }
    } else {
        if let Err(err) = maybe_resplit_card_installments_tx(
            &mut tx,
            existing.id,
            existing.price,
            input.price,
            next_date,
            &installments,
        )
        .await?
        {
            return Ok(Some(Err(err)));
        }

        if let Err(err) = apply_card_date_and_projection_updates_tx(
            &mut tx,
            &installments,
            &propagated,
            &target_card,
            target_kind,
            context_id,
            next_time,
            time_changed,
            input.user_card_id.is_some() && target_card.id != existing.user_card_id,
            input.historical_correction_confirmation,
            today,
            &mut touched_cash_ids,
        )
        .await?
        {
            return Ok(Some(Err(err)));
        }
    }

    let (before_cats, before_ents) =
        collect_tx_allocation_ids_tx(&mut tx, "CardTransaction", existing.id).await?;
    replace_card_allocations_tx(
        &mut tx,
        existing.id,
        input.category_ids.as_deref(),
        input.entity_ids.as_deref(),
    )
    .await?;

    let final_price_override = override_price_and_count
        .map(|(sum_price, _)| sum_price)
        .or_else(|| input.price.and_then(|p| cents_to_pg(p).ok()));
    let final_count_override = override_price_and_count.map(|(_, count)| count);

    let final_touched_cash_ids = touched_cash_ids.clone();
    finalize_card_tx_update_tx(
        &mut tx,
        existing.id,
        existing.user_card_id,
        target_card.id,
        target_kind,
        context_id,
        &next_description,
        next_comment.as_deref(),
        next_date_ts,
        next_date,
        final_price_override,
        final_count_override,
        touched_cash_ids,
    )
    .await?;
    sync_card_tx_rollups_tx(&mut tx, user_id, existing.id, &before_cats, &before_ents).await?;
    for &cid in &final_touched_cash_ids {
        if !initial_cash_ids.contains(&cid)
            && let Some(snaps) = before_proj_map.get(&cid)
        {
            before_graph.extend(snaps.iter().cloned());
        }
    }
    let after_ref_ids = list_card_reference_ids_tx(&mut tx, context_id, target_card.id).await?;
    let created_ref_ids: BTreeSet<i64> = after_ref_ids.difference(&before_ref_ids).copied().collect();
    let after_graph = snapshot_card_tx_with_projections_tx(
        &mut tx,
        Some(existing.id),
        &final_touched_cash_ids,
        &created_ref_ids,
    )
    .await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "update_card_transaction",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    let refreshed = find_card_transaction_with_installments(pool, user_id, context_id, id).await?;
    Ok(refreshed.map(Ok))
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn apply_custom_card_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    existing_installments: &[CardInstallmentRecord],
    custom_items: &[CardInstallmentMutationInput],
    target_card: &UserCardRecord,
    target_kind: CardKind,
    context_id: i64,
    fallback_time: NaiveTime,
    historical_correction_confirmation: bool,
    today: NaiveDate,
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<Result<(i32, i32), CardTxError>, DbError> {
    let existing_by_id: HashMap<i64, &CardInstallmentRecord> = existing_installments
        .iter()
        .map(|inst| (inst.id, inst))
        .collect();
    let keep_ids: BTreeSet<i64> = custom_items.iter().filter_map(|i| i.id).collect();

    for inst in existing_installments {
        if !keep_ids.contains(&inst.id) {
            if inst.paid.unwrap_or(false) && !historical_correction_confirmation {
                return Ok(Err(CardTxError::PaidHistoryLocked));
            }
            if let Some(old_cash_id) = inst.cash_transaction_id {
                touched_cash_ids.insert(old_cash_id);
            }
            sqlx::query("DELETE FROM installments WHERE id = $1")
                .bind(inst.id)
                .execute(&mut **tx)
                .await?;
        }
    }

    let new_count = i32::try_from(custom_items.len()).unwrap_or(1);
    let mut total_price: i64 = 0;

    for (idx, item) in custom_items.iter().enumerate() {
        let number = i32::try_from(idx + 1).unwrap_or(1);
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "card installment price overflow",
        })?;
        total_price += i64::from(inst_price);
        let inst_time = item.time.unwrap_or(fallback_time);
        let inst_ts = brasilia_naive_to_utc_naive(item.date.and_time(inst_time));

        let existing_match = item.id.and_then(|id| existing_by_id.get(&id).copied());
        let is_paid = existing_match.is_some_and(|e| e.paid.unwrap_or(false));

        if is_paid && !historical_correction_confirmation {
            if let Some(existing_inst) = existing_match {
                let changed = inst_price != existing_inst.price
                    || inst_ts != existing_inst.date
                    || item.month != existing_inst.month
                    || item.year != existing_inst.year;
                if changed {
                    return Ok(Err(CardTxError::PaidHistoryLocked));
                }
                sqlx::query(
                    "UPDATE installments SET number = $1, card_installments_count = $2, updated_at = NOW() WHERE id = $3",
                )
                .bind(number)
                .bind(new_count)
                .bind(existing_inst.id)
                .execute(&mut **tx)
                .await?;
            }
            continue;
        }

        let (eff_month, eff_year, next_cash_id) = if target_kind == CardKind::Credit {
            let reference = match find_or_create_reference_for_month_year_tx(
                tx,
                target_card,
                context_id,
                item.year,
                item.month,
            )
            .await?
            {
                Ok(r) => r,
                Err(err) => return Ok(Err(err)),
            };
            let cid = find_or_create_unpaid_projection_cash_tx(
                tx,
                target_card,
                context_id,
                reference.month,
                reference.year,
                reference.reference_date,
                today,
            )
            .await?;
            touched_cash_ids.insert(cid);
            (reference.month, reference.year, Some(cid))
        } else {
            (item.month, item.year, None)
        };

        if let Some(existing_inst) = existing_match {
            if let Some(old_cash_id) = existing_inst.cash_transaction_id {
                touched_cash_ids.insert(old_cash_id);
            }
            sqlx::query(
                "UPDATE installments \
                 SET number = $1, date = $2, month = $3, year = $4, price = $5, \
                     card_installments_count = $6, cash_transaction_id = $7, updated_at = NOW() \
                 WHERE id = $8",
            )
            .bind(number)
            .bind(inst_ts)
            .bind(eff_month)
            .bind(eff_year)
            .bind(inst_price)
            .bind(new_count)
            .bind(next_cash_id)
            .bind(existing_inst.id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query(
                "INSERT INTO installments \
                    (installment_type, card_transaction_id, cash_transaction_id, number, date, \
                     month, year, starting_price, price, paid, card_installments_count, created_at, updated_at) \
                 VALUES \
                    ('CardInstallment', $1, $2, $3, $4, $5, $6, $7, $7, false, $8, NOW(), NOW())",
            )
            .bind(card_transaction_id)
            .bind(next_cash_id)
            .bind(number)
            .bind(inst_ts)
            .bind(eff_month)
            .bind(eff_year)
            .bind(inst_price)
            .bind(new_count)
            .execute(&mut **tx)
            .await?;
        }
    }

    let final_price_i32 = i32::try_from(total_price).map_err(|_| DbError::InvalidPoolSetting {
        detail: "card transaction total price overflow",
    })?;
    Ok(Ok((final_price_i32, new_count)))
}

#[allow(clippy::too_many_arguments)]
async fn finalize_card_tx_update_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    old_user_card_id: i64,
    target_card_id: i64,
    target_kind: CardKind,
    context_id: i64,
    next_description: &str,
    next_comment: Option<&str>,
    next_date_ts: NaiveDateTime,
    next_date: NaiveDate,
    final_price_override: Option<i32>,
    final_count_override: Option<i32>,
    touched_cash_ids: BTreeSet<i64>,
) -> Result<(), DbError> {
    let (next_month, next_year) =
        compute_parent_month_year_tx(tx, card_transaction_id, target_kind, next_date).await?;

    sqlx::query(
        "UPDATE card_transactions \
         SET user_card_id = $1, description = $2, comment = $3, date = $4, month = $5, year = $6, \
             price = COALESCE($7, price), \
             card_installments_count = COALESCE($8, card_installments_count), \
             updated_at = NOW() \
         WHERE id = $9",
    )
    .bind(target_card_id)
    .bind(next_description)
    .bind(next_comment)
    .bind(next_date_ts)
    .bind(next_month)
    .bind(next_year)
    .bind(final_price_override)
    .bind(final_count_override)
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    for cash_id in touched_cash_ids {
        refresh_projection_cash_transaction_for_any_card_tx(tx, cash_id).await?;
    }
    if target_kind == CardKind::Credit {
        recalculate_context_balances_tx(tx, context_id).await?;
    }
    sync_user_card_counters_tx(tx, old_user_card_id).await?;
    if target_card_id != old_user_card_id {
        sync_user_card_counters_tx(tx, target_card_id).await?;
    }
    Ok(())
}

async fn resolve_target_card_for_update(
    pool: &PgPool,
    user_id: i64,
    current_card: &UserCardRecord,
    input: &UpdateCardTransactionInput,
) -> Result<Result<UserCardRecord, CardTxError>, DbError> {
    let Some(next_card_id) = input.user_card_id else {
        return Ok(Ok(current_card.clone()));
    };
    if next_card_id == current_card.id {
        return Ok(Ok(current_card.clone()));
    }

    let Some(next_card) = fetch_owned_card(pool, user_id, next_card_id).await? else {
        return Ok(Err(CardTxError::UserCardNotOwned));
    };

    if next_card.card_kind != current_card.card_kind {
        return Ok(Err(CardTxError::CrossKindCardChange));
    }

    Ok(Ok(next_card))
}

fn validate_card_update(
    existing: &CardTransactionRecord,
    current_card: &UserCardRecord,
    target_card: &UserCardRecord,
    installments: &[CardInstallmentRecord],
    snapshots: &[InstallmentSnapshot],
    input: &UpdateCardTransactionInput,
) -> Result<(String, Vec<(i64, NaiveDate)>), CardTxError> {
    let paid_history = has_paid_history(snapshots);

    let next_description = match &input.description {
        Some(raw) => validate_description(raw).ok_or(CardTxError::InvalidDescription)?,
        None => existing.description.clone(),
    };

    let has_custom_installments = input
        .custom_installments
        .as_deref()
        .is_some_and(|items| !items.is_empty());

    if paid_history && !input.historical_correction_confirmation {
        if !has_custom_installments && let Some(price) = input.price {
            let Ok(new_price_i32) = cents_to_pg(price) else {
                return Err(CardTxError::InvalidPrice);
            };
            if new_price_i32 != existing.price {
                return Err(CardTxError::PaidHistoryLocked);
            }
        }
        if target_card.id != current_card.id {
            return Err(CardTxError::PaidHistoryLocked);
        }
    }

    let propagated = input
        .date
        .map_or_default(|new_date| compute_propagated_card_unpaid_dates(installments, new_date));

    if paid_history && !input.historical_correction_confirmation && !propagated.is_empty() {
        let proposed_dates: Vec<NaiveDate> = propagated.iter().map(|(_, d)| *d).collect();
        if !can_edit_unpaid_future_installments(snapshots, &proposed_dates) {
            return Err(CardTxError::PaidHistoryDateInvalid);
        }
    }

    Ok((next_description, propagated))
}

#[allow(clippy::too_many_arguments)]
async fn apply_card_date_and_projection_updates_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    installments: &[CardInstallmentRecord],
    propagated: &[(i64, NaiveDate)],
    target_card: &UserCardRecord,
    target_kind: CardKind,
    context_id: i64,
    next_time: NaiveTime,
    time_changed: bool,
    card_changed: bool,
    historical_correction_confirmation: bool,
    today: NaiveDate,
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<Result<(), CardTxError>, DbError> {
    let date_map: std::collections::HashMap<i64, NaiveDate> = propagated.iter().copied().collect();

    for inst in installments {
        let maybe_new_date = date_map.get(&inst.id).copied();
        let is_paid = inst.paid.unwrap_or(false);

        if maybe_new_date.is_none() && !card_changed && !time_changed {
            continue;
        }
        if is_paid && !historical_correction_confirmation {
            continue;
        }

        let eff_date =
            maybe_new_date.unwrap_or_else(|| to_brasilia(utc_from_naive(inst.date)).date_naive());
        let inst_ts = brasilia_naive_to_utc_naive(eff_date.and_time(next_time));

        if maybe_new_date.is_none() && !card_changed && time_changed {
            sqlx::query("UPDATE installments SET date = $1, updated_at = NOW() WHERE id = $2")
                .bind(inst_ts)
                .bind(inst.id)
                .execute(&mut **tx)
                .await?;
            continue;
        }

        if target_kind == CardKind::Credit {
            let reference = match find_or_create_reference_tx(tx, target_card, context_id, eff_date).await? {
                Ok(r) => r,
                Err(err) => return Ok(Err(err)),
            };
            let current_cash_id = inst.cash_transaction_id;
            let candidate_cash_id = find_existing_projection_cash_tx_id(
                tx,
                target_card.user_id,
                context_id,
                target_card.id,
                reference.month,
                reference.year,
            )
            .await?;

            let target_moving = current_cash_id != candidate_cash_id || card_changed;
            if target_moving && !historical_correction_confirmation {
                if let Some(old_id) = current_cash_id
                    && cash_transaction_has_paid_history_tx(tx, old_id).await?
                {
                    return Ok(Err(CardTxError::PaidHistoryLocked));
                }
                if let Some(cand_id) = candidate_cash_id
                    && Some(cand_id) != current_cash_id
                    && cash_transaction_has_paid_history_tx(tx, cand_id).await?
                {
                    return Ok(Err(CardTxError::PaidHistoryLocked));
                }
            }

            let next_cash_id = if let Some(cid) = candidate_cash_id {
                cid
            } else {
                create_projection_cash_tx(
                    tx,
                    target_card,
                    context_id,
                    reference.month,
                    reference.year,
                    reference.reference_date,
                    today,
                )
                .await?
            };
            touched_cash_ids.insert(next_cash_id);

            sqlx::query(
                "UPDATE installments \
                 SET date = $1, month = $2, year = $3, cash_transaction_id = $4, updated_at = NOW() \
                 WHERE id = $5",
            )
            .bind(inst_ts)
            .bind(reference.month)
            .bind(reference.year)
            .bind(next_cash_id)
            .bind(inst.id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE installments SET date = $1, month = $2, year = $3, updated_at = NOW() WHERE id = $4",
            )
            .bind(inst_ts)
            .bind(i32::try_from(eff_date.month()).unwrap_or(1))
            .bind(eff_date.year())
            .bind(inst.id)
            .execute(&mut **tx)
            .await?;
        }
    }

    Ok(Ok(()))
}

async fn compute_parent_month_year_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    kind: CardKind,
    parent_date: NaiveDate,
) -> Result<(i32, i32), DbError> {
    if kind != CardKind::Credit {
        return Ok((
            i32::try_from(parent_date.month()).unwrap_or(1),
            parent_date.year(),
        ));
    }

    let first_ref: Option<(i32, i32)> = sqlx::query_as(
        "SELECT month, year FROM installments \
         WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 \
         ORDER BY number ASC, id ASC LIMIT 1",
    )
    .bind(card_transaction_id)
    .fetch_optional(&mut **tx)
    .await?;

    Ok(first_ref.unwrap_or_else(|| {
        (
            i32::try_from(parent_date.month()).unwrap_or(1),
            parent_date.year(),
        )
    }))
}

async fn resplit_card_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    parent_id: i64,
    new_price: Cents,
    new_price_i32: i32,
    anchor_date: NaiveDate,
    installments: &[CardInstallmentRecord],
) -> Result<(), DbError> {
    let count = u32::try_from(installments.len().max(1)).unwrap_or(1);
    let resplit = split_installments(new_price, count, anchor_date).map_err(|_| {
        DbError::InvalidPoolSetting {
            detail: "invalid card installment split",
        }
    })?;

    sqlx::query(
        "UPDATE card_transactions SET price = $1, starting_price = $1, updated_at = NOW() WHERE id = $2",
    )
    .bind(new_price_i32)
    .bind(parent_id)
    .execute(&mut **tx)
    .await?;

    for (inst, plan_item) in installments.iter().zip(resplit.iter()) {
        let p_i32 = cents_to_pg(plan_item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "card installment price overflow",
        })?;
        sqlx::query(
            "UPDATE installments SET price = $1, starting_price = $1, updated_at = NOW() WHERE id = $2",
        )
        .bind(p_i32)
        .bind(inst.id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn toggle_card_installment_paid(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    card_transaction_id: i64,
    installment_id: i64,
) -> Result<Option<(CardTransactionRecord, Vec<CardInstallmentRecord>)>, DbError> {
    let Some((parent, installments)) =
        find_card_transaction_with_installments(pool, user_id, context_id, card_transaction_id)
            .await?
    else {
        return Ok(None);
    };

    let Some(target) = installments.iter().find(|i| i.id == installment_id) else {
        return Ok(None);
    };

    let next_paid = !target.paid.unwrap_or(false);

    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE installments SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(next_paid)
        .bind(installment_id)
        .execute(&mut *tx)
        .await?;

    let unpaid_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM installments \
         WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 AND COALESCE(paid, false) = false",
    )
    .bind(parent.id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("UPDATE card_transactions SET paid = $1, updated_at = NOW() WHERE id = $2")
        .bind(unpaid_count == 0)
        .bind(parent.id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    find_card_transaction_with_installments(pool, user_id, context_id, card_transaction_id).await
}

#[allow(clippy::too_many_lines)]
pub async fn delete_card_transaction(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    id: i64,
    historical_correction_confirmation: bool,
) -> Result<Option<Result<(), CardTxError>>, DbError> {
    let Some((parent, installments)) =
        find_card_transaction_with_installments(pool, user_id, context_id, id).await?
    else {
        return Ok(None);
    };

    let snapshots: Vec<InstallmentSnapshot> = installments
        .iter()
        .map(|i| InstallmentSnapshot {
            date: i.date.date(),
            paid: i.paid.unwrap_or(false),
        })
        .collect();

    if !historical_correction_confirmation && !can_destroy_with_history(&snapshots, false) {
        return Ok(Some(Err(CardTxError::PaidHistoryDestroyForbidden)));
    }

    let touched_cash_ids: BTreeSet<i64> = installments
        .iter()
        .filter_map(|i| i.cash_transaction_id)
        .collect();

    let mut tx = pool.begin().await?;
    let mut before_graph = snapshot_card_tx_graph_tx(&mut tx, parent.id).await?;
    for &cid in &touched_cash_ids {
        before_graph.extend(snapshot_cash_tx_graph_tx(&mut tx, cid).await?);
    }

    let entity_tx_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM entity_transactions \
         WHERE (transactable_type = 'CardTransaction' AND transactable_id = $1) \
            OR (transactable_type = 'LineItem' AND transactable_id IN ( \
                SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 \
            ))",
    )
    .bind(parent.id)
    .fetch_all(&mut *tx)
    .await?;

    let exchange_cash_ids: Vec<i64> = if entity_tx_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_scalar(
            "SELECT DISTINCT cash_transaction_id FROM exchanges \
             WHERE entity_transaction_id = ANY($1) AND cash_transaction_id IS NOT NULL",
        )
        .bind(&entity_tx_ids)
        .fetch_all(&mut *tx)
        .await?
    };

    if !historical_correction_confirmation {
        let mut cycles: BTreeSet<(i32, i32)> = installments
            .iter()
            .map(|i| (i.month, i.year))
            .collect();
        cycles.insert((parent.month, parent.year));
        for (m, y) in cycles {
            if card_cycle_has_paid_advance_tx(&mut tx, context_id, parent.user_card_id, m, y)
                .await?
            {
                return Ok(Some(Err(CardTxError::PaidHistoryDestroyForbidden)));
            }
        }
        for &cash_id in &touched_cash_ids {
            if cash_transaction_has_paid_history_tx(&mut tx, cash_id).await? {
                return Ok(Some(Err(CardTxError::PaidHistoryDestroyForbidden)));
            }
        }
        for &ex_cash_id in &exchange_cash_ids {
            if cash_transaction_has_paid_history_tx(&mut tx, ex_cash_id).await? {
                return Ok(Some(Err(CardTxError::PaidHistoryDestroyForbidden)));
            }
        }
    }

    for &ex_cash_id in &exchange_cash_ids {
        if !touched_cash_ids.contains(&ex_cash_id) {
            before_graph.extend(snapshot_cash_tx_graph_tx(&mut tx, ex_cash_id).await?);
        }
    }

    let (mut before_cats, mut before_ents) =
        collect_tx_allocation_ids_tx(&mut tx, "CardTransaction", parent.id).await?;
    let mut before_banks = BTreeSet::new();
    for &ex_cash_id in &exchange_cash_ids {
        let (ec, ee) = collect_tx_allocation_ids_tx(&mut tx, "CashTransaction", ex_cash_id).await?;
        before_cats.extend(ec);
        before_ents.extend(ee);
        if let Some(bid) = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
        )
        .bind(ex_cash_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten()
        {
            before_banks.insert(bid);
        }
    }

    emit_destroy_notifications_for_card_tx(
        &mut tx,
        user_id,
        context_id,
        &parent,
        &entity_tx_ids,
    )
    .await?;
    purge_card_tx_dependents_tx(&mut tx, parent.id, &entity_tx_ids, &exchange_cash_ids).await?;

    sqlx::query(
        "DELETE FROM installments WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM card_transactions WHERE id = $1 AND user_id = $2")
        .bind(parent.id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    for &cash_id in &touched_cash_ids {
        refresh_projection_cash_transaction_for_any_card_tx(&mut tx, cash_id).await?;
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_user_card_counters_tx(&mut tx, parent.user_card_id).await?;
    sync_category_and_entity_rollups_tx(&mut tx, user_id, &before_cats, &before_ents).await?;
    for bid in before_banks {
        sync_user_bank_account_counters_tx(&mut tx, bid).await?;
    }
    let after_graph = snapshot_card_tx_with_projections_tx(
        &mut tx,
        None,
        &touched_cash_ids,
        &BTreeSet::new(),
    )
    .await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "delete_card_transaction",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    Ok(Some(Ok(())))
}

async fn card_cycle_has_paid_advance_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
    user_card_id: i64,
    month: i32,
    year: i32,
) -> Result<bool, DbError> {
    sqlx::query_scalar(
        "SELECT EXISTS( \
             SELECT 1 \
             FROM card_transactions ct \
             JOIN category_transactions catx \
               ON catx.transactable_type = 'CardTransaction' AND catx.transactable_id = ct.id \
             JOIN categories c ON c.id = catx.category_id \
             WHERE ct.context_id = $1 \
               AND ct.user_card_id = $2 \
               AND ct.month = $3 \
               AND ct.year = $4 \
               AND c.category_name = 'CARD ADVANCE' \
               AND ct.advance_cash_transaction_id IS NOT NULL \
               AND ( \
                   EXISTS( \
                       SELECT 1 FROM cash_transactions act \
                       WHERE act.id = ct.advance_cash_transaction_id AND act.paid = true \
                   ) \
                   OR EXISTS( \
                       SELECT 1 FROM installments ci \
                       WHERE ci.cash_transaction_id = ct.advance_cash_transaction_id AND ci.paid = true \
                   ) \
               ) \
         )",
    )
    .bind(context_id)
    .bind(user_card_id)
    .bind(month)
    .bind(year)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn emit_destroy_notifications_for_card_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    parent: &CardTransactionRecord,
    entity_tx_ids: &[i64],
) -> Result<(), DbError> {
    if entity_tx_ids.is_empty() {
        return Ok(());
    }
    let et_targets: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT et.id, et.entity_id \
         FROM entity_transactions et \
         WHERE et.id = ANY($1) \
           AND EXISTS(SELECT 1 FROM exchanges ex WHERE ex.entity_transaction_id = et.id)",
    )
    .bind(entity_tx_ids)
    .fetch_all(&mut **tx)
    .await?;
    if et_targets.is_empty() {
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
            metadata: json!({ "action": "delete_card_transaction", "card_transaction_id": parent.id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    for (et_id, entity_id) in et_targets {
        let ex_rows = fetch_exchanges_for_et_tx(tx, et_id).await?;
        emit_friend_exchange_notification_tx(
            tx,
            &FriendNotificationParams {
                sender_id: user_id,
                sender_context_id: context_id,
                entity_id,
                transactable_type: "CardTransaction",
                transactable_id: parent.id,
                description: &parent.description,
                exchanges: &ex_rows,
                action: "destroy",
                op_id: op.id,
                intent: None,
                parent_date: None,
                parent_paid: false,
            },
        )
        .await?;
    }
    Ok(())
}

async fn purge_card_tx_dependents_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    entity_tx_ids: &[i64],
    exchange_cash_ids: &[i64],
) -> Result<(), DbError> {
    if !entity_tx_ids.is_empty() {
        sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id = ANY($1)")
            .bind(entity_tx_ids)
            .execute(&mut **tx)
            .await?;
    }

    if !exchange_cash_ids.is_empty() {
        sqlx::query("DELETE FROM exchanges WHERE cash_transaction_id = ANY($1)")
            .bind(exchange_cash_ids)
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "DELETE FROM category_transactions \
             WHERE transactable_type = 'CashTransaction' AND transactable_id = ANY($1)",
        )
        .bind(exchange_cash_ids)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM entity_transactions \
             WHERE transactable_type = 'CashTransaction' AND transactable_id = ANY($1)",
        )
        .bind(exchange_cash_ids)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM installments \
             WHERE installment_type = 'CashInstallment' AND cash_transaction_id = ANY($1)",
        )
        .bind(exchange_cash_ids)
        .execute(&mut **tx)
        .await?;
        sqlx::query("DELETE FROM cash_transactions WHERE id = ANY($1)")
            .bind(exchange_cash_ids)
            .execute(&mut **tx)
            .await?;
    }

    sqlx::query(
        "DELETE FROM category_transactions \
         WHERE transactable_type = 'LineItem' \
           AND transactable_id IN ( \
               SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 \
           )",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions \
         WHERE transactable_type = 'LineItem' \
           AND transactable_id IN ( \
               SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 \
           )",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM fiscal_document_links WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(card_transaction_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn fetch_owned_card(
    pool: &PgPool,
    user_id: i64,
    user_card_id: i64,
) -> Result<Option<UserCardRecord>, DbError> {
    sqlx::query_as::<_, UserCardRecord>(
        "SELECT id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total \
         FROM user_cards \
         WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(user_card_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(DbError::Sqlx)
}

async fn validate_card_allocations(
    pool: &PgPool,
    user_id: i64,
    card_kind: CardKind,
    input: &CreateCardTransactionInput,
) -> Result<Result<(), CardTxError>, DbError> {
    for &cat_id in &input.category_ids {
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, category_name FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(cat_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        let Some((_, name)) = row else {
            return Ok(Err(CardTxError::CategoryNotOwned));
        };
        if card_kind != CardKind::Credit && name == "CARD ADVANCE" {
            return Ok(Err(CardTxError::NoncreditCardAdvance));
        }
    }

    for &entity_id in &input.entity_ids {
        let found: Option<i64> =
            sqlx::query_scalar("SELECT id FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1")
                .bind(entity_id)
                .bind(user_id)
                .fetch_optional(pool)
                .await?;
        if found.is_none() {
            return Ok(Err(CardTxError::EntityNotOwned));
        }
    }

    Ok(Ok(()))
}

async fn list_card_reference_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
    user_card_id: i64,
) -> Result<BTreeSet<i64>, DbError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        r#"SELECT id FROM "references" WHERE context_id = $1 AND user_card_id = $2"#,
    )
    .bind(context_id)
    .bind(user_card_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(ids.into_iter().collect())
}

async fn snapshot_unpaid_projection_cash_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
    user_card_id: i64,
) -> Result<BTreeMap<i64, Vec<GraphSnapshotItem>>, DbError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE context_id = $1 AND user_card_id = $2 \
           AND cash_transaction_type = 'CardInstallment' AND COALESCE(paid, false) = false",
    )
    .bind(context_id)
    .bind(user_card_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut map = BTreeMap::new();
    for cid in ids {
        map.insert(cid, snapshot_cash_tx_graph_tx(tx, cid).await?);
    }
    Ok(map)
}

async fn snapshot_card_tx_with_projections_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_tx_id: Option<i64>,
    cash_ids: &BTreeSet<i64>,
    ref_ids: &BTreeSet<i64>,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(cid) = card_tx_id {
        items.extend(snapshot_card_tx_graph_tx(tx, cid).await?);
    }
    for &cash_id in cash_ids {
        items.extend(snapshot_cash_tx_graph_tx(tx, cash_id).await?);
    }
    for &ref_id in ref_ids {
        if let Some(r) = snapshot_row_tx(tx, "Reference", ref_id).await? {
            items.push(r);
        }
    }
    Ok(items)
}

pub(crate) async fn find_or_create_reference_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    transaction_date: NaiveDate,
) -> Result<Result<ReferenceRecord, CardTxError>, DbError> {
    let (Some(due_day_i32), Some(days_until_i32)) = (card.due_date_day, card.days_until_due_date)
    else {
        return Ok(Err(CardTxError::CreditCardFieldsMissing));
    };

    let Ok(due_day) = u32::try_from(due_day_i32) else {
        return Ok(Err(CardTxError::CreditCardFieldsMissing));
    };

    let Ok(dates) = calculate_reference_dates(transaction_date, due_day, i64::from(days_until_i32))
    else {
        return Ok(Err(CardTxError::CreditCardFieldsMissing));
    };

    let month_i32 = i32::try_from(dates.month).unwrap_or(1);

    let existing = sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
           LIMIT 1"#,
    )
    .bind(context_id)
    .bind(card.id)
    .bind(month_i32)
    .bind(dates.year)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(found) = existing {
        return Ok(Ok(found));
    }

    let created = sqlx::query_as::<_, ReferenceRecord>(
        r#"INSERT INTO "references"
               (user_card_id, context_id, month, year, reference_closing_date, reference_date, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())
           RETURNING id, user_card_id, context_id, month, year, reference_closing_date, reference_date"#,
    )
    .bind(card.id)
    .bind(context_id)
    .bind(month_i32)
    .bind(dates.year)
    .bind(dates.closing_date)
    .bind(dates.due_date)
    .fetch_one(&mut **tx)
    .await?;

    Ok(Ok(created))
}

async fn find_or_create_reference_for_month_year_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    year: i32,
    month: i32,
) -> Result<Result<ReferenceRecord, CardTxError>, DbError> {
    let existing = sqlx::query_as::<_, ReferenceRecord>(
        r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
           FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4
           LIMIT 1"#,
    )
    .bind(context_id)
    .bind(card.id)
    .bind(month)
    .bind(year)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(found) = existing {
        return Ok(Ok(found));
    }

    let (Some(due_day_i32), Some(days_until_i32)) = (card.due_date_day, card.days_until_due_date)
    else {
        return Ok(Err(CardTxError::CreditCardFieldsMissing));
    };
    let Ok(due_day) = u32::try_from(due_day_i32) else {
        return Ok(Err(CardTxError::CreditCardFieldsMissing));
    };
    let month_u32 = u32::try_from(month.clamp(1, 12)).unwrap_or(1);
    let first_of_month = NaiveDate::from_ymd_opt(year, month_u32, 1)
        .ok_or(DbError::InvalidPoolSetting { detail: "invalid reference year/month" })?;
    let next_month = first_of_month
        .checked_add_months(chrono::Months::new(1))
        .unwrap_or(first_of_month);
    let last_day = next_month
        .pred_opt()
        .map_or(28, |d| d.day());
    let clamped_due_day = due_day.clamp(1, last_day);
    let due_date = NaiveDate::from_ymd_opt(year, month_u32, clamped_due_day)
        .unwrap_or(first_of_month);
    let closing_date = due_date - chrono::Duration::days(i64::from(days_until_i32));

    let created = sqlx::query_as::<_, ReferenceRecord>(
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
    .await?;

    Ok(Ok(created))
}

async fn find_existing_projection_cash_tx_id(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    user_card_id: i64,
    month: i32,
    year: i32,
) -> Result<Option<i64>, DbError> {
    sqlx::query_scalar(
        "SELECT id FROM cash_transactions \
         WHERE user_id = $1 AND context_id = $2 AND cash_transaction_type = 'CardInstallment' \
           AND user_card_id = $3 AND month = $4 AND year = $5 \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(user_card_id)
    .bind(month)
    .bind(year)
    .fetch_optional(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn find_or_create_unpaid_projection_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    month: i32,
    year: i32,
    due_date: NaiveDate,
    today: NaiveDate,
) -> Result<i64, DbError> {
    let existing_unpaid: Option<i64> = sqlx::query_scalar(
        "SELECT ct.id FROM cash_transactions ct \
         WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.cash_transaction_type = 'CardInstallment' \
           AND ct.user_card_id = $3 AND ct.month = $4 AND ct.year = $5 \
           AND NOT EXISTS ( \
               SELECT 1 FROM installments i \
               WHERE i.installment_type = 'CashInstallment' \
                 AND i.cash_transaction_id = ct.id AND COALESCE(i.paid, false) = true \
           ) \
         ORDER BY ct.id ASC LIMIT 1",
    )
    .bind(card.user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(month)
    .bind(year)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(id) = existing_unpaid {
        return Ok(id);
    }

    create_projection_cash_tx(tx, card, context_id, month, year, due_date, today).await
}

pub(crate) async fn create_projection_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    context_id: i64,
    month: i32,
    year: i32,
    due_date: NaiveDate,
    today: NaiveDate,
) -> Result<i64, DbError> {
    let desc = format_invoice_description(&card.user_card_name, month, year);
    let paid = default_paid_for_date(due_date, None, today);
    let due_ts = brasilia_naive_to_utc_naive(
        due_date
            .and_hms_opt(23, 59, 59)
            .unwrap_or_else(|| due_date.and_hms_opt(12, 0, 0).unwrap_or_default()),
    );

    let cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, user_card_id, description, comment, date, month, year, \
             starting_price, price, paid, imported, cash_transaction_type, cash_installments_count, \
             created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, '', $5, $6, $7, 0, 0, $8, false, 'CardInstallment', 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(card.user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(desc)
    .bind(due_ts)
    .bind(month)
    .bind(year)
    .bind(paid)
    .fetch_one(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, 1, $2, $3, $4, 0, 0, $5, 1, NOW(), NOW())",
    )
    .bind(cash_id)
    .bind(due_ts)
    .bind(month)
    .bind(year)
    .bind(paid)
    .execute(&mut **tx)
    .await?;

    let card_payment_cat_id = ensure_built_in_category_tx(tx, card.user_id, "CARD PAYMENT").await?;
    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(card_payment_cat_id)
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;

    let card_entity_id = ensure_entity_tx(tx, card.user_id, &card.user_card_name).await?;
    sqlx::query(
        "INSERT INTO entity_transactions \
            (entity_id, transactable_type, transactable_id, is_payer, status, price, \
             price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW())",
    )
    .bind(card_entity_id)
    .bind(cash_id)
    .execute(&mut **tx)
    .await?;

    Ok(cash_id)
}

async fn ensure_built_in_category_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    name: &str,
) -> Result<i64, DbError> {
    if let Some(existing) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM categories WHERE user_id = $1 AND category_name = $2 LIMIT 1",
    )
    .bind(user_id)
    .bind(name)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing);
    }

    sqlx::query_scalar(
        "INSERT INTO categories (user_id, category_name, built_in, active, created_at, updated_at) \
         VALUES ($1, $2, true, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(name)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn ensure_entity_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    name: &str,
) -> Result<i64, DbError> {
    if let Some(existing) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM entities WHERE user_id = $1 AND entity_name = $2 LIMIT 1",
    )
    .bind(user_id)
    .bind(name)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok(existing);
    }

    sqlx::query_scalar(
        "INSERT INTO entities (user_id, entity_name, built_in, active, created_at, updated_at) \
         VALUES ($1, $2, false, true, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(name)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

pub(crate) async fn refresh_projection_cash_transaction_for_any_card_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<(), DbError> {
    let row: Option<(Option<i64>, i32, i32)> = sqlx::query_as(
        "SELECT user_card_id, month, year FROM cash_transactions WHERE id = $1 LIMIT 1",
    )
    .bind(cash_tx_id)
    .fetch_optional(&mut **tx)
    .await?;

    let Some((Some(card_id), _, _)) = row else {
        return Ok(());
    };

    let card = sqlx::query_as::<_, UserCardRecord>(
        "SELECT id, user_id, card_id, user_card_name, card_kind, due_date_day, days_until_due_date, \
                min_spend, credit_limit, user_bank_account_id, active, card_transactions_count, card_transactions_total \
         FROM user_cards WHERE id = $1 LIMIT 1",
    )
    .bind(card_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(c) = card {
        refresh_projection_cash_transaction_tx(tx, &c, cash_tx_id).await?;
    }
    Ok(())
}

pub(crate) async fn refresh_projection_cash_transaction_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    cash_tx_id: i64,
) -> Result<(), DbError> {
    let linked: Vec<(i32, Option<i32>, i32, i32)> = sqlx::query_as(
        "SELECT price, card_installments_count, month, year FROM installments \
         WHERE installment_type = 'CardInstallment' AND cash_transaction_id = $1",
    )
    .bind(cash_tx_id)
    .fetch_all(&mut **tx)
    .await?;

    if linked.is_empty() {
        let (cats, ents) = collect_tx_allocation_ids_tx(tx, "CashTransaction", cash_tx_id).await?;
        let bank_id = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT user_bank_account_id FROM cash_transactions WHERE id = $1 LIMIT 1",
        )
        .bind(cash_tx_id)
        .fetch_optional(&mut **tx)
        .await?
        .flatten();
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
        sync_category_and_entity_rollups_tx(tx, card.user_id, &cats, &ents).await?;
        if let Some(bid) = bank_id {
            sync_user_bank_account_counters_tx(tx, bid).await?;
        }
        return Ok(());
    }

    let mut total_cents = 0_i64;
    let mut upfront_cents = 0_i64;
    let mut spread_cents = 0_i64;
    let (_, _, month, year) = linked[0];

    for (price, count, _, _) in linked {
        let p = i64::from(price);
        total_cents += p;
        if count.unwrap_or(1) == 1 {
            upfront_cents += p;
        } else {
            spread_cents += p;
        }
    }

    let total_i32 = i32::try_from(total_cents).map_err(|_| DbError::InvalidPoolSetting {
        detail: "invoice total overflow",
    })?;
    let desc = format_invoice_description(&card.user_card_name, month, year);
    let comment = format_invoice_comment(upfront_cents, spread_cents);

    sqlx::query(
        "UPDATE cash_transactions \
         SET description = $1, comment = $2, price = $3, starting_price = $3, updated_at = NOW() \
         WHERE id = $4",
    )
    .bind(desc)
    .bind(comment)
    .bind(total_i32)
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE installments SET price = $1, starting_price = $1, updated_at = NOW() \
         WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $2",
    )
    .bind(total_i32)
    .bind(cash_tx_id)
    .execute(&mut **tx)
    .await?;

    sync_cash_tx_rollups_tx(tx, card.user_id, cash_tx_id, &[], &[], &[]).await?;
    Ok(())
}

pub(crate) async fn cash_transaction_has_paid_history_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<bool, DbError> {
    sqlx::query_scalar(
        "SELECT EXISTS( \
            SELECT 1 FROM installments \
            WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 \
              AND COALESCE(paid, false) = true \
        )",
    )
    .bind(cash_tx_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn sync_user_card_counters_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
) -> Result<(), DbError> {
    let (count, total): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(price), 0) FROM card_transactions WHERE user_card_id = $1",
    )
    .bind(user_card_id)
    .fetch_one(&mut **tx)
    .await?;

    sqlx::query(
        "UPDATE user_cards SET card_transactions_count = $1, card_transactions_total = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(i32::try_from(count).unwrap_or(i32::MAX))
    .bind(i32::try_from(total).unwrap_or(i32::MAX))
    .bind(user_card_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn maybe_resplit_card_installments_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    existing_price: i32,
    next_price: Option<Cents>,
    next_date: NaiveDate,
    installments: &[CardInstallmentRecord],
) -> Result<Result<(), CardTxError>, DbError> {
    let Some(new_price) = next_price else {
        return Ok(Ok(()));
    };
    let Ok(new_price_i32) = cents_to_pg(new_price) else {
        return Ok(Err(CardTxError::InvalidPrice));
    };
    if new_price_i32 != existing_price {
        resplit_card_installments_tx(
            tx,
            card_transaction_id,
            new_price,
            new_price_i32,
            next_date,
            installments,
        )
        .await?;
    }
    Ok(Ok(()))
}

async fn validate_update_card_allocations(
    pool: &PgPool,
    user_id: i64,
    target_card: &UserCardRecord,
    target_kind: CardKind,
    existing: &CardTransactionRecord,
    input: &UpdateCardTransactionInput,
) -> Result<Result<(), CardTxError>, DbError> {
    if input.category_ids.is_none() && input.entity_ids.is_none() {
        return Ok(Ok(()));
    }
    let validation_probe = CreateCardTransactionInput {
        user_card_id: target_card.id,
        description: existing.description.clone(),
        comment: None,
        date: existing.date.date(),
        time: None,
        price: Cents::from(existing.price),
        installments_count: 1,
        paid: existing.paid,
        category_ids: input.category_ids.clone().unwrap_or_default(),
        entity_ids: input.entity_ids.clone().unwrap_or_default(),
        reference_month_year: None,
        custom_installments: None,
    };
    validate_card_allocations(pool, user_id, target_kind, &validation_probe).await
}

async fn replace_card_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_transaction_id: i64,
    category_ids: Option<&[i64]>,
    entity_ids: Option<&[i64]>,
) -> Result<(), DbError> {
    if let Some(next_cats) = category_ids {
        sqlx::query(
            "DELETE FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
        )
        .bind(card_transaction_id)
        .execute(&mut **tx)
        .await?;
        attach_card_allocations_tx(tx, card_transaction_id, next_cats, &[]).await?;
    }
    if let Some(next_ents) = entity_ids {
        sqlx::query(
            "DELETE FROM entity_transactions et \
             WHERE et.transactable_type = 'CardTransaction' AND et.transactable_id = $1 \
               AND NOT (et.entity_id = ANY($2)) \
               AND NOT EXISTS (SELECT 1 FROM exchanges ex WHERE ex.entity_transaction_id = et.id)",
        )
        .bind(card_transaction_id)
        .bind(next_ents)
        .execute(&mut **tx)
        .await?;
        attach_card_allocations_tx(tx, card_transaction_id, &[], next_ents).await?;
    }
    Ok(())
}

#[derive(FromRow)]
pub(crate) struct CatChipDbRow {
    pub(crate) transactable_id: i64,
    pub(crate) id: i64,
    pub(crate) category_name: String,
    pub(crate) built_in: bool,
    pub(crate) colour: String,
    pub(crate) text_colour_mode: String,
    pub(crate) text_colour: Option<String>,
    pub(crate) parent_category_id: Option<i64>,
    pub(crate) parent_category_name: Option<String>,
    pub(crate) parent_built_in: bool,
}

#[derive(FromRow)]
struct EntChipDbRow {
    transactable_id: i64,
    id: i64,
    entity_name: String,
    avatar_name: String,
    avatar_attachment_id: Option<i64>,
    exchanges_count: i32,
    price_to_be_returned: i32,
    exchange_bound_type: Option<String>,
}

#[derive(FromRow)]
struct LineItemIndexDbRow {
    id: i64,
    tx_id: i64,
    description: String,
    comment: Option<String>,
    price: i32,
    item_kind: String,
}

#[derive(FromRow)]
struct AttachmentCountDbRow {
    record_id: i64,
    cnt: i64,
}

pub(crate) fn cat_chip_from_row(r: CatChipDbRow) -> TxCategoryChip {
    let mode = TextColourMode::parse(&r.text_colour_mode).unwrap_or(TextColourMode::Automatic);
    let resolved_text_colour = assess_contrast(&r.colour, mode, r.text_colour.as_deref())
        .map_or_else(|_| "#ffffff".to_owned(), |a| a.foreground);
    TxCategoryChip {
        id: r.id,
        category_name: r.category_name,
        built_in: r.built_in,
        colour: r.colour,
        resolved_text_colour,
        parent_category_id: r.parent_category_id,
        parent_category_name: r.parent_category_name,
        parent_built_in: r.parent_built_in,
    }
}

#[allow(clippy::too_many_lines)]
pub async fn fetch_allocations_for_tx_ids(
    pool: &PgPool,
    owner_type: &str,
    tx_ids: &[i64],
) -> Result<
    (
        HashMap<i64, Vec<TxCategoryChip>>,
        HashMap<i64, Vec<TxEntityChip>>,
    ),
    DbError,
> {
    let mut categories_by_tx: HashMap<i64, Vec<TxCategoryChip>> = HashMap::new();
    let mut entities_by_tx: HashMap<i64, Vec<TxEntityChip>> = HashMap::new();

    if tx_ids.is_empty() {
        return Ok((categories_by_tx, entities_by_tx));
    }

    let cat_rows = sqlx::query_as::<_, CatChipDbRow>(
        "SELECT DISTINCT src.tx_id AS transactable_id, c.id, c.category_name, c.built_in, c.colour, \
                c.text_colour_mode, c.text_colour, c.parent_category_id, \
                parent.category_name AS parent_category_name, \
                COALESCE(parent.built_in, false) AS parent_built_in \
         FROM ( \
           SELECT ct.transactable_id AS tx_id, ct.category_id \
           FROM category_transactions ct \
           WHERE ct.transactable_type = $2 AND ct.transactable_id = ANY($1) \
           UNION ALL \
           SELECT li.transactable_id AS tx_id, ct.category_id \
           FROM category_transactions ct \
           INNER JOIN line_items li ON ct.transactable_type = 'LineItem' AND ct.transactable_id = li.id \
           WHERE li.transactable_type = $2 AND li.transactable_id = ANY($1) \
         ) src \
         INNER JOIN categories c ON c.id = src.category_id \
         LEFT JOIN categories parent ON parent.id = c.parent_category_id \
         ORDER BY c.category_name ASC, c.id ASC",
    )
    .bind(tx_ids)
    .bind(owner_type)
    .fetch_all(pool)
    .await?;

    let mut seen_cats: BTreeSet<(i64, i64)> = BTreeSet::new();
    for r in cat_rows {
        if seen_cats.insert((r.transactable_id, r.id)) {
            categories_by_tx
                .entry(r.transactable_id)
                .or_default()
                .push(cat_chip_from_row(r));
        }
    }

    let ent_rows = sqlx::query_as::<_, EntChipDbRow>(
        "SELECT DISTINCT ON (src.tx_id, e.id) \
                src.tx_id AS transactable_id, e.id, e.entity_name, e.avatar_name, \
                COALESCE( \
                  (SELECT asa.id FROM active_storage_attachments asa \
                   WHERE asa.record_type = 'Entity' AND asa.record_id = e.id AND asa.name = 'avatar' \
                   ORDER BY asa.id DESC LIMIT 1), \
                  CASE WHEN e.avatar_name = 'default' AND e.friendship_id IS NOT NULL THEN \
                    (SELECT asa.id FROM friendships f \
                     INNER JOIN user_profiles up \
                       ON up.user_id = CASE WHEN f.user_id = e.user_id THEN f.friend_id ELSE f.user_id END \
                     INNER JOIN active_storage_attachments asa \
                       ON asa.record_type = 'UserProfile' AND asa.record_id = up.id AND asa.name = 'avatar' \
                     WHERE f.id = e.friendship_id AND f.state = 'accepted' \
                     ORDER BY asa.id DESC LIMIT 1) \
                  END \
                ) AS avatar_attachment_id, \
                src.exchanges_count, src.price_to_be_returned, src.exchange_bound_type \
         FROM ( \
           SELECT et.transactable_id AS tx_id, et.entity_id, et.id AS et_id, \
                  et.exchanges_count, et.price_to_be_returned, \
                  (SELECT ex.bound_type FROM exchanges ex WHERE ex.entity_transaction_id = et.id ORDER BY ex.number ASC, ex.id ASC LIMIT 1) AS exchange_bound_type \
           FROM entity_transactions et \
           WHERE et.transactable_type = $2 AND et.transactable_id = ANY($1) \
           UNION ALL \
           SELECT li.transactable_id AS tx_id, et.entity_id, et.id AS et_id, \
                  et.exchanges_count, et.price_to_be_returned, \
                  (SELECT ex.bound_type FROM exchanges ex WHERE ex.entity_transaction_id = et.id ORDER BY ex.number ASC, ex.id ASC LIMIT 1) AS exchange_bound_type \
           FROM entity_transactions et \
           INNER JOIN line_items li ON et.transactable_type = 'LineItem' AND et.transactable_id = li.id \
           WHERE li.transactable_type = $2 AND li.transactable_id = ANY($1) \
         ) src \
         INNER JOIN entities e ON e.id = src.entity_id \
         ORDER BY src.tx_id ASC, e.id ASC, src.exchanges_count DESC, src.et_id ASC",
    )
    .bind(tx_ids)
    .bind(owner_type)
    .fetch_all(pool)
    .await?;

    for r in ent_rows {
        entities_by_tx
            .entry(r.transactable_id)
            .or_default()
            .push(TxEntityChip {
                id: r.id,
                entity_name: r.entity_name,
                avatar_name: r.avatar_name,
                avatar_attachment_id: r.avatar_attachment_id,
                exchanges_count: r.exchanges_count,
                price_to_be_returned: Cents::from(r.price_to_be_returned),
                exchange_bound_type: r.exchange_bound_type,
            });
    }
    for ents in entities_by_tx.values_mut() {
        ents.sort_by(|a, b| a.entity_name.cmp(&b.entity_name).then_with(|| a.id.cmp(&b.id)));
    }

    Ok((categories_by_tx, entities_by_tx))
}

pub async fn fetch_card_allocations_for_tx_ids(
    pool: &PgPool,
    card_transaction_ids: &[i64],
) -> Result<
    (
        HashMap<i64, Vec<TxCategoryChip>>,
        HashMap<i64, Vec<TxEntityChip>>,
    ),
    DbError,
> {
    fetch_allocations_for_tx_ids(pool, "CardTransaction", card_transaction_ids).await
}

#[allow(clippy::too_many_lines)]
pub async fn fetch_line_items_and_attachments_for_tx_ids(
    pool: &PgPool,
    owner_type: &str,
    tx_ids: &[i64],
) -> Result<(HashMap<i64, Vec<TxLineItemChip>>, HashMap<i64, usize>), DbError> {
    let mut line_items_by_tx: HashMap<i64, Vec<TxLineItemChip>> = HashMap::new();
    let mut attachments_count_by_tx: HashMap<i64, usize> = HashMap::new();

    if tx_ids.is_empty() {
        return Ok((line_items_by_tx, attachments_count_by_tx));
    }

    let item_rows = sqlx::query_as::<_, LineItemIndexDbRow>(
        "SELECT id, transactable_id AS tx_id, description, comment, price, \
                COALESCE(item_kind, 'product') AS item_kind \
         FROM line_items \
         WHERE transactable_type = $2 AND transactable_id = ANY($1) \
         ORDER BY CASE WHEN item_kind = 'discount' THEN 0 ELSE 1 END, id ASC",
    )
    .bind(tx_ids)
    .bind(owner_type)
    .fetch_all(pool)
    .await?;

    let item_ids: Vec<i64> = item_rows.iter().map(|r| r.id).collect();
    let mut li_cat_map: HashMap<i64, TxCategoryChip> = HashMap::new();
    let mut li_ent_map: HashMap<i64, TxEntityChip> = HashMap::new();

    if !item_ids.is_empty() {
        let li_cats = sqlx::query_as::<_, CatChipDbRow>(
            "SELECT DISTINCT ON (ct.transactable_id) \
                    ct.transactable_id, c.id, c.category_name, c.built_in, c.colour, \
                    c.text_colour_mode, c.text_colour, c.parent_category_id, \
                    parent.category_name AS parent_category_name, \
                    COALESCE(parent.built_in, false) AS parent_built_in \
             FROM category_transactions ct \
             INNER JOIN categories c ON c.id = ct.category_id \
             LEFT JOIN categories parent ON parent.id = c.parent_category_id \
             WHERE ct.transactable_type = 'LineItem' AND ct.transactable_id = ANY($1) \
             ORDER BY ct.transactable_id ASC, ct.id ASC",
        )
        .bind(&item_ids)
        .fetch_all(pool)
        .await?;
        for r in li_cats {
            li_cat_map.insert(r.transactable_id, cat_chip_from_row(r));
        }

        let li_ents = sqlx::query_as::<_, EntChipDbRow>(
            "SELECT DISTINCT ON (et.transactable_id) \
                    et.transactable_id, e.id, e.entity_name, e.avatar_name, \
                    COALESCE( \
                      (SELECT asa.id FROM active_storage_attachments asa \
                       WHERE asa.record_type = 'Entity' AND asa.record_id = e.id AND asa.name = 'avatar' \
                       ORDER BY asa.id DESC LIMIT 1), \
                      CASE WHEN e.avatar_name = 'default' AND e.friendship_id IS NOT NULL THEN \
                        (SELECT asa.id FROM friendships f \
                         INNER JOIN user_profiles up \
                           ON up.user_id = CASE WHEN f.user_id = e.user_id THEN f.friend_id ELSE f.user_id END \
                         INNER JOIN active_storage_attachments asa \
                           ON asa.record_type = 'UserProfile' AND asa.record_id = up.id AND asa.name = 'avatar' \
                         WHERE f.id = e.friendship_id AND f.state = 'accepted' \
                         ORDER BY asa.id DESC LIMIT 1) \
                      END \
                    ) AS avatar_attachment_id, \
                    et.exchanges_count, et.price_to_be_returned, \
                    (SELECT ex.bound_type FROM exchanges ex WHERE ex.entity_transaction_id = et.id ORDER BY ex.number ASC, ex.id ASC LIMIT 1) AS exchange_bound_type \
             FROM entity_transactions et \
             INNER JOIN entities e ON e.id = et.entity_id \
             WHERE et.transactable_type = 'LineItem' AND et.transactable_id = ANY($1) \
             ORDER BY et.transactable_id ASC, et.id ASC",
        )
        .bind(&item_ids)
        .fetch_all(pool)
        .await?;
        for r in li_ents {
            li_ent_map.insert(
                r.transactable_id,
                TxEntityChip {
                    id: r.id,
                    entity_name: r.entity_name,
                    avatar_name: r.avatar_name,
                    avatar_attachment_id: r.avatar_attachment_id,
                    exchanges_count: r.exchanges_count,
                    price_to_be_returned: Cents::from(r.price_to_be_returned),
                    exchange_bound_type: r.exchange_bound_type,
                },
            );
        }
    }

    for r in item_rows {
        line_items_by_tx
            .entry(r.tx_id)
            .or_default()
            .push(TxLineItemChip {
                id: r.id,
                description: r.description,
                comment: r.comment,
                price: Cents::from(r.price),
                item_kind: r.item_kind,
                category: li_cat_map.remove(&r.id),
                entity: li_ent_map.remove(&r.id),
            });
    }

    let att_counts = sqlx::query_as::<_, AttachmentCountDbRow>(
        "SELECT record_id, COUNT(*)::bigint AS cnt \
         FROM active_storage_attachments \
         WHERE record_type = $2 AND record_id = ANY($1) \
         GROUP BY record_id",
    )
    .bind(tx_ids)
    .bind(owner_type)
    .fetch_all(pool)
    .await?;

    for row in att_counts {
        attachments_count_by_tx.insert(row.record_id, usize::try_from(row.cnt).unwrap_or(0));
    }

    Ok((line_items_by_tx, attachments_count_by_tx))
}

async fn fetch_line_items_and_attachments(
    pool: &PgPool,
    card_transaction_ids: &[i64],
) -> Result<(HashMap<i64, Vec<TxLineItemChip>>, HashMap<i64, usize>), DbError> {
    fetch_line_items_and_attachments_for_tx_ids(pool, "CardTransaction", card_transaction_ids).await
}

fn installment_order_clause(sort: Option<&str>, direction: Option<&str>) -> &'static str {
    let desc = matches!(direction, Some(d) if d.eq_ignore_ascii_case("desc"));
    match (sort.unwrap_or("installment_date"), desc) {
        ("transaction_date", true) => "ORDER BY ct.date DESC, i.id DESC",
        ("transaction_date", false) => "ORDER BY ct.date ASC, i.id ASC",
        ("description", true) => "ORDER BY LOWER(ct.description) DESC, i.date DESC, i.id DESC",
        ("description", false) => "ORDER BY LOWER(ct.description) ASC, i.date ASC, i.id ASC",
        ("price", true) => "ORDER BY i.price DESC, i.date DESC, i.id DESC",
        ("price", false) => "ORDER BY i.price ASC, i.date ASC, i.id ASC",
        (_, true) => "ORDER BY i.date DESC, i.id DESC",
        (_, false) => "ORDER BY i.date ASC, i.id ASC",
    }
}

#[allow(clippy::too_many_lines)]
pub async fn list_card_installment_index(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &CardInstallmentIndexFilter,
) -> Result<CardInstallmentIndexResult, DbError> {
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    let cat_filter: Option<&[i64]> = if filter.category_ids.is_empty() {
        None
    } else {
        Some(&filter.category_ids)
    };
    let ent_filter: Option<&[i64]> = if filter.entity_ids.is_empty() {
        None
    } else {
        Some(&filter.entity_ids)
    };
    let tx_ids_filter: Option<&[i64]> = if filter.card_transaction_ids.is_empty() {
        None
    } else {
        Some(&filter.card_transaction_ids)
    };
    let bypass_period_filter = filter.all_month_years || tx_ids_filter.is_some();
    let from_ct_price = filter.from_ct_price.and_then(|c| cents_to_pg(c).ok());
    let to_ct_price = filter.to_ct_price.and_then(|c| cents_to_pg(c).ok());
    let from_price = filter.from_price.and_then(|c| cents_to_pg(c).ok());
    let to_price = filter.to_price.and_then(|c| cents_to_pg(c).ok());
    let exchange_bound = filter
        .exchange_bound_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_ascii_lowercase);

    let order_clause = installment_order_clause(filter.sort.as_deref(), filter.direction.as_deref());
    let sql = format!(
        "SELECT i.id AS installment_id, ct.id AS card_transaction_id, ct.user_card_id, \
                uc.user_card_name, ct.description, ct.comment, \
                i.date AS installment_date, ct.date AS transaction_date, \
                i.month, i.year, i.number, ct.card_installments_count, \
                i.price, ct.price AS transaction_price, \
                COALESCE(i.paid, false) AS paid, COALESCE(ct.paid, false) AS transaction_paid, \
                i.cash_transaction_id \
         FROM installments i \
         INNER JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         INNER JOIN user_cards uc ON uc.id = ct.user_card_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.user_id = $1 AND ct.context_id = $2 \
           AND ($3::bigint IS NULL OR ct.user_card_id = $3) \
           AND ($4::boolean IS NULL OR COALESCE(i.paid, false) = $4) \
           AND ($5::text IS NULL OR unaccent(ct.description) ILIKE unaccent($5) OR unaccent(COALESCE(ct.comment, '')) ILIKE unaccent($5)) \
           AND ($6::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM category_transactions ctx \
             LEFT JOIN categories cat ON cat.id = ctx.category_id \
             LEFT JOIN line_items li_cat ON ctx.transactable_type = 'LineItem' AND ctx.transactable_id = li_cat.id \
             WHERE ((ctx.transactable_type = 'CardTransaction' AND ctx.transactable_id = ct.id) \
                    OR (li_cat.transactable_type = 'CardTransaction' AND li_cat.transactable_id = ct.id)) \
               AND (ctx.category_id = ANY($6) OR cat.parent_category_id = ANY($6)) \
           )) \
           AND ($7::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM entity_transactions etx \
             LEFT JOIN line_items li_ent ON etx.transactable_type = 'LineItem' AND etx.transactable_id = li_ent.id \
             WHERE ((etx.transactable_type = 'CardTransaction' AND etx.transactable_id = ct.id) \
                    OR (li_ent.transactable_type = 'CardTransaction' AND li_ent.transactable_id = ct.id)) \
               AND etx.entity_id = ANY($7) \
           )) \
           AND ($8::integer IS NULL OR ct.price >= $8) \
           AND ($9::integer IS NULL OR ct.price <= $9) \
           AND ($10::integer IS NULL OR i.price >= $10) \
           AND ($11::integer IS NULL OR i.price <= $11) \
           AND ($12::integer IS NULL OR ct.card_installments_count >= $12) \
           AND ($13::integer IS NULL OR ct.card_installments_count <= $13) \
           AND ($14::text IS NULL OR ( \
             ($14 = 'bound' AND EXISTS ( \
               SELECT 1 FROM entity_transactions etb \
               LEFT JOIN line_items li_b ON etb.transactable_type = 'LineItem' AND etb.transactable_id = li_b.id \
               WHERE ((etb.transactable_type = 'CardTransaction' AND etb.transactable_id = ct.id) \
                      OR (li_b.transactable_type = 'CardTransaction' AND li_b.transactable_id = ct.id)) \
                 AND etb.exchanges_count > 0 \
             )) \
             OR ($14 = 'unbound' AND NOT EXISTS ( \
               SELECT 1 FROM entity_transactions etb \
               LEFT JOIN line_items li_b ON etb.transactable_type = 'LineItem' AND etb.transactable_id = li_b.id \
               WHERE ((etb.transactable_type = 'CardTransaction' AND etb.transactable_id = ct.id) \
                      OR (li_b.transactable_type = 'CardTransaction' AND li_b.transactable_id = ct.id)) \
                 AND etb.exchanges_count > 0 \
             )) \
           )) \
           AND ($15::bigint[] IS NULL OR ct.id = ANY($15)) \
         {order_clause}"
    );

    let all_matching = sqlx::query_as::<_, CardInstallmentIndexRow>(&sql)
        .bind(user_id)
        .bind(context_id)
        .bind(filter.user_card_id)
        .bind(filter.paid)
        .bind(search_pattern)
        .bind(cat_filter)
        .bind(ent_filter)
        .bind(from_ct_price)
        .bind(to_ct_price)
        .bind(from_price)
        .bind(to_price)
        .bind(filter.from_installments_count)
        .bind(filter.to_installments_count)
        .bind(exchange_bound)
        .bind(tx_ids_filter)
        .fetch_all(pool)
        .await?;

    let mut counts_map: BTreeMap<i32, MonthYearCount> = BTreeMap::new();
    let mut years_set: BTreeSet<i32> = BTreeSet::new();
    for row in &all_matching {
        let my = row.year * 100 + row.month;
        years_set.insert(row.year);
        let entry = counts_map.entry(my).or_insert(MonthYearCount {
            year: row.year,
            month: row.month,
            month_year: my,
            count: 0,
            total_cents: Cents::ZERO,
        });
        entry.count += 1;
        entry.total_cents = Cents::new(entry.total_cents.as_i64() + i64::from(row.price));
    }

    let card_record = if let Some(uc_id) = filter.user_card_id {
        fetch_owned_card(pool, user_id, uc_id).await?
    } else {
        None
    };

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let default_month_year = compute_default_month_year(
        pool,
        context_id,
        card_record.as_ref(),
        &all_matching,
        today,
    )
    .await?;

    let mut active_month_years = if bypass_period_filter {
        Vec::new()
    } else if !filter.month_years.is_empty() {
        filter.month_years.clone()
    } else if filter.year.is_some() || filter.month.is_some() {
        Vec::new()
    } else {
        default_month_year.into_iter().collect()
    };
    active_month_years.sort_unstable();
    active_month_years.dedup();

    let month_year_set: BTreeSet<i32> = active_month_years.iter().copied().collect();
    let visible_rows: Vec<CardInstallmentIndexRow> = all_matching
        .into_iter()
        .filter(|row| {
            let my = row.year * 100 + row.month;
            if bypass_period_filter {
                return true;
            }
            if !month_year_set.is_empty() {
                return month_year_set.contains(&my);
            }
            if let Some(m) = filter.month {
                if row.month != m {
                    return false;
                }
                if let Some(y) = filter.year {
                    return row.year == y;
                }
            } else if let Some(y) = filter.year {
                return row.year == y;
            }
            true
        })
        .collect();

    let total_sum: i64 = visible_rows.iter().map(|r| i64::from(r.price)).sum();
    let total_filtered_cents = Cents::new(total_sum);
    let tx_ids: Vec<i64> = visible_rows
        .iter()
        .map(|r| r.card_transaction_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let (categories_by_tx, entities_by_tx) =
        fetch_card_allocations_for_tx_ids(pool, &tx_ids).await?;
    let (line_items_by_tx, attachments_count_by_tx) =
        fetch_line_items_and_attachments(pool, &tx_ids).await?;

    let mut pay_in_advance_windows = Vec::new();
    if let Some(ref card) = card_record
        && card.card_kind == "credit"
    {
        let uc_id = card.id;
        let visible_periods: BTreeSet<(i32, i32)> =
            visible_rows.iter().map(|r| (r.year, r.month)).collect();
        if !visible_periods.is_empty() {
            let refs = sqlx::query_as::<_, ReferenceRecord>(
                r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
                   FROM "references"
                   WHERE context_id = $1 AND user_card_id = $2"#,
            )
            .bind(context_id)
            .bind(uc_id)
            .fetch_all(pool)
            .await?;

            let ref_by_period: HashMap<(i32, i32), ReferenceRecord> =
                refs.into_iter().map(|r| ((r.year, r.month), r)).collect();
            let cash_ids: Vec<i64> = visible_rows
                .iter()
                .filter_map(|r| r.cash_transaction_id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let paid_cash_ids: BTreeSet<i64> = if cash_ids.is_empty() {
                BTreeSet::new()
            } else {
                sqlx::query_scalar::<_, i64>(
                    "SELECT id FROM cash_transactions WHERE id = ANY($1) AND COALESCE(paid, false) = true",
                )
                .bind(&cash_ids)
                .fetch_all(pool)
                .await?
                .into_iter()
                .collect()
            };

            let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
            for (year, month) in visible_periods {
                let period_rows_paid = visible_rows
                    .iter()
                    .find(|r| r.year == year && r.month == month)
                    .and_then(|r| r.cash_transaction_id)
                    .is_some_and(|cid| paid_cash_ids.contains(&cid));

                if period_rows_paid {
                    continue;
                }

                let (prev_y, prev_m) = if month == 1 {
                    (year - 1, 12)
                } else {
                    (year, month - 1)
                };
                let min_date = ref_by_period
                    .get(&(prev_y, prev_m))
                    .map(|r| r.reference_closing_date);
                let max_date = ref_by_period
                    .get(&(year, month))
                    .map(|r| r.reference_date);
                let available = min_date.is_some() || max_date.is_some();
                if available {
                    let in_window = min_date.is_none_or(|mn| today >= mn)
                        && max_date.is_none_or(|mx| today <= mx);
                    let default_date = if in_window {
                        Some(today)
                    } else {
                        max_date.or(min_date)
                    };
                    pay_in_advance_windows.push(PayInAdvanceWindow {
                        year,
                        month,
                        month_year: year * 100 + month,
                        available: true,
                        min_date,
                        max_date,
                        default_date,
                    });
                }
            }
        }
    }

    Ok(CardInstallmentIndexResult {
        rows: visible_rows,
        categories_by_tx,
        entities_by_tx,
        line_items_by_tx,
        attachments_count_by_tx,
        month_year_counts: counts_map.into_values().collect(),
        available_years: years_set.into_iter().collect(),
        default_month_year,
        active_month_years,
        pay_in_advance_windows,
        total_filtered_cents,
    })
}

async fn compute_default_month_year(
    pool: &PgPool,
    context_id: i64,
    user_card: Option<&UserCardRecord>,
    all_matching: &[CardInstallmentIndexRow],
    today: NaiveDate,
) -> Result<Option<i32>, DbError> {
    if all_matching.is_empty() {
        return Ok(None);
    }
    let today_my = today.year() * 100 + i32::try_from(today.month()).unwrap_or(1);
    let max_my = all_matching
        .iter()
        .map(|r| r.year * 100 + r.month)
        .max()
        .unwrap_or(today_my);

    if let Some(card) = user_card {
        if card.card_kind == "prepaid" || card.card_kind == "debit" {
            return Ok(Some(max_my));
        }

        if max_my > today_my {
            let refs = sqlx::query_as::<_, ReferenceRecord>(
                r#"SELECT id, user_card_id, context_id, month, year, reference_closing_date, reference_date
                   FROM "references"
                   WHERE context_id = $1 AND user_card_id = $2
                   ORDER BY reference_date ASC"#,
            )
            .bind(context_id)
            .bind(card.id)
            .fetch_all(pool)
            .await?;

            let unpaid_periods: BTreeSet<(i32, i32)> = all_matching
                .iter()
                .filter(|r| !r.paid)
                .map(|r| (r.year, r.month))
                .collect();

            let days_until = i64::from(card.days_until_due_date.unwrap_or(0));
            if let Some(shifted) = refs.iter().find(|r| {
                if r.reference_date < today || !unpaid_periods.contains(&(r.year, r.month)) {
                    return false;
                }
                let expected_closing = r.reference_date - chrono::Duration::days(days_until);
                let expected_month_start = expected_closing.with_day(1).unwrap_or(expected_closing);
                r.reference_closing_date < expected_month_start
            }) {
                return Ok(Some(shifted.year * 100 + shifted.month));
            }

            if let Some(next_ref) = refs
                .iter()
                .filter(|r| r.reference_closing_date > today)
                .min_by_key(|r| r.reference_closing_date)
            {
                return Ok(Some(next_ref.year * 100 + next_ref.month));
            }
        }
    }

    Ok(Some(today_my.min(max_my)))
}

#[allow(clippy::too_many_lines)]
pub async fn pay_card_in_advance(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: PayCardInAdvanceInput,
) -> Result<Result<(CardTransactionRecord, Vec<CardInstallmentRecord>), CardTxError>, DbError> {
    if input.price <= Cents::ZERO {
        return Ok(Err(CardTxError::InvalidPrice));
    }
    let Ok(price_i32) = cents_to_pg(input.price) else {
        return Ok(Err(CardTxError::InvalidPrice));
    };
    if !(1..=12).contains(&input.month) || input.year < 1900 {
        return Ok(Err(CardTxError::InvalidPaymentWindow));
    }

    let Some(card) = fetch_owned_card(pool, user_id, input.user_card_id).await? else {
        return Ok(Err(CardTxError::UserCardNotOwned));
    };
    if card.card_kind != "credit" {
        return Ok(Err(CardTxError::NoncreditCardAdvance));
    }

    let (prev_year, prev_month) = if input.month == 1 {
        (input.year - 1, 12)
    } else {
        (input.year, input.month - 1)
    };
    let prev_closing: Option<NaiveDate> = sqlx::query_scalar(
        r#"SELECT reference_closing_date FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4 LIMIT 1"#,
    )
    .bind(context_id)
    .bind(card.id)
    .bind(prev_month)
    .bind(prev_year)
    .fetch_optional(pool)
    .await?;

    let curr_due: Option<NaiveDate> = sqlx::query_scalar(
        r#"SELECT reference_date FROM "references"
           WHERE context_id = $1 AND user_card_id = $2 AND month = $3 AND year = $4 LIMIT 1"#,
    )
    .bind(context_id)
    .bind(card.id)
    .bind(input.month)
    .bind(input.year)
    .fetch_optional(pool)
    .await?;

    if prev_closing.is_none() && curr_due.is_none() {
        return Ok(Err(CardTxError::InvalidPaymentWindow));
    }
    if prev_closing.is_some_and(|mn| input.date < mn) || curr_due.is_some_and(|mx| input.date > mx)
    {
        return Ok(Err(CardTxError::InvalidPaymentWindow));
    }

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let local_time = input
        .time
        .unwrap_or_else(|| NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default());
    let payment_ts = brasilia_naive_to_utc_naive(input.date.and_time(local_time));
    let due_day = u32::try_from(card.due_date_day.unwrap_or(10)).unwrap_or(10);
    let fallback_due = curr_due.unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(input.year, u32::try_from(input.month).unwrap_or(1), due_day)
            .unwrap_or(input.date)
    });

    let mut tx = pool.begin().await?;
    let projection_cash_id = find_or_create_unpaid_projection_cash_tx(
        &mut tx,
        &card,
        context_id,
        input.month,
        input.year,
        fallback_due,
        today,
    )
    .await?;

    if cash_transaction_has_paid_history_tx(&mut tx, projection_cash_id).await? {
        return Ok(Err(CardTxError::PaidHistoryLocked));
    }

    let bill_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(ci.price), 0)::bigint \
         FROM installments ci \
         JOIN card_transactions ct ON ct.id = ci.card_transaction_id \
         WHERE ci.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 \
           AND ct.user_card_id = $2 \
           AND ci.month = $3 \
           AND ci.year = $4",
    )
    .bind(context_id)
    .bind(card.id)
    .bind(input.month)
    .bind(input.year)
    .fetch_one(&mut *tx)
    .await?;
    if bill_sum >= 0 || i64::from(price_i32) > -bill_sum {
        return Ok(Err(CardTxError::AdvanceExceedsBill));
    }

    let desc = format!(
        "CARD ADVANCE [ {} - {:02}/{} ]",
        card.user_card_name, input.month, input.year
    );
    let neg_price_i32 = -price_i32;

    let advance_cash_id: i64 = sqlx::query_scalar(
        "INSERT INTO cash_transactions \
            (user_id, context_id, user_card_id, description, comment, date, month, year, \
             starting_price, price, paid, imported, cash_transaction_type, cash_installments_count, \
             created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, '', $5, $6, $7, $8, $8, true, false, 'CardTransaction', 1, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(&desc)
    .bind(payment_ts)
    .bind(i32::try_from(input.date.month()).unwrap_or(1))
    .bind(input.date.year())
    .bind(neg_price_i32)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO installments \
            (installment_type, cash_transaction_id, number, date, month, year, \
             starting_price, price, paid, cash_installments_count, created_at, updated_at) \
         VALUES \
            ('CashInstallment', $1, 1, $2, $3, $4, $5, $5, true, 1, NOW(), NOW())",
    )
    .bind(advance_cash_id)
    .bind(payment_ts)
    .bind(i32::try_from(input.date.month()).unwrap_or(1))
    .bind(input.date.year())
    .bind(neg_price_i32)
    .execute(&mut *tx)
    .await?;

    let card_advance_cat_id = ensure_built_in_category_tx(&mut tx, user_id, "CARD ADVANCE").await?;
    let card_generic_ent_id = ensure_entity_tx(&mut tx, user_id, "CARD").await?;
    let card_name_ent_id = ensure_entity_tx(&mut tx, user_id, &card.user_card_name).await?;

    sqlx::query(
        "INSERT INTO category_transactions \
            (category_id, transactable_type, transactable_id, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, NOW(), NOW())",
    )
    .bind(card_advance_cat_id)
    .bind(advance_cash_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO entity_transactions \
            (entity_id, transactable_type, transactable_id, is_payer, status, price, \
             price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
         VALUES ($1, 'CashTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW())",
    )
    .bind(card_name_ent_id)
    .bind(advance_cash_id)
    .execute(&mut *tx)
    .await?;

    let parent = sqlx::query_as::<_, CardTransactionRecord>(
        "INSERT INTO card_transactions \
            (user_id, context_id, user_card_id, advance_cash_transaction_id, description, comment, \
             date, month, year, starting_price, price, paid, imported, card_installments_count, \
             created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, $5, '', $6, $7, $8, $9, $9, false, false, 1, NOW(), NOW()) \
         RETURNING id, user_id, context_id, user_card_id, description, comment, date, month, year, \
                   starting_price, price, paid, imported, card_installments_count",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(card.id)
    .bind(advance_cash_id)
    .bind(&desc)
    .bind(payment_ts)
    .bind(input.month)
    .bind(input.year)
    .bind(price_i32)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO installments \
            (installment_type, card_transaction_id, cash_transaction_id, number, date, \
             month, year, starting_price, price, paid, card_installments_count, created_at, updated_at) \
         VALUES \
            ('CardInstallment', $1, $2, 1, $3, $4, $5, $6, $6, false, 1, NOW(), NOW())",
    )
    .bind(parent.id)
    .bind(projection_cash_id)
    .bind(payment_ts)
    .bind(input.month)
    .bind(input.year)
    .bind(price_i32)
    .execute(&mut *tx)
    .await?;

    attach_card_allocations_tx(&mut tx, parent.id, &[card_advance_cat_id], &[card_generic_ent_id])
        .await?;
    refresh_projection_cash_transaction_tx(&mut tx, &card, projection_cash_id).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_user_card_counters_tx(&mut tx, card.id).await?;
    sync_card_tx_rollups_tx(&mut tx, user_id, parent.id, &[], &[]).await?;
    let after_graph = snapshot_card_tx_graph_tx(&mut tx, parent.id).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "create_card_transaction",
        &[],
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    let installments = fetch_installments_for_card_tx(pool, parent.id).await?;
    Ok(Ok((parent, installments)))
}

#[derive(Debug, Clone, FromRow)]
pub struct InvoiceCashSummaryRecord {
    pub id: i64,
    pub description: String,
    pub date: NaiveDateTime,
    pub month: i32,
    pub year: i32,
    pub price: i32,
    pub paid: Option<bool>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LinkedRecordRef {
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct TypedLinkedRecordRef {
    pub record_type: String,
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct CardTransactionLinksRecord {
    pub subscription: Option<LinkedRecordRef>,
    pub advance_cash_transaction: Option<LinkedRecordRef>,
    pub reference: Option<TypedLinkedRecordRef>,
    pub descendants: Vec<TypedLinkedRecordRef>,
}

#[derive(Debug, Clone, Default)]
pub struct CardTransactionShowExtras {
    pub invoice_cash_transactions: Vec<InvoiceCashSummaryRecord>,
    pub links: CardTransactionLinksRecord,
}

#[derive(Debug, Clone, FromRow)]
struct CardTransactionLinkKeysRow {
    subscription_id: Option<i64>,
    advance_cash_transaction_id: Option<i64>,
    reference_transactable_type: Option<String>,
    reference_transactable_id: Option<i64>,
}

pub async fn fetch_card_transaction_show_extras(
    pool: &PgPool,
    context_id: i64,
    card_transaction_id: i64,
    installment_cash_ids: &[i64],
) -> Result<CardTransactionShowExtras, DbError> {
    let unique_cash_ids: Vec<i64> = installment_cash_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let invoice_cash_transactions = if unique_cash_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as::<_, InvoiceCashSummaryRecord>(
            "SELECT id, description, date, month, year, price, paid \
             FROM cash_transactions \
             WHERE id = ANY($1) \
             ORDER BY year ASC, month ASC, date ASC, id ASC",
        )
        .bind(&unique_cash_ids)
        .fetch_all(pool)
        .await?
    };

    let links = fetch_card_transaction_links(pool, context_id, card_transaction_id).await?;

    Ok(CardTransactionShowExtras {
        invoice_cash_transactions,
        links,
    })
}

async fn fetch_card_transaction_links(
    pool: &PgPool,
    context_id: i64,
    card_transaction_id: i64,
) -> Result<CardTransactionLinksRecord, DbError> {

    let link_keys = sqlx::query_as::<_, CardTransactionLinkKeysRow>(
        "SELECT subscription_id, advance_cash_transaction_id, \
                reference_transactable_type, reference_transactable_id \
         FROM card_transactions \
         WHERE id = $1 AND context_id = $2",
    )
    .bind(card_transaction_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let mut links = CardTransactionLinksRecord::default();
    if let Some(keys) = link_keys {
        if let Some(sub_id) = keys.subscription_id {
            links.subscription = sqlx::query_as::<_, LinkedRecordRef>(
                "SELECT id, description FROM finance_subscriptions WHERE id = $1 AND context_id = $2",
            )
            .bind(sub_id)
            .bind(context_id)
            .fetch_optional(pool)
            .await?;
        }

        if let Some(adv_id) = keys.advance_cash_transaction_id {
            links.advance_cash_transaction = sqlx::query_as::<_, LinkedRecordRef>(
                "SELECT id, description FROM cash_transactions WHERE id = $1 AND context_id = $2",
            )
            .bind(adv_id)
            .bind(context_id)
            .fetch_optional(pool)
            .await?;
        }

        if let (Some(ref_type), Some(ref_id)) = (
            keys.reference_transactable_type.as_deref(),
            keys.reference_transactable_id,
        ) {
            let ref_query = match ref_type {
                "CashTransaction" => {
                    Some("SELECT id, description FROM cash_transactions WHERE id = $1 AND context_id = $2")
                }
                "CardTransaction" => {
                    Some("SELECT id, description FROM card_transactions WHERE id = $1 AND context_id = $2")
                }
                "Budget" => {
                    Some("SELECT id, description FROM budgets WHERE id = $1 AND context_id = $2")
                }
                _ => None,
            };
            if let Some(sql) = ref_query
                && let Some(found) = sqlx::query_as::<_, LinkedRecordRef>(sql)
                    .bind(ref_id)
                    .bind(context_id)
                    .fetch_optional(pool)
                    .await?
            {
                links.reference = Some(TypedLinkedRecordRef {
                    record_type: ref_type.to_owned(),
                    id: found.id,
                    description: found.description,
                });
            }
        }
    }

    let card_descendants = sqlx::query_as::<_, LinkedRecordRef>(
        "SELECT id, description FROM card_transactions \
         WHERE context_id = $1 AND reference_transactable_type = 'CardTransaction' AND reference_transactable_id = $2 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(context_id)
    .bind(card_transaction_id)
    .fetch_all(pool)
    .await?;

    let cash_descendants = sqlx::query_as::<_, LinkedRecordRef>(
        "SELECT id, description FROM cash_transactions \
         WHERE context_id = $1 AND reference_transactable_type = 'CardTransaction' AND reference_transactable_id = $2 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(context_id)
    .bind(card_transaction_id)
    .fetch_all(pool)
    .await?;

    for d in card_descendants {
        links.descendants.push(TypedLinkedRecordRef {
            record_type: "CardTransaction".to_owned(),
            id: d.id,
            description: d.description,
        });
    }
    for d in cash_descendants {
        links.descendants.push(TypedLinkedRecordRef {
            record_type: "CashTransaction".to_owned(),
            id: d.id,
            description: d.description,
        });
    }

    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_invoice_projection_strings_and_propagates_unpaid_card_dates() {
        assert_eq!(
            format_invoice_description("Nubank", 3, 2026),
            "CARD PAYMENT [ Nubank - MAR <26> ]"
        );
        assert_eq!(
            format_invoice_comment(-1000, -2500),
            "Upfront: -1000, Installments: -2500"
        );

        let installments = vec![
            CardInstallmentRecord {
                id: 1,
                card_transaction_id: Some(10),
                cash_transaction_id: Some(20),
                number: 1,
                date: NaiveDate::from_ymd_opt(2026, 1, 10)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                month: 2,
                year: 2026,
                starting_price: -500,
                price: -500,
                paid: Some(true),
                card_installments_count: Some(2),
            },
            CardInstallmentRecord {
                id: 2,
                card_transaction_id: Some(10),
                cash_transaction_id: Some(21),
                number: 2,
                date: NaiveDate::from_ymd_opt(2026, 2, 10)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                month: 3,
                year: 2026,
                starting_price: -500,
                price: -500,
                paid: Some(false),
                card_installments_count: Some(2),
            },
        ];

        let updates = compute_propagated_card_unpaid_dates(
            &installments,
            NaiveDate::from_ymd_opt(2026, 2, 20).unwrap(),
        );
        assert_eq!(
            updates,
            vec![(2, NaiveDate::from_ymd_opt(2026, 3, 20).unwrap())]
        );
    }
}
