use axum::Json;
use axum::extract::State;
use finance_db::health_check;
use serde::Serialize;
use ts_rs::TS;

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
    Ok(Json(ReadinessResponse {
        status: "ready",
        database: "ok",
    }))
}
