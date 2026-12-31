use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDateTime};
use finance_db::{
    LedgerShareError, LedgerShareRecord, SharedLedgerBookResult, SharedLedgerFilter,
    SharedLedgerKind, create_ledger_share, list_ledger_shares_for_entity, query_shared_ledger_book,
    resolve_external_share_access, resolve_internal_entity_access, resolve_public_alias_access,
    revoke_ledger_share, rotate_ledger_share,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::card_transactions::{TxCategoryChipDto, TxEntityChipDto};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct SharedLedgerQueryParams {
    pub kind: Option<String>,
    pub month_year: Option<i32>,
    pub month_years: Option<String>,
    pub all_months: Option<bool>,
    pub search: Option<String>,
    pub paid: Option<bool>,
    pub pending: Option<bool>,
    pub user_bank_account_id: Option<i64>,
    pub user_card_id: Option<i64>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateLedgerShareRequest {
    #[ts(optional)]
    pub expires_at: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LedgerShareDto {
    pub public_id: String,
    #[ts(type = "number")]
    pub entity_id: i64,
    #[ts(type = "number")]
    pub context_id: i64,
    pub state: String,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
    pub last_accessed_at: Option<String>,
    #[ts(type = "number")]
    pub access_count: i64,
    pub created_at: String,
}

impl From<&LedgerShareRecord> for LedgerShareDto {
    fn from(r: &LedgerShareRecord) -> Self {
        Self {
            public_id: r.public_id.to_string(),
            entity_id: r.entity_id,
            context_id: r.context_id,
            state: r.state.to_owned(),
            expires_at: r.expires_at.map(|d| d.to_string()),
            revoked_at: r.revoked_at.map(|d| d.to_string()),
            last_accessed_at: r.last_accessed_at.map(|d| d.to_string()),
            access_count: r.access_count,
            created_at: r.created_at.to_string(),
        }
    }
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LedgerShareListResponse {
    pub shares: Vec<LedgerShareDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct LedgerShareTokenResponse {
    pub share: LedgerShareDto,
    pub token: String,
    pub share_path: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SharedLedgerMonthDto {
    pub month_year: i32,
    #[ts(type = "number")]
    pub count: i64,
    #[ts(type = "number")]
    pub total_cents: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SharedLedgerRowDto {
    #[ts(type = "number")]
    pub installment_id: i64,
    #[ts(type = "number")]
    pub transaction_id: i64,
    pub date: String,
    pub description: String,
    pub comment: Option<String>,
    pub number: i32,
    pub total_installments: i32,
    pub price_cents: i32,
    pub paid: bool,
    pub category_names: Vec<String>,
    pub categories: Vec<TxCategoryChipDto>,
    pub entities: Vec<TxEntityChipDto>,
    pub owner_label: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SharedLedgerBookResponse {
    pub entity_name: String,
    pub entity_avatar_name: String,
    pub entity_public_id: String,
    pub kind: String,
    pub is_external_share: bool,
    pub months: Vec<SharedLedgerMonthDto>,
    pub selected_month_year: Option<i32>,
    #[ts(type = "number")]
    pub total_count: i64,
    #[ts(type = "number")]
    pub total_cents: i64,
    #[ts(type = "number")]
    pub page: i64,
    #[ts(type = "number")]
    pub per_page: i64,
    pub rows: Vec<SharedLedgerRowDto>,
}

impl From<SharedLedgerBookResult> for SharedLedgerBookResponse {
    fn from(book: SharedLedgerBookResult) -> Self {
        let categories_by_tx = book.categories_by_tx;
        let entities_by_tx = book.entities_by_tx;
        Self {
            entity_name: book.entity_name,
            entity_avatar_name: book.entity_avatar_name,
            entity_public_id: book.entity_public_id.to_string(),
            kind: book.kind.as_str().to_owned(),
            is_external_share: book.is_external_share,
            months: book
                .months
                .into_iter()
                .map(|m| SharedLedgerMonthDto {
                    month_year: m.month_year,
                    count: m.count,
                    total_cents: m.total_cents,
                })
                .collect(),
            selected_month_year: book.selected_month_year,
            total_count: book.total_count,
            total_cents: book.total_cents,
            page: book.page,
            per_page: book.per_page,
            rows: book
                .rows
                .into_iter()
                .map(|r| {
                    let categories = categories_by_tx
                        .get(&r.transaction_id)
                        .map_or_default(|list| list.iter().map(TxCategoryChipDto::from).collect());
                    let entities = entities_by_tx
                        .get(&r.transaction_id)
                        .map_or_default(|list| list.iter().map(TxEntityChipDto::from).collect());
                    SharedLedgerRowDto {
                        installment_id: r.installment_id,
                        transaction_id: r.transaction_id,
                        date: r.date.to_string(),
                        description: r.description,
                        comment: r.comment,
                        number: r.number,
                        total_installments: r.total_installments,
                        price_cents: r.price_cents,
                        paid: r.paid,
                        category_names: r.category_names,
                        categories,
                        entities,
                        owner_label: r.owner_label,
                    }
                })
                .collect(),
        }
    }
}

fn parse_expires_at(raw: Option<&str>) -> Result<Option<NaiveDateTime>, ApiError> {
    let Some(s) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(Some(dt.naive_utc()));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return Ok(Some(ndt));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M") {
        return Ok(Some(ndt));
    }
    Err(ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        "invalid_expiry",
    ))
}

fn map_share_error(err: LedgerShareError) -> ApiError {
    match err {
        LedgerShareError::NotFound => ApiError::not_found("ledger_share"),
        LedgerShareError::InvalidExpiry => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_expiry",
        ),
        LedgerShareError::Unavailable => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "ledger_share_unavailable",
        ),
    }
}

fn parse_month_years_csv(raw: Option<&str>) -> Vec<i32> {
    raw.unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .filter(|m| *m >= 190_001 && (1..=12).contains(&(m % 100)))
        .collect()
}

fn build_filter(params: &SharedLedgerQueryParams) -> SharedLedgerFilter {
    SharedLedgerFilter {
        kind: SharedLedgerKind::parse(params.kind.as_deref()),
        month_year: params.month_year,
        month_years: parse_month_years_csv(params.month_years.as_deref()),
        all_months: params.all_months.unwrap_or(false),
        search: params.search.clone(),
        paid: params.paid,
        pending: params.pending,
        user_bank_account_id: params.user_bank_account_id,
        user_card_id: params.user_card_id,
        page: params.page.unwrap_or(1),
        per_page: params.per_page.unwrap_or(50),
    }
}

pub async fn index(
    State(state): State<AppState>,
    ctx: ActiveContext,
    Path(entity_id): Path<i64>,
) -> Result<Json<LedgerShareListResponse>, ApiError> {
    let shares = list_ledger_shares_for_entity(&state.db, ctx.user_id, ctx.id(), entity_id)
        .await
        .map_err(map_share_error)?;
    Ok(Json(LedgerShareListResponse {
        shares: shares.iter().map(LedgerShareDto::from).collect(),
    }))
}

pub async fn create(
    State(state): State<AppState>,
    ctx: ActiveContext,
    Path(entity_id): Path<i64>,
    payload: Option<Json<CreateLedgerShareRequest>>,
) -> Result<(StatusCode, Json<LedgerShareTokenResponse>), ApiError> {
    let expires_at = parse_expires_at(
        payload
            .as_ref()
            .and_then(|Json(p)| p.expires_at.as_deref()),
    )?;
    let (share, token) =
        create_ledger_share(&state.db, ctx.user_id, ctx.id(), entity_id, expires_at)
            .await
            .map_err(map_share_error)?;
    Ok((
        StatusCode::CREATED,
        Json(LedgerShareTokenResponse {
            share: LedgerShareDto::from(&share),
            share_path: format!("/shared/{token}"),
            token,
        }),
    ))
}

pub async fn rotate(
    State(state): State<AppState>,
    ctx: ActiveContext,
    Path((entity_id, public_id)): Path<(i64, String)>,
) -> Result<Json<LedgerShareTokenResponse>, ApiError> {
    let uuid = Uuid::parse_str(&public_id).map_err(|_| ApiError::not_found("ledger_share"))?;
    let (share, token) =
        rotate_ledger_share(&state.db, ctx.user_id, ctx.id(), entity_id, uuid)
            .await
            .map_err(map_share_error)?;
    Ok(Json(LedgerShareTokenResponse {
        share: LedgerShareDto::from(&share),
        share_path: format!("/shared/{token}"),
        token,
    }))
}

pub async fn destroy(
    State(state): State<AppState>,
    ctx: ActiveContext,
    Path((entity_id, public_id)): Path<(i64, String)>,
) -> Result<Json<LedgerShareDto>, ApiError> {
    let uuid = Uuid::parse_str(&public_id).map_err(|_| ApiError::not_found("ledger_share"))?;
    let share = revoke_ledger_share(&state.db, ctx.user_id, ctx.id(), entity_id, uuid)
        .await
        .map_err(map_share_error)?;
    Ok(Json(LedgerShareDto::from(&share)))
}

pub async fn public_alias_book(
    State(state): State<AppState>,
    Path(alias): Path<String>,
    Query(params): Query<SharedLedgerQueryParams>,
) -> Result<Json<SharedLedgerBookResponse>, ApiError> {
    let env_entity_public_id = if alias.eq_ignore_ascii_case("lalas") {
        std::env::var("LALAS_ENTITY_PUBLIC_ID").ok()
    } else {
        None
    };
    let access = resolve_public_alias_access(&state.db, &alias, env_entity_public_id.as_deref())
        .await?
        .ok_or_else(|| ApiError::not_found("shared_ledger"))?;
    let book = query_shared_ledger_book(&state.db, &access, &build_filter(&params)).await?;
    Ok(Json(SharedLedgerBookResponse::from(book)))
}

pub async fn external_share_book(
    State(state): State<AppState>,
    Path(share_token): Path<String>,
    Query(params): Query<SharedLedgerQueryParams>,
) -> Result<Json<SharedLedgerBookResponse>, ApiError> {
    let access = resolve_external_share_access(&state.db, &share_token)
        .await?
        .ok_or_else(|| ApiError::not_found("shared_ledger"))?;
    let book = query_shared_ledger_book(&state.db, &access, &build_filter(&params)).await?;
    Ok(Json(SharedLedgerBookResponse::from(book)))
}

pub async fn internal_entity_book(
    State(state): State<AppState>,
    ctx: ActiveContext,
    Path(entity_public_id): Path<String>,
    Query(params): Query<SharedLedgerQueryParams>,
) -> Result<Json<SharedLedgerBookResponse>, ApiError> {
    let uuid =
        Uuid::parse_str(&entity_public_id).map_err(|_| ApiError::not_found("shared_ledger"))?;
    let access = resolve_internal_entity_access(&state.db, ctx.user_id, ctx.id(), uuid)
        .await?
        .ok_or_else(|| ApiError::not_found("shared_ledger"))?;
    let book = query_shared_ledger_book(&state.db, &access, &build_filter(&params)).await?;
    Ok(Json(SharedLedgerBookResponse::from(book)))
}
