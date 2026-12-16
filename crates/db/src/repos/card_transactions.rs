use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use finance_domain::{
    APP_TIMEZONE, CardKind, Cents, InstallmentSnapshot, add_months_clamped,
    calculate_reference_dates, can_destroy_with_history, can_edit_unpaid_future_installments,
    has_paid_history, split_installments,
};
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::cards_and_banks::{ReferenceRecord, UserCardRecord};
use crate::repos::cash_transactions::{
    default_paid_for_date, recalculate_context_balances_tx, validate_description,
};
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
pub struct CreateCardTransactionInput {
    pub user_card_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: NaiveDate,
    pub price: Cents,
    pub installments_count: u32,
    pub paid: Option<bool>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCardTransactionInput {
    pub user_card_id: Option<i64>,
    pub description: Option<String>,
    pub comment: Option<Option<String>>,
    pub date: Option<NaiveDate>,
    pub price: Option<Cents>,
    pub historical_correction_confirmation: bool,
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
    PaidHistoryLocked,
    PaidHistoryDateInvalid,
    PaidHistoryDestroyForbidden,
}

#[must_use]
pub fn format_invoice_description(card_name: &str, month: i32, year: i32) -> String {
    format!("CARD PAYMENT [ {card_name} - {month:02}/{year} ]")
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
           AND ($7::text IS NULL OR description ILIKE $7) \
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
    if card_kind != CardKind::Credit && input.installments_count != 1 {
        return Ok(Err(CardTxError::NoncreditSingleInstallment));
    }

    let Ok(plan) = split_installments(input.price, input.installments_count, input.date) else {
        return Ok(Err(CardTxError::InvalidInstallmentCount));
    };

    if let Err(err) = validate_card_allocations(pool, user_id, card_kind, &input).await? {
        return Ok(Err(err));
    }

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let count_i32 = i32::try_from(input.installments_count).unwrap_or(1);
    let tx_ts = input
        .date
        .and_hms_opt(12, 0, 0)
        .unwrap_or_else(|| input.date.and_hms_opt(0, 0, 0).unwrap_or_default());

    let mut tx = pool.begin().await?;
    let mut touched_cash_ids = BTreeSet::new();

    let scheduled = match build_initial_schedule(
        &mut tx,
        &card,
        card_kind,
        context_id,
        &plan,
        input.paid,
        today,
    )
    .await?
    {
        Ok(items) => items,
        Err(err) => return Ok(Err(err)),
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

    for cash_id in touched_cash_ids {
        refresh_projection_cash_transaction_tx(&mut tx, &card, cash_id).await?;
    }
    if card_kind == CardKind::Credit {
        recalculate_context_balances_tx(&mut tx, context_id).await?;
    }
    sync_user_card_counters_tx(&mut tx, card.id).await?;
    tx.commit().await?;

    let installments = fetch_installments_for_card_tx(pool, parent.id).await?;
    Ok(Ok((parent, installments)))
}

struct ScheduledCardInstallment {
    number: i32,
    date: NaiveDate,
    month: i32,
    year: i32,
    price: i32,
    paid: bool,
    reference_due_date: Option<NaiveDate>,
}

async fn build_initial_schedule(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card: &UserCardRecord,
    card_kind: CardKind,
    context_id: i64,
    plan: &[finance_domain::InstallmentPlanItem],
    explicit_paid: Option<bool>,
    today: NaiveDate,
) -> Result<Result<Vec<ScheduledCardInstallment>, CardTxError>, DbError> {
    let mut scheduled = Vec::with_capacity(plan.len());
    for item in plan {
        let inst_price = cents_to_pg(item.price).map_err(|_| DbError::InvalidPoolSetting {
            detail: "card installment price overflow",
        })?;
        let paid = default_paid_for_date(item.date, explicit_paid, today);

        if card_kind == CardKind::Credit {
            let reference = match find_or_create_reference_tx(tx, card, context_id, item.date).await?
            {
                Ok(r) => r,
                Err(err) => return Ok(Err(err)),
            };
            scheduled.push(ScheduledCardInstallment {
                number: i32::try_from(item.number).unwrap_or(1),
                date: item.date,
                month: reference.month,
                year: reference.year,
                price: inst_price,
                paid,
                reference_due_date: Some(reference.reference_date),
            });
        } else {
            scheduled.push(ScheduledCardInstallment {
                number: i32::try_from(item.number).unwrap_or(1),
                date: item.date,
                month: i32::try_from(item.date.month()).unwrap_or(1),
                year: item.date.year(),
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

        let inst_ts = item
            .date
            .and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| item.date.and_hms_opt(0, 0, 0).unwrap_or_default());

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
             VALUES ($1, 'CardTransaction', $2, NOW(), NOW())",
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
             VALUES ($1, 'CardTransaction', $2, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW())",
        )
        .bind(entity_id)
        .bind(card_transaction_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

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

    let snapshots: Vec<InstallmentSnapshot> = installments
        .iter()
        .map(|i| InstallmentSnapshot {
            date: i.date.date(),
            paid: i.paid.unwrap_or(false),
        })
        .collect();

    let (next_description, propagated) = match validate_card_update(
        &existing,
        &current_card,
        &target_card,
        &installments,
        &snapshots,
        &input,
    ) {
        Ok(v) => v,
        Err(err) => return Ok(Some(Err(err))),
    };

    let next_comment = input.comment.unwrap_or(existing.comment);
    let next_date = input.date.unwrap_or_else(|| existing.date.date());
    let next_date_ts = next_date
        .and_hms_opt(12, 0, 0)
        .unwrap_or(existing.date);

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let target_kind = CardKind::parse(&target_card.card_kind).unwrap_or(CardKind::Credit);

    let mut tx = pool.begin().await?;
    let mut touched_cash_ids: BTreeSet<i64> = installments
        .iter()
        .filter_map(|i| i.cash_transaction_id)
        .collect();

    if let Some(new_price) = input.price {
        let Ok(new_price_i32) = cents_to_pg(new_price) else {
            return Ok(Some(Err(CardTxError::InvalidPrice)));
        };
        if new_price_i32 != existing.price {
            resplit_card_installments_tx(
                &mut tx,
                existing.id,
                new_price,
                new_price_i32,
                next_date,
                &installments,
            )
            .await?;
        }
    }

    if let Err(err) = apply_card_date_and_projection_updates_tx(
        &mut tx,
        &installments,
        &propagated,
        &target_card,
        target_kind,
        context_id,
        input.user_card_id.is_some() && target_card.id != existing.user_card_id,
        input.historical_correction_confirmation,
        today,
        &mut touched_cash_ids,
    )
    .await?
    {
        return Ok(Some(Err(err)));
    }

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
        touched_cash_ids,
    )
    .await?;
    tx.commit().await?;

    let refreshed = find_card_transaction_with_installments(pool, user_id, context_id, id).await?;
    Ok(refreshed.map(Ok))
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
    touched_cash_ids: BTreeSet<i64>,
) -> Result<(), DbError> {
    let (next_month, next_year) =
        compute_parent_month_year_tx(tx, card_transaction_id, target_kind, next_date).await?;

    sqlx::query(
        "UPDATE card_transactions \
         SET user_card_id = $1, description = $2, comment = $3, date = $4, month = $5, year = $6, updated_at = NOW() \
         WHERE id = $7",
    )
    .bind(target_card_id)
    .bind(next_description)
    .bind(next_comment)
    .bind(next_date_ts)
    .bind(next_month)
    .bind(next_year)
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

    if paid_history && !input.historical_correction_confirmation {
        if let Some(price) = input.price {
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
    card_changed: bool,
    historical_correction_confirmation: bool,
    today: NaiveDate,
    touched_cash_ids: &mut BTreeSet<i64>,
) -> Result<Result<(), CardTxError>, DbError> {
    let date_map: std::collections::HashMap<i64, NaiveDate> = propagated.iter().copied().collect();

    for inst in installments {
        let maybe_new_date = date_map.get(&inst.id).copied();
        let is_paid = inst.paid.unwrap_or(false);

        if (is_paid || !card_changed) && maybe_new_date.is_none() {
            continue;
        }
        if is_paid && !historical_correction_confirmation {
            continue;
        }

        let eff_date = maybe_new_date.unwrap_or_else(|| inst.date.date());
        let inst_ts = eff_date
            .and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| eff_date.and_hms_opt(0, 0, 0).unwrap_or_default());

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

    if !historical_correction_confirmation {
        for &cash_id in &touched_cash_ids {
            if cash_transaction_has_paid_history_tx(&mut tx, cash_id).await? {
                return Ok(Some(Err(CardTxError::PaidHistoryDestroyForbidden)));
            }
        }
    }

    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "DELETE FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
    )
    .bind(parent.id)
    .execute(&mut *tx)
    .await?;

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

    for cash_id in touched_cash_ids {
        refresh_projection_cash_transaction_for_any_card_tx(&mut tx, cash_id).await?;
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    sync_user_card_counters_tx(&mut tx, parent.user_card_id).await?;
    tx.commit().await?;

    Ok(Some(Ok(())))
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
    let due_ts = due_date
        .and_hms_opt(23, 59, 59)
        .unwrap_or_else(|| due_date.and_hms_opt(12, 0, 0).unwrap_or_default());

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_invoice_projection_strings_and_propagates_unpaid_card_dates() {
        assert_eq!(
            format_invoice_description("Nubank", 3, 2026),
            "CARD PAYMENT [ Nubank - 03/2026 ]"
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
