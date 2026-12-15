use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use finance_db::{
    ContextMutationError, archive_context, create_derived_context, delete_derived_context,
    find_owned_context, list_contexts_for_user, switch_active_context, unarchive_context,
    validate_context_name,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::routes::auth::{AuthTokensResponse, ContextDto, build_tokens_response};
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateContextRequest {
    pub name: String,
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(type = "number | null", optional)]
    pub source_context_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ContextListResponse {
    pub contexts: Vec<ContextDto>,
    #[ts(type = "number | null")]
    pub active_context_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SwitchContextResponse {
    pub active_context: ContextDto,
    pub auth: AuthTokensResponse,
}

fn map_mutation_error(err: ContextMutationError) -> ApiError {
    match err {
        ContextMutationError::DuplicateName => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "context_name_taken",
        ),
        ContextMutationError::SourceNotFound => ApiError::not_found("source_context"),
        ContextMutationError::MainContextForbidden => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "main_context_forbidden",
        ),
        ContextMutationError::ArchiveRequired => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "context_archive_required",
        ),
        ContextMutationError::HasDerivedContexts => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "context_has_children",
        ),
        ContextMutationError::HasDependentRecords => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "context_in_use",
        ),
        ContextMutationError::ContextArchived => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "context_archived",
        ),
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<ContextListResponse>, ApiError> {
    let contexts = list_contexts_for_user(&state.db, active.user_id).await?;
    Ok(Json(ContextListResponse {
        contexts: contexts.iter().map(ContextDto::from).collect(),
        active_context_id: Some(active.id()),
    }))
}

pub async fn show(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(context_id): Path<i64>,
) -> Result<Json<ContextDto>, ApiError> {
    let ctx = find_owned_context(&state.db, auth.user_id, context_id)
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?;

    Ok(Json(ContextDto::from(&ctx)))
}

pub async fn create(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<CreateContextRequest>,
) -> Result<(StatusCode, Json<ContextDto>), ApiError> {
    let name = validate_context_name(&payload.name).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_context_name",
        )
    })?;

    let description = payload
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());

    let created = create_derived_context(
        &state.db,
        auth.user_id,
        &name,
        description,
        payload.source_context_id,
    )
    .await?
    .map_err(map_mutation_error)?;

    Ok((StatusCode::CREATED, Json(ContextDto::from(&created))))
}

pub async fn archive(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(context_id): Path<i64>,
) -> Result<Json<ContextDto>, ApiError> {
    let updated = archive_context(&state.db, auth.user_id, context_id)
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?
        .map_err(map_mutation_error)?;

    Ok(Json(ContextDto::from(&updated)))
}

pub async fn unarchive(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(context_id): Path<i64>,
) -> Result<Json<ContextDto>, ApiError> {
    let updated = unarchive_context(&state.db, auth.user_id, context_id)
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?
        .map_err(map_mutation_error)?;

    Ok(Json(ContextDto::from(&updated)))
}

pub async fn switch(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(context_id): Path<i64>,
) -> Result<Json<SwitchContextResponse>, ApiError> {
    let switched = switch_active_context(&state.db, auth.user_id, context_id)
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?
        .map_err(map_mutation_error)?;

    let user = finance_db::find_user_by_id(&state.db, auth.user_id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("invalid_token"))?;

    let auth_tokens =
        build_tokens_response(&state.config.jwt_secret, &user, Some(&switched))?;

    Ok(Json(SwitchContextResponse {
        active_context: ContextDto::from(&switched),
        auth: auth_tokens,
    }))
}

pub async fn destroy(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(context_id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    delete_derived_context(&state.db, auth.user_id, context_id)
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?
        .map_err(map_mutation_error)?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_context_mutation_errors_to_expected_statuses() {
        assert_eq!(
            map_mutation_error(ContextMutationError::DuplicateName).status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            map_mutation_error(ContextMutationError::MainContextForbidden).error_key,
            "main_context_forbidden"
        );
        assert_eq!(
            map_mutation_error(ContextMutationError::ArchiveRequired).error_key,
            "context_archive_required"
        );
        assert_eq!(
            map_mutation_error(ContextMutationError::HasDerivedContexts).error_key,
            "context_has_children"
        );
    }
}
