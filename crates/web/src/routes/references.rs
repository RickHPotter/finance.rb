use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::NaiveDate;
use finance_db::{
    ReferenceMergeError, ReferenceMergeInput, ReferenceMergeMode, UpdateReferenceInput,
    merge_user_card_references, update_reference_dates,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::cards_and_banks::ReferenceDto;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateReferenceRequest {
    #[ts(optional)]
    pub reference_date: Option<String>,
    #[ts(optional)]
    pub reference_closing_date: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct MergeReferencesRequest {
    pub source_month: i32,
    pub source_year: i32,
    pub target_month: i32,
    pub target_year: i32,
    pub merge_mode: ReferenceMergeMode,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MergeReferencesResponse {
    pub merge_mode: ReferenceMergeMode,
    pub moved_installments_count: usize,
    pub target_reference: ReferenceDto,
}

fn parse_optional_date(raw: Option<String>) -> Result<Option<NaiveDate>, ApiError> {
    let Some(s) = raw else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map(Some)
        .map_err(|_| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "invalid_date",
            )
        })
}

fn map_merge_error(err: ReferenceMergeError) -> ApiError {
    match err {
        ReferenceMergeError::UserCardNotFound => ApiError::not_found("user_card"),
        other => {
            let key = match other {
                ReferenceMergeError::NotCreditCard => "not_credit_card",
                ReferenceMergeError::InvalidMonthYear => "invalid_month_year",
                ReferenceMergeError::NotAdjacent => "not_adjacent",
                ReferenceMergeError::NotForwardAdjacent => "not_forward_adjacent",
                ReferenceMergeError::MissingRoot => "missing_root",
                ReferenceMergeError::EmptyShift => "empty_shift",
                ReferenceMergeError::PaidInstallmentsLocked => "paid_installments_locked",
                ReferenceMergeError::PaidInvoicesLocked => "paid_invoices_locked",
                ReferenceMergeError::DuplicateInvoices => "duplicate_invoices",
                ReferenceMergeError::UserCardNotFound => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn update(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((card_id, ref_id)): Path<(i64, i64)>,
    Json(payload): Json<UpdateReferenceRequest>,
) -> Result<Json<ReferenceDto>, ApiError> {
    active.ensure_writable()?;
    let reference_date = parse_optional_date(payload.reference_date)?;
    let reference_closing_date = parse_optional_date(payload.reference_closing_date)?;

    let updated = update_reference_dates(
        &state.db,
        active.user_id,
        active.id(),
        card_id,
        ref_id,
        UpdateReferenceInput {
            reference_date,
            reference_closing_date,
        },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("reference"))?
    .map_err(map_merge_error)?;

    Ok(Json(ReferenceDto::from(&updated)))
}

pub async fn merge(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(card_id): Path<i64>,
    Json(payload): Json<MergeReferencesRequest>,
) -> Result<Json<MergeReferencesResponse>, ApiError> {
    active.ensure_writable()?;

    let outcome = merge_user_card_references(
        &state.db,
        active.user_id,
        active.id(),
        card_id,
        ReferenceMergeInput {
            source_month: payload.source_month,
            source_year: payload.source_year,
            target_month: payload.target_month,
            target_year: payload.target_year,
            mode: payload.merge_mode,
        },
    )
    .await?
    .map_err(map_merge_error)?;

    Ok(Json(MergeReferencesResponse {
        merge_mode: outcome.mode,
        moved_installments_count: outcome.moved_installments_count,
        target_reference: ReferenceDto::from(&outcome.target_reference),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_reference_merge_errors_to_expected_keys() {
        assert_eq!(
            map_merge_error(ReferenceMergeError::NotForwardAdjacent).error_key,
            "not_forward_adjacent"
        );
        assert_eq!(
            map_merge_error(ReferenceMergeError::PaidInvoicesLocked).error_key,
            "paid_invoices_locked"
        );
        assert_eq!(
            map_merge_error(ReferenceMergeError::UserCardNotFound).status,
            StatusCode::NOT_FOUND
        );
    }
}
