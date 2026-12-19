use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use finance_db::{
    AppEnv, HealthCheckError, health_check, repair_all_health_checks, repair_health_check,
    run_health_check_diagnostics,
};
use finance_domain::ErrorCode;
use serde::Serialize;
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub env: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ReadinessResponse {
    pub status: &'static str,
    pub database: &'static str,
    pub storage: &'static str,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthFindingDto {
    pub record_type: String,
    #[ts(type = "number")]
    pub record_id: i64,
    pub label: String,
    pub detail: String,
    pub link_path: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthCheckItemDto {
    pub key: String,
    pub severity: String,
    pub repairable: bool,
    pub issues_count: usize,
    pub findings: Vec<HealthFindingDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthCheckDashboardResponse {
    pub checked_at: String,
    pub total_checks: usize,
    pub passing_checks: usize,
    pub total_findings: usize,
    pub checks: Vec<HealthCheckItemDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthCheckRepairItemDto {
    pub check_key: String,
    pub repaired_count: usize,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct HealthCheckRepairResponse {
    pub total_repaired: usize,
    pub outcomes: Vec<HealthCheckRepairItemDto>,
}

pub async fn liveness(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "finance-web",
        env: state.config.env.as_str(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

pub async fn readiness(State(state): State<AppState>) -> Result<Json<ReadinessResponse>, ApiError> {
    health_check(&state.db).await?;
    let storage_ok = state.config.storage_root.is_dir();
    if !storage_ok && matches!(state.config.env, AppEnv::Homolog | AppEnv::Production) {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::Internal,
            "storage_unavailable",
        ));
    }
    Ok(Json(ReadinessResponse {
        status: "ready",
        database: "ok",
        storage: if storage_ok { "ok" } else { "missing" },
    }))
}

pub async fn diagnostics(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<HealthCheckDashboardResponse>, ApiError> {
    let report = run_health_check_diagnostics(&state.db, active.user_id, active.id()).await?;
    Ok(Json(HealthCheckDashboardResponse {
        checked_at: report.checked_at,
        total_checks: report.total_checks,
        passing_checks: report.passing_checks,
        total_findings: report.total_findings,
        checks: report
            .checks
            .into_iter()
            .map(|c| HealthCheckItemDto {
                key: c.key,
                severity: c.severity,
                repairable: c.repairable,
                issues_count: c.issues_count,
                findings: c
                    .findings
                    .into_iter()
                    .map(|f| HealthFindingDto {
                        record_type: f.record_type,
                        record_id: f.record_id,
                        label: f.label,
                        detail: f.detail,
                        link_path: f.link_path,
                    })
                    .collect(),
            })
            .collect(),
    }))
}

pub async fn repair_check(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(check_key): Path<String>,
) -> Result<Json<HealthCheckRepairResponse>, ApiError> {
    active.ensure_writable()?;
    let outcome = repair_health_check(&state.db, active.user_id, active.id(), &check_key)
        .await?
        .map_err(|err| match err {
            HealthCheckError::UnknownCheckKey => {
                ApiError::not_found("health_check")
            }
            HealthCheckError::NotRepairable => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "health_check_not_repairable",
            ),
        })?;

    Ok(Json(HealthCheckRepairResponse {
        total_repaired: outcome.repaired_count,
        outcomes: vec![HealthCheckRepairItemDto {
            check_key: outcome.check_key,
            repaired_count: outcome.repaired_count,
        }],
    }))
}

pub async fn repair_all(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<Json<HealthCheckRepairResponse>, ApiError> {
    active.ensure_writable()?;
    let outcomes = repair_all_health_checks(&state.db, active.user_id, active.id()).await?;
    let total_repaired = outcomes.iter().map(|o| o.repaired_count).sum();
    Ok(Json(HealthCheckRepairResponse {
        total_repaired,
        outcomes: outcomes
            .into_iter()
            .map(|o| HealthCheckRepairItemDto {
                check_key: o.check_key,
                repaired_count: o.repaired_count,
            })
            .collect(),
    }))
}
