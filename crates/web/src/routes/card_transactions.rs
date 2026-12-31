use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use finance_db::{
    CardInstallmentIndexFilter, CardInstallmentMutationInput, CardInstallmentRecord,
    CardTransactionFilter, CardTransactionLinksRecord, CardTransactionRecord,
    CardTransactionShowExtras, CardTxError, CreateCardTransactionInput, InvoiceCashSummaryRecord,
    LinkedRecordRef, PayCardInAdvanceInput, TxCategoryChip, TxEntityChip, TxLineItemChip,
    TypedLinkedRecordRef, UpdateCardTransactionInput, create_card_transaction,
    delete_card_transaction, fetch_card_allocations_for_tx_ids,
    fetch_card_transaction_show_extras, find_card_transaction_with_installments,
    list_card_installment_index, list_card_transactions, pay_card_in_advance,
    toggle_card_installment_paid, update_card_transaction,
};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListCardTransactionsQuery {
    pub user_card_id: Option<i64>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListCardInstallmentsQuery {
    pub user_card_id: Option<i64>,
    pub card_transaction_ids: Option<String>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Option<String>,
    pub all_month_years: Option<bool>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub category_id: Option<i64>,
    pub category_ids: Option<String>,
    pub entity_id: Option<i64>,
    pub entity_ids: Option<String>,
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

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct PayCardInAdvanceRequest {
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub month: i32,
    pub year: i32,
    pub date: String,
    pub price: Cents,
}

#[derive(Debug, Deserialize)]
pub struct DeleteCardTransactionQuery {
    #[serde(default)]
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CardInstallmentMutationRequest {
    #[ts(type = "number", optional)]
    pub id: Option<i64>,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCardTransactionRequest {
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub description: String,
    #[ts(optional)]
    pub comment: Option<String>,
    pub date: String,
    pub price: Cents,
    #[ts(optional)]
    pub installments_count: Option<u32>,
    #[ts(optional)]
    pub paid: Option<bool>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
    #[ts(optional)]
    pub reference_month_year: Option<String>,
    #[ts(optional)]
    pub installments: Option<Vec<CardInstallmentMutationRequest>>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateCardTransactionRequest {
    #[ts(type = "number", optional)]
    pub user_card_id: Option<i64>,
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub comment: Option<Option<String>>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    pub price: Option<Cents>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
    #[ts(optional)]
    pub installments: Option<Vec<CardInstallmentMutationRequest>>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardInstallmentDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number | null")]
    pub cash_transaction_id: Option<i64>,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub card_installments_count: Option<i32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub card_installments_count: i32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TxCategoryChipDto {
    #[ts(type = "number")]
    pub id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub colour: String,
    pub resolved_text_colour: String,
    #[ts(type = "number | null")]
    pub parent_category_id: Option<i64>,
    pub parent_category_name: Option<String>,
    pub parent_built_in: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TxEntityChipDto {
    #[ts(type = "number")]
    pub id: i64,
    pub entity_name: String,
    pub avatar_name: String,
    #[ts(type = "number | null")]
    pub avatar_attachment_id: Option<i64>,
    pub exchanges_count: i32,
    pub price_to_be_returned: Cents,
    pub exchange_bound_type: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardInstallmentIndexRowDto {
    #[ts(type = "number")]
    pub installment_id: i64,
    #[ts(type = "number")]
    pub card_transaction_id: i64,
    #[ts(type = "number")]
    pub user_card_id: i64,
    pub user_card_name: String,
    pub description: String,
    pub comment: Option<String>,
    pub installment_date: String,
    pub installment_time: String,
    pub transaction_date: String,
    pub month: i32,
    pub year: i32,
    pub number: i32,
    pub card_installments_count: i32,
    pub price: Cents,
    pub transaction_price: Cents,
    pub paid: bool,
    pub transaction_paid: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MonthYearCountDto {
    pub year: i32,
    pub month: i32,
    pub month_year: i32,
    #[ts(type = "number")]
    pub count: i64,
    pub total_cents: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PayInAdvanceWindowDto {
    pub year: i32,
    pub month: i32,
    pub month_year: i32,
    pub available: bool,
    pub min_date: Option<String>,
    pub max_date: Option<String>,
    pub default_date: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TxLineItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub price: Cents,
    pub item_kind: String,
    pub category: Option<TxCategoryChipDto>,
    pub entity: Option<TxEntityChipDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardInstallmentIndexItemDto {
    #[serde(flatten)]
    pub row: CardInstallmentIndexRowDto,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub line_items: Vec<TxLineItemDto>,
    pub attachments_count: usize,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardInstallmentIndexResponse {
    pub rows: Vec<CardInstallmentIndexItemDto>,
    pub month_year_counts: Vec<MonthYearCountDto>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub pay_in_advance_windows: Vec<PayInAdvanceWindowDto>,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct InvoiceCashSummaryDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
    pub paid: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LinkedRecordRefDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct TypedLinkedRecordRefDto {
    pub record_type: String,
    #[ts(type = "number")]
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Default, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionLinksDto {
    pub subscription: Option<LinkedRecordRefDto>,
    pub advance_cash_transaction: Option<LinkedRecordRefDto>,
    pub reference: Option<TypedLinkedRecordRefDto>,
    pub descendants: Vec<TypedLinkedRecordRefDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionDetailResponse {
    pub transaction: CardTransactionDto,
    pub installments: Vec<CardInstallmentDto>,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub invoice_cash_transactions: Vec<InvoiceCashSummaryDto>,
    pub links: CardTransactionLinksDto,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CardTransactionListResponse {
    pub transactions: Vec<CardTransactionDto>,
}

impl From<&CardTransactionRecord> for CardTransactionDto {
    fn from(r: &CardTransactionRecord) -> Self {
        Self {
            id: r.id,
            context_id: r.context_id,
            user_card_id: r.user_card_id,
            description: r.description.clone(),
            comment: r.comment.clone(),
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(r.date))
                .format("%Y-%m-%dT%H:%M")
                .to_string(),
            month: r.month,
            year: r.year,
            starting_price: Cents::from(r.starting_price),
            price: Cents::from(r.price),
            paid: r.paid.unwrap_or(false),
            card_installments_count: r.card_installments_count,
        }
    }
}

impl From<&CardInstallmentRecord> for CardInstallmentDto {
    fn from(i: &CardInstallmentRecord) -> Self {
        Self {
            id: i.id,
            cash_transaction_id: i.cash_transaction_id,
            number: i.number,
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(i.date))
                .format("%Y-%m-%dT%H:%M")
                .to_string(),
            month: i.month,
            year: i.year,
            starting_price: Cents::from(i.starting_price),
            price: Cents::from(i.price),
            paid: i.paid.unwrap_or(false),
            card_installments_count: i.card_installments_count,
        }
    }
}

impl From<&InvoiceCashSummaryRecord> for InvoiceCashSummaryDto {
    fn from(r: &InvoiceCashSummaryRecord) -> Self {
        Self {
            id: r.id,
            description: r.description.clone(),
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(r.date))
                .date_naive()
                .to_string(),
            month: r.month,
            year: r.year,
            price: Cents::from(r.price),
            paid: r.paid.unwrap_or(false),
        }
    }
}

impl From<&LinkedRecordRef> for LinkedRecordRefDto {
    fn from(r: &LinkedRecordRef) -> Self {
        Self {
            id: r.id,
            description: r.description.clone(),
        }
    }
}

impl From<&TypedLinkedRecordRef> for TypedLinkedRecordRefDto {
    fn from(r: &TypedLinkedRecordRef) -> Self {
        Self {
            record_type: r.record_type.clone(),
            id: r.id,
            description: r.description.clone(),
        }
    }
}

impl From<&CardTransactionLinksRecord> for CardTransactionLinksDto {
    fn from(r: &CardTransactionLinksRecord) -> Self {
        Self {
            subscription: r.subscription.as_ref().map(LinkedRecordRefDto::from),
            advance_cash_transaction: r
                .advance_cash_transaction
                .as_ref()
                .map(LinkedRecordRefDto::from),
            reference: r.reference.as_ref().map(TypedLinkedRecordRefDto::from),
            descendants: r
                .descendants
                .iter()
                .map(TypedLinkedRecordRefDto::from)
                .collect(),
        }
    }
}

fn build_detail_response(
    parent: &CardTransactionRecord,
    installments: &[CardInstallmentRecord],
    cats: &std::collections::HashMap<i64, Vec<TxCategoryChip>>,
    ents: &std::collections::HashMap<i64, Vec<TxEntityChip>>,
    extras: &CardTransactionShowExtras,
) -> CardTransactionDetailResponse {
    CardTransactionDetailResponse {
        categories: cats
            .get(&parent.id)
            .map_or_else(Vec::new, |v| v.iter().map(TxCategoryChipDto::from).collect()),
        entities: ents
            .get(&parent.id)
            .map_or_else(Vec::new, |v| v.iter().map(TxEntityChipDto::from).collect()),
        transaction: CardTransactionDto::from(parent),
        installments: installments.iter().map(CardInstallmentDto::from).collect(),
        invoice_cash_transactions: extras
            .invoice_cash_transactions
            .iter()
            .map(InvoiceCashSummaryDto::from)
            .collect(),
        links: CardTransactionLinksDto::from(&extras.links),
    }
}

impl From<&TxCategoryChip> for TxCategoryChipDto {
    fn from(c: &TxCategoryChip) -> Self {
        Self {
            id: c.id,
            category_name: c.category_name.clone(),
            built_in: c.built_in,
            colour: c.colour.clone(),
            resolved_text_colour: c.resolved_text_colour.clone(),
            parent_category_id: c.parent_category_id,
            parent_category_name: c.parent_category_name.clone(),
            parent_built_in: c.parent_built_in,
        }
    }
}

impl From<finance_db::MonthYearCount> for MonthYearCountDto {
    fn from(c: finance_db::MonthYearCount) -> Self {
        Self {
            year: c.year,
            month: c.month,
            month_year: c.month_year,
            count: c.count,
            total_cents: c.total_cents,
        }
    }
}

pub(crate) fn parse_csv_ids(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect()
}

impl From<&TxLineItemChip> for TxLineItemDto {
    fn from(li: &TxLineItemChip) -> Self {
        Self {
            id: li.id,
            description: li.description.clone(),
            comment: li.comment.clone(),
            price: li.price,
            item_kind: li.item_kind.clone(),
            category: li.category.as_ref().map(TxCategoryChipDto::from),
            entity: li.entity.as_ref().map(TxEntityChipDto::from),
        }
    }
}

impl From<&TxEntityChip> for TxEntityChipDto {
    fn from(e: &TxEntityChip) -> Self {
        Self {
            id: e.id,
            entity_name: e.entity_name.clone(),
            avatar_name: e.avatar_name.clone(),
            avatar_attachment_id: e.avatar_attachment_id,
            exchanges_count: e.exchanges_count,
            price_to_be_returned: e.price_to_be_returned,
            exchange_bound_type: e.exchange_bound_type.clone(),
        }
    }
}

fn parse_i64_csv(raw: Option<&str>, single: Option<i64>) -> Vec<i64> {
    let mut values: Vec<i64> = raw
        .into_iter()
        .flat_map(|s| s.split(','))
        .filter_map(|p| p.trim().parse::<i64>().ok())
        .collect();
    if let Some(id) = single
        && !values.contains(&id)
    {
        values.push(id);
    }
    values
}

fn parse_i32_csv(raw: Option<&str>) -> Vec<i32> {
    raw.into_iter()
        .flat_map(|s| s.split(','))
        .filter_map(|p| p.trim().parse::<i32>().ok())
        .collect()
}

fn parse_date(raw: &str) -> Result<NaiveDate, ApiError> {
    let trimmed = raw.trim();
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(d);
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Ok(dt.date());
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.date_naive());
    }
    Err(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        "invalid_date",
    ))
}

fn map_card_tx_error(err: CardTxError) -> ApiError {
    match err {
        CardTxError::UserCardNotOwned => ApiError::not_found("user_card"),
        CardTxError::CategoryNotOwned => ApiError::not_found("category"),
        CardTxError::EntityNotOwned => ApiError::not_found("entity"),
        other => {
            let key = match other {
                CardTxError::InvalidDescription => "invalid_description",
                CardTxError::InvalidInstallmentCount => "invalid_installment_count",
                CardTxError::InvalidPrice => "invalid_price",
                CardTxError::CreditCardFieldsMissing => "credit_fields_required",
                CardTxError::NoncreditSingleInstallment => "noncredit_single_installment",
                CardTxError::CrossKindCardChange => "cross_kind_card_change",
                CardTxError::NoncreditCardAdvance => "noncredit_card_advance",
                CardTxError::InvalidPaymentWindow => "card_advance_invalid_payment_window",
                CardTxError::PaidHistoryLocked => "paid_history_locked",
                CardTxError::PaidHistoryDateInvalid => "paid_history_date_invalid",
                CardTxError::PaidHistoryDestroyForbidden => "paid_history_destroy_forbidden",
                CardTxError::AdvanceExceedsBill => "card_advance_exceeds_bill",
                CardTxError::UserCardNotOwned
                | CardTxError::CategoryNotOwned
                | CardTxError::EntityNotOwned => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCardTransactionsQuery>,
) -> Result<Json<CardTransactionListResponse>, ApiError> {
    let filter = CardTransactionFilter {
        user_card_id: query.user_card_id,
        year: query.year,
        month: query.month,
        paid: query.paid,
        search: query.search,
        category_id: query.category_id,
        entity_id: query.entity_id,
    };

    let rows = list_card_transactions(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(CardTransactionListResponse {
        transactions: rows.iter().map(CardTransactionDto::from).collect(),
    }))
}

pub async fn installments_index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCardInstallmentsQuery>,
) -> Result<Json<CardInstallmentIndexResponse>, ApiError> {
    let filter = CardInstallmentIndexFilter {
        user_card_id: query.user_card_id,
        card_transaction_ids: parse_i64_csv(query.card_transaction_ids.as_deref(), None),
        year: query.year,
        month: query.month,
        month_years: parse_i32_csv(query.month_years.as_deref()),
        all_month_years: query.all_month_years.unwrap_or(false),
        paid: query.paid,
        search: query.search,
        category_ids: parse_i64_csv(query.category_ids.as_deref(), query.category_id),
        entity_ids: parse_i64_csv(query.entity_ids.as_deref(), query.entity_id),
        from_ct_price: query.from_ct_price,
        to_ct_price: query.to_ct_price,
        from_price: query.from_price,
        to_price: query.to_price,
        from_installments_count: query.from_installments_count,
        to_installments_count: query.to_installments_count,
        exchange_bound_type: query.exchange_bound_type,
        sort: query.sort,
        direction: query.direction,
    };

    let result =
        list_card_installment_index(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(build_installment_index_response(result)))
}

fn build_installment_index_response(
    result: finance_db::CardInstallmentIndexResult,
) -> CardInstallmentIndexResponse {
    let rows = result
        .rows
        .iter()
        .map(|r| {
            let categories = result
                .categories_by_tx
                .get(&r.card_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxCategoryChipDto::from).collect());
            let entities = result
                .entities_by_tx
                .get(&r.card_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxEntityChipDto::from).collect());
            let line_items = result
                .line_items_by_tx
                .get(&r.card_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxLineItemDto::from).collect());
            let attachments_count = result
                .attachments_count_by_tx
                .get(&r.card_transaction_id)
                .copied()
                .unwrap_or(0);
            let inst_brt =
                finance_domain::to_brasilia(finance_domain::utc_from_naive(r.installment_date));
            let tx_brt =
                finance_domain::to_brasilia(finance_domain::utc_from_naive(r.transaction_date));
            CardInstallmentIndexItemDto {
                row: CardInstallmentIndexRowDto {
                    installment_id: r.installment_id,
                    card_transaction_id: r.card_transaction_id,
                    user_card_id: r.user_card_id,
                    user_card_name: r.user_card_name.clone(),
                    description: r.description.clone(),
                    comment: r.comment.clone(),
                    installment_date: inst_brt.date_naive().to_string(),
                    installment_time: inst_brt.format("%H:%M").to_string(),
                    transaction_date: tx_brt.date_naive().to_string(),
                    month: r.month,
                    year: r.year,
                    number: r.number,
                    card_installments_count: r.card_installments_count,
                    price: Cents::from(r.price),
                    transaction_price: Cents::from(r.transaction_price),
                    paid: r.paid,
                    transaction_paid: r.transaction_paid,
                },
                categories,
                entities,
                line_items,
                attachments_count,
            }
        })
        .collect();

    CardInstallmentIndexResponse {
        rows,
        month_year_counts: result
            .month_year_counts
            .iter()
            .map(|c| MonthYearCountDto {
                year: c.year,
                month: c.month,
                month_year: c.month_year,
                count: c.count,
                total_cents: c.total_cents,
            })
            .collect(),
        available_years: result.available_years,
        default_month_year: result.default_month_year,
        active_month_years: result.active_month_years,
        pay_in_advance_windows: result
            .pay_in_advance_windows
            .iter()
            .map(|w| PayInAdvanceWindowDto {
                year: w.year,
                month: w.month,
                month_year: w.month_year,
                available: w.available,
                min_date: w.min_date.map(|d| d.to_string()),
                max_date: w.max_date.map(|d| d.to_string()),
                default_date: w.default_date.map(|d| d.to_string()),
            })
            .collect(),
        total_filtered_cents: result.total_filtered_cents,
    }
}

fn parse_date_and_optional_time(raw: &str) -> Result<(NaiveDate, Option<NaiveTime>), ApiError> {
    let trimmed = raw.trim();
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Ok((dt.date(), Some(dt.time())));
        }
    }
    let date = parse_date(trimmed)?;
    Ok((date, None))
}

fn parse_custom_installments(
    raw: Option<Vec<CardInstallmentMutationRequest>>,
) -> Result<Option<Vec<CardInstallmentMutationInput>>, ApiError> {
    let Some(items) = raw else {
        return Ok(None);
    };
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let (date, time) = parse_date_and_optional_time(&item.date)?;
        if !(1..=12).contains(&item.month) {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_installment_month",
            ));
        }
        parsed.push(CardInstallmentMutationInput {
            id: item.id,
            number: item.number,
            date,
            time,
            month: item.month,
            year: item.year,
            price: item.price,
        });
    }
    Ok(Some(parsed))
}

pub async fn pay_in_advance(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<PayCardInAdvanceRequest>,
) -> Result<(StatusCode, Json<CardTransactionDetailResponse>), ApiError> {
    active.ensure_writable()?;
    let (date, time) = parse_date_and_optional_time(&payload.date)?;
    let payment_dt = date.and_time(time.unwrap_or_default());
    let max_allowed = finance_domain::now_brasilia().naive_local() + Duration::hours(6);
    if payment_dt > max_allowed {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "card_advance_future_date",
        ));
    }

    let (parent, installments) = pay_card_in_advance(
        &state.db,
        active.user_id,
        active.id(),
        PayCardInAdvanceInput {
            user_card_id: payload.user_card_id,
            month: payload.month,
            year: payload.year,
            date,
            time,
            price: payload.price,
        },
    )
    .await?
    .map_err(map_card_tx_error)?;

    let (cats, ents) = fetch_card_allocations_for_tx_ids(&state.db, &[parent.id]).await?;
    let tx_id = parent.id;
    let body = build_detail_response(
        &parent,
        &installments,
        &cats,
        &ents,
        &CardTransactionShowExtras::default(),
    );
    broadcast_card_changed(&state, active.user_id, Some(tx_id)).await;
    Ok((StatusCode::CREATED, Json(body)))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    let (parent, installments) =
        find_card_transaction_with_installments(&state.db, active.user_id, active.id(), id)
            .await?
            .ok_or_else(|| ApiError::not_found("card_transaction"))?;

    let (cats, ents) = fetch_card_allocations_for_tx_ids(&state.db, &[parent.id]).await?;
    let cash_ids: Vec<i64> = installments
        .iter()
        .filter_map(|inst| inst.cash_transaction_id)
        .collect();
    let extras =
        fetch_card_transaction_show_extras(&state.db, active.id(), parent.id, &cash_ids).await?;
    Ok(Json(build_detail_response(
        &parent,
        &installments,
        &cats,
        &ents,
        &extras,
    )))
}

async fn affected_card_friend_user_ids(
    state: &AppState,
    actor_user_id: i64,
    tx_id: Option<i64>,
) -> Vec<i64> {
    let mut ids = vec![actor_user_id];
    let friends: Result<Vec<i64>, _> = if let Some(id) = tx_id {
        sqlx::query_scalar(
            "SELECT DISTINCT CASE WHEN f.user_id = $1 THEN f.friend_id ELSE f.user_id END \
             FROM entity_transactions et \
             INNER JOIN entities e ON e.id = et.entity_id \
             INNER JOIN friendships f ON f.id = e.friendship_id \
             WHERE et.transactable_type = 'CardTransaction' AND et.transactable_id = $2 \
               AND f.state = 'accepted'",
        )
        .bind(actor_user_id)
        .bind(id)
        .fetch_all(&state.db)
        .await
    } else {
        sqlx::query_scalar(
            "SELECT DISTINCT CASE WHEN f.user_id = $1 THEN f.friend_id ELSE f.user_id END \
             FROM friendships f \
             WHERE f.state = 'accepted' AND (f.user_id = $1 OR f.friend_id = $1)",
        )
        .bind(actor_user_id)
        .fetch_all(&state.db)
        .await
    };
    if let Ok(extra) = friends {
        for uid in extra {
            if !ids.contains(&uid) {
                ids.push(uid);
            }
        }
    }
    ids
}

async fn broadcast_card_changed(state: &AppState, actor_user_id: i64, tx_id: Option<i64>) {
    let recipients = affected_card_friend_user_ids(state, actor_user_id, tx_id).await;
    state.publish_user_invalidation("card_changed", recipients);
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCardTransactionRequest>,
) -> Result<(StatusCode, Json<CardTransactionDetailResponse>), ApiError> {
    active.ensure_writable()?;
    let (date, time) = parse_date_and_optional_time(&payload.date)?;
    let reference_month_year = payload.reference_month_year.as_deref().and_then(|raw| {
        let (y_s, m_s) = raw.trim().split_once('-')?;
        let y = y_s.parse::<i32>().ok()?;
        let m = m_s.parse::<i32>().ok()?;
        if (1..=12).contains(&m) {
            Some((y, m))
        } else {
            None
        }
    });

    let custom_installments = parse_custom_installments(payload.installments)?;

    let (parent, installments) = create_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        CreateCardTransactionInput {
            user_card_id: payload.user_card_id,
            description: payload.description,
            comment: payload.comment,
            date,
            time,
            price: payload.price,
            installments_count: payload.installments_count.unwrap_or(1),
            paid: payload.paid,
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
            reference_month_year,
            custom_installments,
        },
    )
    .await?
    .map_err(map_card_tx_error)?;

    let (cats, ents) = fetch_card_allocations_for_tx_ids(&state.db, &[parent.id]).await?;
    let tx_id = parent.id;
    let body = build_detail_response(
        &parent,
        &installments,
        &cats,
        &ents,
        &CardTransactionShowExtras::default(),
    );
    broadcast_card_changed(&state, active.user_id, Some(tx_id)).await;
    Ok((StatusCode::CREATED, Json(body)))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateCardTransactionRequest>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (date, time) = match payload.date {
        Some(raw) => {
            let (d, t) = parse_date_and_optional_time(&raw)?;
            (Some(d), t)
        }
        None => (None, None),
    };

    let custom_installments = parse_custom_installments(payload.installments)?;

    let (parent, installments) = update_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateCardTransactionInput {
            user_card_id: payload.user_card_id,
            description: payload.description,
            comment: payload.comment,
            date,
            time,
            price: payload.price,
            category_ids: payload.category_ids,
            entity_ids: payload.entity_ids,
            historical_correction_confirmation: payload
                .historical_correction_confirmation
                .unwrap_or(false),
            custom_installments,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("card_transaction"))?
    .map_err(map_card_tx_error)?;

    let (cats, ents) = fetch_card_allocations_for_tx_ids(&state.db, &[parent.id]).await?;
    let tx_id = parent.id;
    let body = build_detail_response(
        &parent,
        &installments,
        &cats,
        &ents,
        &CardTransactionShowExtras::default(),
    );
    broadcast_card_changed(&state, active.user_id, Some(tx_id)).await;
    Ok(Json(body))
}

pub async fn toggle_installment_paid(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((id, inst_id)): Path<(i64, i64)>,
) -> Result<Json<CardTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (parent, installments) =
        toggle_card_installment_paid(&state.db, active.user_id, active.id(), id, inst_id)
            .await?
            .ok_or_else(|| ApiError::not_found("card_installment"))?;

    let (cats, ents) = fetch_card_allocations_for_tx_ids(&state.db, &[parent.id]).await?;
    let tx_id = parent.id;
    let body = build_detail_response(
        &parent,
        &installments,
        &cats,
        &ents,
        &CardTransactionShowExtras::default(),
    );
    broadcast_card_changed(&state, active.user_id, Some(tx_id)).await;
    Ok(Json(body))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Query(query): Query<DeleteCardTransactionQuery>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;

    let pre_recipients = affected_card_friend_user_ids(&state, active.user_id, Some(id)).await;
    delete_card_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        query.historical_correction_confirmation,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("card_transaction"))?
    .map_err(map_card_tx_error)?;

    state.publish_user_invalidation("card_changed", pre_recipients);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_card_tx_errors_and_dates() {
        assert!(parse_date("2026-12-15").is_ok());
        assert_eq!(parse_date("bad").unwrap_err().error_key, "invalid_date");
        assert_eq!(
            parse_date_and_optional_time("2026-12-15").unwrap(),
            (NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(), None)
        );
        assert_eq!(
            parse_date_and_optional_time("2026-12-15T15:00").unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
                Some(NaiveTime::from_hms_opt(15, 0, 0).unwrap())
            )
        );
        assert_eq!(
            parse_date_and_optional_time("2026-12-15 14:30:00").unwrap(),
            (
                NaiveDate::from_ymd_opt(2026, 12, 15).unwrap(),
                Some(NaiveTime::from_hms_opt(14, 30, 0).unwrap())
            )
        );
        assert_eq!(
            parse_date_and_optional_time("bad").unwrap_err().error_key,
            "invalid_date"
        );
        let rec = CardTransactionRecord {
            id: 1,
            user_id: 1,
            context_id: 1,
            user_card_id: 1,
            description: "Advance".to_owned(),
            comment: None,
            date: NaiveDate::from_ymd_opt(2026, 12, 18)
                .unwrap()
                .and_hms_opt(18, 0, 0)
                .unwrap(),
            month: 12,
            year: 2026,
            starting_price: 1000,
            price: 1000,
            paid: Some(false),
            imported: None,
            card_installments_count: 1,
        };
        assert_eq!(CardTransactionDto::from(&rec).date, "2026-12-18T15:00");
        assert_eq!(
            map_card_tx_error(CardTxError::NoncreditSingleInstallment).error_key,
            "noncredit_single_installment"
        );
        assert_eq!(
            map_card_tx_error(CardTxError::CrossKindCardChange).error_key,
            "cross_kind_card_change"
        );
        assert_eq!(
            map_card_tx_error(CardTxError::NoncreditCardAdvance).error_key,
            "noncredit_card_advance"
        );
    }
}
