use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use finance_db::{
    AuditOperationRecord, AuditVersionRecord, RollbackExecuteOutcome, RollbackPreview,
    RollbackPreviewRow, execute_operation_rollback, find_audit_operation_with_versions,
    list_audit_operations, list_audit_versions_for_item, preview_operation_rollback,
};
use finance_domain::{
    ErrorCode, RollbackAction, RollbackExecuteStatus, RollbackPreviewState,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use uuid::Uuid;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListAuditsQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListAuditVersionsQuery {
    pub item_type: Option<String>,
    pub item_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuditOperationDto {
    pub id: String,
    #[ts(type = "number | null")]
    pub actor_id: Option<i64>,
    #[ts(type = "number | null")]
    pub context_id: Option<i64>,
    pub request_id: Option<String>,
    pub source: String,
    pub result: String,
    pub parent_operation_id: Option<String>,
    pub rollback_of_operation_id: Option<String>,
    #[ts(type = "number | null")]
    pub selected_version_id: Option<i64>,
    #[ts(type = "unknown")]
    pub metadata: Value,
    pub created_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuditVersionDto {
    #[ts(type = "number")]
    pub id: i64,
    pub item_type: String,
    pub item_subtype: Option<String>,
    #[ts(type = "number")]
    pub item_id: i64,
    pub event: String,
    pub whodunnit: Option<String>,
    #[ts(type = "unknown | null")]
    pub object: Option<Value>,
    #[ts(type = "unknown | null")]
    pub object_changes: Option<Value>,
    pub operation_id: String,
    #[ts(type = "number")]
    pub owner_id: i64,
    #[ts(type = "number | null")]
    pub context_id: Option<i64>,
    pub mutation_source: String,
    #[ts(type = "unknown")]
    pub metadata: Value,
    pub created_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuditOperationListResponse {
    pub operations: Vec<AuditOperationDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuditOperationDetailResponse {
    pub operation: AuditOperationDto,
    pub versions: Vec<AuditVersionDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuditVersionListResponse {
    pub versions: Vec<AuditVersionDto>,
}

impl From<&AuditOperationRecord> for AuditOperationDto {
    fn from(op: &AuditOperationRecord) -> Self {
        Self {
            id: op.id.to_string(),
            actor_id: op.actor_id,
            context_id: op.context_id,
            request_id: op.request_id.clone(),
            source: op.source.clone(),
            result: op.result.clone(),
            parent_operation_id: op.parent_operation_id.map(|u| u.to_string()),
            rollback_of_operation_id: op.rollback_of_operation_id.map(|u| u.to_string()),
            selected_version_id: op.selected_version_id,
            metadata: op.metadata.clone(),
            created_at: op.created_at.to_string(),
        }
    }
}

impl From<&AuditVersionRecord> for AuditVersionDto {
    fn from(v: &AuditVersionRecord) -> Self {
        Self {
            id: v.id,
            item_type: v.item_type.clone(),
            item_subtype: v.item_subtype.clone(),
            item_id: v.item_id,
            event: v.event.clone(),
            whodunnit: v.whodunnit.clone(),
            object: v.object.clone(),
            object_changes: v.object_changes.clone(),
            operation_id: v.operation_id.to_string(),
            owner_id: v.owner_id,
            context_id: v.context_id,
            mutation_source: v.mutation_source.clone(),
            metadata: v.metadata.clone(),
            created_at: v.created_at.to_string(),
        }
    }
}

pub async fn operations_index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListAuditsQuery>,
) -> Result<Json<AuditOperationListResponse>, ApiError> {
    let rows =
        list_audit_operations(&state.db, active.user_id, active.id(), query.limit.unwrap_or(50))
            .await?;

    Ok(Json(AuditOperationListResponse {
        operations: rows.iter().map(AuditOperationDto::from).collect(),
    }))
}

pub async fn operations_show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<String>,
) -> Result<Json<AuditOperationDetailResponse>, ApiError> {
    let uuid = Uuid::parse_str(id.trim()).map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_operation_id",
        )
    })?;

    let (op, versions) =
        find_audit_operation_with_versions(&state.db, active.user_id, active.id(), uuid)
            .await?
            .ok_or_else(|| ApiError::not_found("audit_operation"))?;

    Ok(Json(AuditOperationDetailResponse {
        operation: AuditOperationDto::from(&op),
        versions: versions.iter().map(AuditVersionDto::from).collect(),
    }))
}

pub async fn versions_index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ListAuditVersionsQuery>,
) -> Result<Json<AuditVersionListResponse>, ApiError> {
    let rows = list_audit_versions_for_item(
        &state.db,
        active.user_id,
        active.id(),
        query.item_type.as_deref(),
        query.item_id,
        query.limit.unwrap_or(50),
    )
    .await?;

    Ok(Json(AuditVersionListResponse {
        versions: rows.iter().map(AuditVersionDto::from).collect(),
    }))
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct RollbackPreviewRowDto {
    pub key: String,
    pub record_type: String,
    #[ts(type = "number")]
    pub item_id: i64,
    pub action: RollbackAction,
    #[ts(type = "unknown | null")]
    pub before_state: Option<Value>,
    #[ts(type = "unknown | null")]
    pub live_state: Option<Value>,
    pub conflicts: Vec<String>,
    pub prohibitions: Vec<String>,
    pub support_issues: Vec<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct RollbackPreviewDto {
    pub operation_id: String,
    pub state: RollbackPreviewState,
    pub global_issues: Vec<String>,
    pub rows: Vec<RollbackPreviewRowDto>,
    pub preview_digest: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ExecuteRollbackRequest {
    pub preview_digest: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct RollbackExecuteDto {
    pub status: RollbackExecuteStatus,
    pub reason_code: Option<String>,
    pub operation_id: String,
    pub rollback_operation_id: Option<String>,
    pub preview_digest: String,
}

impl From<&RollbackPreviewRow> for RollbackPreviewRowDto {
    fn from(r: &RollbackPreviewRow) -> Self {
        Self {
            key: r.key.clone(),
            record_type: r.record_type.clone(),
            item_id: r.item_id,
            action: r.action,
            before_state: r.before_state.clone(),
            live_state: r.live_state.clone(),
            conflicts: r.conflicts.clone(),
            prohibitions: r.prohibitions.clone(),
            support_issues: r.support_issues.clone(),
        }
    }
}

impl From<RollbackPreview> for RollbackPreviewDto {
    fn from(p: RollbackPreview) -> Self {
        Self {
            operation_id: p.operation_id.to_string(),
            state: p.state,
            global_issues: p.global_issues,
            rows: p.rows.iter().map(RollbackPreviewRowDto::from).collect(),
            preview_digest: p.preview_digest,
        }
    }
}

impl From<RollbackExecuteOutcome> for RollbackExecuteDto {
    fn from(o: RollbackExecuteOutcome) -> Self {
        Self {
            status: o.status,
            reason_code: o.reason_code,
            operation_id: o.operation_id.to_string(),
            rollback_operation_id: o.rollback_operation_id.map(|u| u.to_string()),
            preview_digest: o.preview_digest,
        }
    }
}

pub async fn rollback_preview(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<String>,
) -> Result<Json<RollbackPreviewDto>, ApiError> {
    let uuid = Uuid::parse_str(&id).map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_operation_id",
        )
    })?;

    let preview = preview_operation_rollback(&state.db, active.user_id, active.id(), uuid)
        .await?
        .ok_or_else(|| ApiError::not_found("audit_operation"))?;

    Ok(Json(preview.into()))
}

pub async fn rollback_execute(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(id): Path<String>,
    Json(body): Json<ExecuteRollbackRequest>,
) -> Result<(StatusCode, Json<RollbackExecuteDto>), ApiError> {
    active.ensure_writable()?;
    let uuid = Uuid::parse_str(&id).map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_operation_id",
        )
    })?;

    let outcome = execute_operation_rollback(
        &state.db,
        active.user_id,
        active.id(),
        uuid,
        &body.preview_digest,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("audit_operation"))?;

    let status_code = match outcome.status {
        RollbackExecuteStatus::Applied | RollbackExecuteStatus::Duplicate => StatusCode::OK,
        RollbackExecuteStatus::Rejected => StatusCode::CONFLICT,
    };

    Ok((status_code, Json(outcome.into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use serde_json::json;

    #[test]
    fn converts_audit_records_to_dtos() {
        let op_id = Uuid::new_v4();
        let ts = NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let op = AuditOperationRecord {
            id: op_id,
            actor_id: Some(7),
            context_id: Some(9),
            request_id: Some("req-1".to_owned()),
            source: "api".to_owned(),
            result: "committed".to_owned(),
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({"action": "test"}),
            created_at: ts,
        };
        let dto = AuditOperationDto::from(&op);
        assert_eq!(dto.id, op_id.to_string());
        assert_eq!(dto.source, "api");
    }
}
