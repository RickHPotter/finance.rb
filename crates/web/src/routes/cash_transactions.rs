use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime};
use finance_db::{
    CashInstallmentIndexFilter, CashInstallmentOverrideInput, CashInstallmentRecord,
    CashTransactionFilter,
    CashTransactionLinksRecord, CashTransactionRecord, CashTxError, CreateCashTransactionInput,
    PiggyBankReturnSummaryRecord, PiggyBankValuationItemRecord, UpdateCashTransactionInput,
    create_cash_transaction, delete_cash_transaction, fetch_allocations_for_tx_ids,
    fetch_cash_transaction_links, fetch_piggy_bank_return_summary,
    find_cash_transaction_with_installments, list_cash_installment_index, list_cash_transactions,
    pay_multiple_cash_installments, toggle_cash_installment_paid,
    transfer_multiple_cash_installments, update_cash_transaction,
};
use finance_domain::{Cents, ErrorCode, brasilia_naive_to_utc_naive};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::card_transactions::{
    LinkedRecordRefDto, MonthYearCountDto, TxCategoryChipDto, TxEntityChipDto, TxLineItemDto,
    TypedLinkedRecordRefDto,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListCashTransactionsQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub paid: Option<bool>,
    pub search: Option<String>,
    pub user_bank_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListCashInstallmentsQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Option<String>,
    pub all_month_years: Option<bool>,
    pub paid_state: Option<String>,
    pub search: Option<String>,
    pub user_bank_account_id: Option<i64>,
    pub category_ids: Option<String>,
    pub category_id: Option<i64>,
    pub entity_ids: Option<String>,
    pub entity_id: Option<i64>,
    pub from_ct_price: Option<Cents>,
    pub to_ct_price: Option<Cents>,
    pub from_price: Option<Cents>,
    pub to_price: Option<Cents>,
    pub from_installments_count: Option<i32>,
    pub to_installments_count: Option<i32>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub exchange_bound_type: Option<String>,
    pub sort: Option<String>,
    pub direction: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteCashTransactionQuery {
    #[serde(default)]
    pub historical_correction_confirmation: bool,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CashInstallmentMutationRequest {
    #[ts(type = "number", optional)]
    pub id: Option<i64>,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub price: Cents,
    #[ts(optional)]
    pub paid: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateCashTransactionRequest {
    pub description: String,
    #[ts(optional)]
    pub comment: Option<String>,
    pub date: String,
    pub price: Cents,
    #[ts(optional)]
    pub installments_count: Option<u32>,
    #[ts(optional)]
    pub paid: Option<bool>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<i64>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
    #[ts(optional)]
    pub reference_month_year: Option<String>,
    #[ts(optional)]
    pub installments: Option<Vec<CashInstallmentMutationRequest>>,
    #[ts(optional)]
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateCashTransactionRequest {
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub comment: Option<Option<String>>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    pub price: Option<Cents>,
    #[ts(type = "number | null", optional)]
    pub user_bank_account_id: Option<Option<i64>>,
    #[ts(type = "number[]", optional)]
    pub category_ids: Option<Vec<i64>>,
    #[ts(type = "number[]", optional)]
    pub entity_ids: Option<Vec<i64>>,
    #[ts(optional)]
    pub historical_correction_confirmation: Option<bool>,
    #[ts(optional)]
    pub installments: Option<Vec<CashInstallmentMutationRequest>>,
    #[ts(optional)]
    pub friend_notification_intent: Option<Option<String>>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashInstallmentDto {
    #[ts(type = "number")]
    pub id: i64,
    pub number: i32,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub balance: Option<Cents>,
    pub paid: bool,
    pub order_id: Option<i32>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub description: String,
    pub comment: Option<String>,
    pub date: String,
    pub month: i32,
    pub year: i32,
    pub starting_price: Cents,
    pub price: Cents,
    pub paid: bool,
    pub cash_transaction_type: Option<String>,
    pub cash_installments_count: i32,
    #[ts(type = "number | null")]
    pub user_card_id: Option<i64>,
    #[ts(type = "number | null")]
    pub user_bank_account_id: Option<i64>,
    pub friend_notification_intent: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashInstallmentIndexRowDto {
    #[ts(type = "number")]
    pub installment_id: i64,
    #[ts(type = "number")]
    pub cash_transaction_id: i64,
    #[ts(type = "number | null")]
    pub user_bank_account_id: Option<i64>,
    pub user_bank_account_name: Option<String>,
    #[ts(type = "number | null")]
    pub user_card_id: Option<i64>,
    pub cash_transaction_type: Option<String>,
    pub description: String,
    pub comment: Option<String>,
    pub installment_date: String,
    pub installment_time: String,
    pub transaction_date: String,
    pub month: i32,
    pub year: i32,
    pub number: i32,
    pub cash_installments_count: i32,
    pub price: Cents,
    pub transaction_price: Cents,
    pub balance: Cents,
    pub paid: bool,
    pub transaction_paid: bool,
    pub order_id: Option<i32>,
    #[ts(type = "number | null")]
    pub investment_type_id: Option<i64>,
    pub can_be_destroyed: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashInstallmentIndexItemDto {
    #[serde(flatten)]
    pub row: CashInstallmentIndexRowDto,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub line_items: Vec<TxLineItemDto>,
    pub attachments_count: usize,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashInstallmentIndexResponse {
    pub rows: Vec<CashInstallmentIndexItemDto>,
    pub month_year_counts: Vec<MonthYearCountDto>,
    pub available_years: Vec<i32>,
    pub default_month_year: Option<i32>,
    pub active_month_years: Vec<i32>,
    pub default_sort_order: String,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Default, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionLinksDto {
    pub subscription: Option<LinkedRecordRefDto>,
    pub reference: Option<TypedLinkedRecordRefDto>,
    pub piggy_bank_return: Option<LinkedRecordRefDto>,
    pub piggy_bank_contributions: Vec<LinkedRecordRefDto>,
    pub descendants: Vec<TypedLinkedRecordRefDto>,
}

impl From<&CashTransactionLinksRecord> for CashTransactionLinksDto {
    fn from(r: &CashTransactionLinksRecord) -> Self {
        Self {
            subscription: r.subscription.as_ref().map(LinkedRecordRefDto::from),
            reference: r.reference.as_ref().map(TypedLinkedRecordRefDto::from),
            piggy_bank_return: r.piggy_bank_return.as_ref().map(LinkedRecordRefDto::from),
            piggy_bank_contributions: r
                .piggy_bank_contributions
                .iter()
                .map(LinkedRecordRefDto::from)
                .collect(),
            descendants: r
                .descendants
                .iter()
                .map(TypedLinkedRecordRefDto::from)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PiggyBankValuationItemDto {
    #[ts(type = "number")]
    pub id: i64,
    pub description: Option<String>,
    pub date: String,
    pub price: Cents,
}

impl From<&PiggyBankValuationItemRecord> for PiggyBankValuationItemDto {
    fn from(r: &PiggyBankValuationItemRecord) -> Self {
        Self {
            id: r.id,
            description: r.description.clone(),
            date: r.date.date().to_string(),
            price: Cents::from(r.price),
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct PiggyBankReturnSummaryDto {
    #[ts(type = "number")]
    pub baseline_cents: i64,
    #[ts(type = "number")]
    pub adjustments_cents: i64,
    pub valuations: Vec<PiggyBankValuationItemDto>,
}

impl From<&PiggyBankReturnSummaryRecord> for PiggyBankReturnSummaryDto {
    fn from(r: &PiggyBankReturnSummaryRecord) -> Self {
        Self {
            baseline_cents: r.baseline_cents,
            adjustments_cents: r.adjustments_cents,
            valuations: r
                .valuations
                .iter()
                .map(PiggyBankValuationItemDto::from)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionDetailResponse {
    pub transaction: CashTransactionDto,
    pub installments: Vec<CashInstallmentDto>,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub links: CashTransactionLinksDto,
    pub piggy_bank_return_summary: Option<PiggyBankReturnSummaryDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CashTransactionListResponse {
    pub transactions: Vec<CashTransactionDto>,
}

impl From<&CashTransactionRecord> for CashTransactionDto {
    fn from(r: &CashTransactionRecord) -> Self {
        Self {
            id: r.id,
            context_id: r.context_id,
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
            cash_transaction_type: r.cash_transaction_type.clone(),
            cash_installments_count: r.cash_installments_count,
            user_card_id: r.user_card_id,
            user_bank_account_id: r.user_bank_account_id,
            friend_notification_intent: r.friend_notification_intent.clone(),
        }
    }
}

impl From<&CashInstallmentRecord> for CashInstallmentDto {
    fn from(i: &CashInstallmentRecord) -> Self {
        Self {
            id: i.id,
            number: i.number,
            date: finance_domain::to_brasilia(finance_domain::utc_from_naive(i.date))
                .format("%Y-%m-%dT%H:%M")
                .to_string(),
            month: i.month,
            year: i.year,
            starting_price: Cents::from(i.starting_price),
            price: Cents::from(i.price),
            balance: i.balance.map(Cents::from),
            paid: i.paid.unwrap_or(false),
            order_id: i.order_id,
        }
    }
}

fn normalize_friend_intent(raw: Option<&str>) -> Option<String> {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("loan") => Some("loan".to_owned()),
        Some("reimbursement") => Some("reimbursement".to_owned()),
        _ => None,
    }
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

fn map_cash_tx_error(err: CashTxError) -> ApiError {
    match err {
        CashTxError::BankAccountNotOwned => ApiError::not_found("user_bank_account"),
        CashTxError::CategoryNotOwned => ApiError::not_found("category"),
        CashTxError::EntityNotOwned => ApiError::not_found("entity"),
        other => {
            let key = match other {
                CashTxError::InvalidDescription => "invalid_description",
                CashTxError::InvalidInstallmentCount => "invalid_installment_count",
                CashTxError::InvalidPrice => "invalid_price",
                CashTxError::PaidHistoryLocked => "paid_history_locked",
                CashTxError::PaidHistoryDateInvalid => "paid_history_date_invalid",
                CashTxError::PaidHistoryDestroyForbidden => "paid_history_destroy_forbidden",
                CashTxError::InvalidBulkSelection => "invalid_bulk_selection",
                CashTxError::InvalidBulkDate => "invalid_bulk_date",
                CashTxError::InvalidBulkPartialPayment => "invalid_bulk_partial_payment",
                CashTxError::BankAccountNotOwned
                | CashTxError::CategoryNotOwned
                | CashTxError::EntityNotOwned => {
                    unreachable!()
                }
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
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

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCashTransactionsQuery>,
) -> Result<Json<CashTransactionListResponse>, ApiError> {
    let filter = CashTransactionFilter {
        year: query.year,
        month: query.month,
        paid: query.paid,
        search: query.search,
        user_bank_account_id: query.user_bank_account_id,
        category_id: query.category_id,
        entity_id: query.entity_id,
    };

    let rows = list_cash_transactions(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(CashTransactionListResponse {
        transactions: rows.iter().map(CashTransactionDto::from).collect(),
    }))
}

pub async fn installments_index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListCashInstallmentsQuery>,
) -> Result<Json<CashInstallmentIndexResponse>, ApiError> {
    let from_date = match query.from_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(parse_date(raw)?),
        None => None,
    };
    let to_date = match query.to_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(parse_date(raw)?),
        None => None,
    };

    let filter = CashInstallmentIndexFilter {
        year: query.year,
        month: query.month,
        month_years: parse_i32_csv(query.month_years.as_deref()),
        all_month_years: query.all_month_years.unwrap_or(false),
        paid_state: query.paid_state,
        search: query.search,
        user_bank_account_id: query.user_bank_account_id,
        category_ids: parse_i64_csv(query.category_ids.as_deref(), query.category_id),
        entity_ids: parse_i64_csv(query.entity_ids.as_deref(), query.entity_id),
        from_ct_price: query.from_ct_price,
        to_ct_price: query.to_ct_price,
        from_price: query.from_price,
        to_price: query.to_price,
        from_installments_count: query.from_installments_count,
        to_installments_count: query.to_installments_count,
        from_date,
        to_date,
        exchange_bound_type: query.exchange_bound_type,
        sort: query.sort,
        direction: query.direction,
    };

    let result =
        list_cash_installment_index(&state.db, active.user_id, active.id(), &filter).await?;
    Ok(Json(build_cash_installment_index_response(result)))
}

fn build_cash_installment_index_response(
    result: finance_db::CashInstallmentIndexResult,
) -> CashInstallmentIndexResponse {
    let rows = result
        .rows
        .iter()
        .map(|r| CashInstallmentIndexItemDto {
            row: CashInstallmentIndexRowDto {
                installment_id: r.installment_id,
                cash_transaction_id: r.cash_transaction_id,
                user_bank_account_id: r.user_bank_account_id,
                user_bank_account_name: r.user_bank_account_name.clone(),
                user_card_id: r.user_card_id,
                cash_transaction_type: r.cash_transaction_type.clone(),
                description: r.description.clone(),
                comment: r.comment.clone(),
                installment_date: finance_domain::to_brasilia(finance_domain::utc_from_naive(
                    r.installment_date,
                ))
                .date_naive()
                .to_string(),
                installment_time: finance_domain::to_brasilia(finance_domain::utc_from_naive(
                    r.installment_date,
                ))
                .format("%H:%M")
                .to_string(),
                transaction_date: finance_domain::to_brasilia(finance_domain::utc_from_naive(
                    r.transaction_date,
                ))
                .date_naive()
                .to_string(),
                month: r.month,
                year: r.year,
                number: r.number,
                cash_installments_count: r.cash_installments_count,
                price: Cents::from(r.price),
                transaction_price: Cents::from(r.transaction_price),
                balance: Cents::from(r.balance),
                paid: r.paid,
                transaction_paid: r.transaction_paid,
                order_id: r.order_id,
                investment_type_id: r.investment_type_id,
                can_be_destroyed: r.can_be_destroyed,
            },
            categories: result
                .categories_by_tx
                .get(&r.cash_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxCategoryChipDto::from).collect()),
            entities: result
                .entities_by_tx
                .get(&r.cash_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxEntityChipDto::from).collect()),
            line_items: result
                .line_items_by_tx
                .get(&r.cash_transaction_id)
                .map_or_else(Vec::new, |v| v.iter().map(TxLineItemDto::from).collect()),
            attachments_count: result
                .attachments_count_by_tx
                .get(&r.cash_transaction_id)
                .copied()
                .unwrap_or(0),
        })
        .collect();

    CashInstallmentIndexResponse {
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
        default_sort_order: result.default_sort_order,
        total_filtered_cents: result.total_filtered_cents,
    }
}

async fn detail_response(
    state: &AppState,
    parent: CashTransactionRecord,
    installments: Vec<CashInstallmentRecord>,
) -> Result<CashTransactionDetailResponse, ApiError> {
    let (cats, ents) = fetch_allocations_for_tx_ids(&state.db, "CashTransaction", &[parent.id]).await?;
    let links_record = fetch_cash_transaction_links(&state.db, parent.context_id, parent.id).await?;
    let pb_summary =
        fetch_piggy_bank_return_summary(&state.db, parent.context_id, parent.id).await?;
    Ok(CashTransactionDetailResponse {
        categories: cats
            .get(&parent.id)
            .map_or_else(Vec::new, |v| v.iter().map(TxCategoryChipDto::from).collect()),
        entities: ents
            .get(&parent.id)
            .map_or_else(Vec::new, |v| v.iter().map(TxEntityChipDto::from).collect()),
        transaction: CashTransactionDto::from(&parent),
        installments: installments.iter().map(CashInstallmentDto::from).collect(),
        links: CashTransactionLinksDto::from(&links_record),
        piggy_bank_return_summary: pb_summary.as_ref().map(PiggyBankReturnSummaryDto::from),
    })
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    let (parent, installments) =
        find_cash_transaction_with_installments(&state.db, active.user_id, active.id(), id)
            .await?
            .ok_or_else(|| ApiError::not_found("cash_transaction"))?;

    Ok(Json(detail_response(&state, parent, installments).await?))
}

async fn affected_friend_user_ids(
    state: &AppState,
    actor_user_id: i64,
    transactable_type: &str,
    tx_id: Option<i64>,
) -> Vec<i64> {
    let mut ids = vec![actor_user_id];
    let friends: Result<Vec<i64>, _> = if let Some(id) = tx_id {
        sqlx::query_scalar(
            "SELECT DISTINCT CASE WHEN f.user_id = $1 THEN f.friend_id ELSE f.user_id END \
             FROM entity_transactions et \
             INNER JOIN entities e ON e.id = et.entity_id \
             INNER JOIN friendships f ON f.id = e.friendship_id \
             WHERE et.transactable_type = $2 AND et.transactable_id = $3 \
               AND f.state = 'accepted'",
        )
        .bind(actor_user_id)
        .bind(transactable_type)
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

async fn broadcast_cash_changed(state: &AppState, actor_user_id: i64, tx_id: Option<i64>) {
    let recipients = affected_friend_user_ids(state, actor_user_id, "CashTransaction", tx_id).await;
    state.publish_user_invalidation("cash_changed", recipients);
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<CreateCashTransactionRequest>,
) -> Result<(StatusCode, Json<CashTransactionDetailResponse>), ApiError> {
    active.ensure_writable()?;
    let (date, time) = parse_date_and_time(&payload.date)?;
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

    let custom_installments = payload
        .installments
        .map(parse_custom_cash_installments)
        .transpose()?;

    let friend_notification_intent = normalize_friend_intent(payload.friend_notification_intent.as_deref());

    let (parent, installments) = create_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        CreateCashTransactionInput {
            description: payload.description,
            comment: payload.comment,
            date,
            time,
            price: payload.price,
            installments_count: payload.installments_count.unwrap_or(1),
            paid: payload.paid,
            user_bank_account_id: payload.user_bank_account_id,
            category_ids: payload.category_ids.unwrap_or_default(),
            entity_ids: payload.entity_ids.unwrap_or_default(),
            reference_month_year,
            custom_installments,
            friend_notification_intent,
        },
    )
    .await?
    .map_err(map_cash_tx_error)?;

    let tx_id = parent.id;
    let body = detail_response(&state, parent, installments).await?;
    broadcast_cash_changed(&state, active.user_id, Some(tx_id)).await;
    Ok((StatusCode::CREATED, Json(body)))
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Json(payload): Json<UpdateCashTransactionRequest>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (date, time) = match payload.date {
        Some(raw) => {
            let (d, t) = parse_date_and_time(&raw)?;
            (Some(d), t)
        }
        None => (None, None),
    };

    let custom_installments = payload
        .installments
        .map(parse_custom_cash_installments)
        .transpose()?;

    let friend_notification_intent = payload
        .friend_notification_intent
        .map(|opt| normalize_friend_intent(opt.as_deref()));

    let (parent, installments) = update_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        UpdateCashTransactionInput {
            description: payload.description,
            comment: payload.comment,
            date,
            time,
            price: payload.price,
            user_bank_account_id: payload.user_bank_account_id,
            category_ids: payload.category_ids,
            entity_ids: payload.entity_ids,
            historical_correction_confirmation: payload
                .historical_correction_confirmation
                .unwrap_or(false),
            custom_installments,
            friend_notification_intent,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("cash_transaction"))?
    .map_err(map_cash_tx_error)?;

    let tx_id = parent.id;
    let body = detail_response(&state, parent, installments).await?;
    broadcast_cash_changed(&state, active.user_id, Some(tx_id)).await;
    Ok(Json(body))
}

pub async fn toggle_installment_paid(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((id, inst_id)): Path<(i64, i64)>,
) -> Result<Json<CashTransactionDetailResponse>, ApiError> {
    active.ensure_writable()?;

    let (parent, installments) =
        toggle_cash_installment_paid(&state.db, active.user_id, active.id(), id, inst_id)
            .await?
            .ok_or_else(|| ApiError::not_found("cash_installment"))?;

    let tx_id = parent.id;
    let body = detail_response(&state, parent, installments).await?;
    broadcast_cash_changed(&state, active.user_id, Some(tx_id)).await;
    Ok(Json(body))
}

#[derive(Debug, Deserialize)]
pub struct PayMultipleCashInstallmentsRequest {
    pub installment_ids: Vec<i64>,
    pub date: String,
    pub price_cents: Option<i64>,
    pub split_installment_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TransferMultipleCashInstallmentsRequest {
    pub installment_ids: Vec<i64>,
    pub reference_date: String,
    pub date: String,
}

#[derive(Debug, Serialize)]
pub struct BulkCashInstallmentUpdateResponse {
    pub updated_count: usize,
}

fn parse_custom_cash_installments(
    raw_items: Vec<CashInstallmentMutationRequest>,
) -> Result<Vec<CashInstallmentOverrideInput>, ApiError> {
    let mut parsed = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        let (date, time) = parse_date_and_time(&item.date)?;
        parsed.push(CashInstallmentOverrideInput {
            id: item.id,
            number: item.number,
            date,
            time,
            month: item.month,
            year: item.year,
            price: item.price,
            paid: item.paid,
        });
    }
    Ok(parsed)
}

fn parse_date_and_time(raw: &str) -> Result<(NaiveDate, Option<NaiveTime>), ApiError> {
    let trimmed = raw.trim();
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Ok((dt.date(), Some(dt.time())));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Ok((dt.date(), Some(dt.time())));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Ok((dt.date(), Some(dt.time())));
    }
    parse_date(trimmed).map(|d| (d, None))
}

fn parse_datetime(raw: &str) -> Result<NaiveDateTime, ApiError> {
    let trimmed = raw.trim();
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Ok(brasilia_naive_to_utc_naive(dt));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Ok(brasilia_naive_to_utc_naive(dt));
    }
    parse_date(trimmed).and_then(|d| {
        d.and_hms_opt(9, 0, 0).map(brasilia_naive_to_utc_naive).ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_date",
            )
        })
    })
}

pub async fn pay_multiple(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<PayMultipleCashInstallmentsRequest>,
) -> Result<Json<BulkCashInstallmentUpdateResponse>, ApiError> {
    active.ensure_writable()?;
    let payment_dt = parse_datetime(&body.date)?;
    let updated_count = pay_multiple_cash_installments(
        &state.db,
        active.user_id,
        active.id(),
        &body.installment_ids,
        payment_dt,
        body.price_cents,
        body.split_installment_id,
    )
    .await?
    .map_err(|err| {
        tracing::warn!(
            error = ?err,
            user_id = active.user_id,
            context_id = active.id(),
            installment_ids = ?body.installment_ids,
            price_cents = ?body.price_cents,
            split_installment_id = ?body.split_installment_id,
            date = %body.date,
            "pay_multiple rejected"
        );
        map_cash_tx_error(err)
    })?;
    broadcast_cash_changed(&state, active.user_id, None).await;
    Ok(Json(BulkCashInstallmentUpdateResponse { updated_count }))
}

pub async fn transfer_multiple(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(body): Json<TransferMultipleCashInstallmentsRequest>,
) -> Result<Json<BulkCashInstallmentUpdateResponse>, ApiError> {
    active.ensure_writable()?;
    let new_dt = parse_datetime(&body.date)?;
    let mut parts = body.reference_date.trim().split('-');
    let reference_year: i32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_reference_date",
            )
        })?;
    let reference_month: i32 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|m| (1..=12).contains(m))
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_reference_date",
            )
        })?;

    let updated_count = transfer_multiple_cash_installments(
        &state.db,
        active.user_id,
        active.id(),
        &body.installment_ids,
        reference_year,
        reference_month,
        new_dt,
    )
    .await?
    .map_err(map_cash_tx_error)?;
    broadcast_cash_changed(&state, active.user_id, None).await;
    Ok(Json(BulkCashInstallmentUpdateResponse { updated_count }))
}

pub async fn destroy(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<i64>,
    Query(query): Query<DeleteCashTransactionQuery>,
) -> Result<StatusCode, ApiError> {
    active.ensure_writable()?;

    let pre_recipients =
        affected_friend_user_ids(&state, active.user_id, "CashTransaction", Some(id)).await;
    delete_cash_transaction(
        &state.db,
        active.user_id,
        active.id(),
        id,
        query.historical_correction_confirmation,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("cash_transaction"))?
    .map_err(map_cash_tx_error)?;

    state.publish_user_invalidation("cash_changed", pre_recipients);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cash_tx_errors_and_dates() {
        assert!(parse_date("2026-12-15").is_ok());
        assert_eq!(parse_date("15/12/2026").unwrap_err().error_key, "invalid_date");
        assert_eq!(
            map_cash_tx_error(CashTxError::PaidHistoryLocked).error_key,
            "paid_history_locked"
        );
        assert_eq!(
            map_cash_tx_error(CashTxError::PaidHistoryDestroyForbidden).status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}
