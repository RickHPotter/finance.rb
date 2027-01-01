use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use finance_db::{BalanceOverview, BalanceTimelinePoint, compute_balance_overview};
use finance_domain::Cents;
use serde::Serialize;
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BalanceTimelinePointDto {
    #[ts(type = "number")]
    pub x: usize,
    pub balance_cents: Cents,
    pub label: String,
    pub raw_month_year: i32,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct BalanceOverviewResponse {
    pub current_cents: Cents,
    pub previous_cents: Cents,
    pub current_month_year: Option<i32>,
    pub points: Vec<BalanceTimelinePointDto>,
}

impl From<&BalanceTimelinePoint> for BalanceTimelinePointDto {
    fn from(p: &BalanceTimelinePoint) -> Self {
        Self {
            x: p.x,
            balance_cents: Cents::new(p.balance_cents),
            label: p.label.clone(),
            raw_month_year: p.raw_month_year,
        }
    }
}

impl From<&BalanceOverview> for BalanceOverviewResponse {
    fn from(o: &BalanceOverview) -> Self {
        Self {
            current_cents: Cents::new(o.current_cents),
            previous_cents: Cents::new(o.previous_cents),
            current_month_year: o.current_month_year,
            points: o.points.iter().map(BalanceTimelinePointDto::from).collect(),
        }
    }
}

pub async fn overview(
    State(state): State<AppState>,
    active: ActiveContext,
) -> Result<(StatusCode, Json<BalanceOverviewResponse>), ApiError> {
    let overview = compute_balance_overview(&state.db, active.id()).await?;
    Ok((StatusCode::OK, Json(BalanceOverviewResponse::from(&overview))))
}
