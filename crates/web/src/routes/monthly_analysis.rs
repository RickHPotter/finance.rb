use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use finance_db::{BreakdownBucket, DirectionBreakdown, MonthlyAnalysisReport, compute_monthly_analysis};
use finance_domain::{Cents, ErrorCode};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct MonthlyAnalysisQuery {
    pub year: Option<i32>,
    pub month: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MonthlyAnalysisBucketDto {
    pub key: String,
    pub label: String,
    pub amount: Cents,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MonthlyAnalysisDirectionDto {
    pub total: Cents,
    pub categories: Vec<MonthlyAnalysisBucketDto>,
    pub entities: Vec<MonthlyAnalysisBucketDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MonthlyAnalysisResponse {
    pub month: String,
    pub year: i32,
    pub month_number: i32,
    pub income: MonthlyAnalysisDirectionDto,
    pub outcome: MonthlyAnalysisDirectionDto,
    pub net: Cents,
}

impl From<&BreakdownBucket> for MonthlyAnalysisBucketDto {
    fn from(b: &BreakdownBucket) -> Self {
        Self {
            key: b.key.clone(),
            label: b.label.clone(),
            amount: Cents::new(b.amount_cents),
        }
    }
}

impl From<&DirectionBreakdown> for MonthlyAnalysisDirectionDto {
    fn from(d: &DirectionBreakdown) -> Self {
        Self {
            total: Cents::new(d.total_cents),
            categories: d.categories.iter().map(MonthlyAnalysisBucketDto::from).collect(),
            entities: d.entities.iter().map(MonthlyAnalysisBucketDto::from).collect(),
        }
    }
}

impl From<&MonthlyAnalysisReport> for MonthlyAnalysisResponse {
    fn from(r: &MonthlyAnalysisReport) -> Self {
        Self {
            month: format!("{:04}-{:02}", r.year, r.month),
            year: r.year,
            month_number: r.month,
            income: MonthlyAnalysisDirectionDto::from(&r.income),
            outcome: MonthlyAnalysisDirectionDto::from(&r.outcome),
            net: Cents::new(r.net_cents),
        }
    }
}

fn parse_year_month(year: Option<i32>, month_param: Option<&str>) -> Result<(i32, i32), ApiError> {
    if let Some(raw_month) = month_param {
        let trimmed = raw_month.trim();
        if let Some((y_str, m_str)) = trimmed.split_once('-') {
            let parsed_y: i32 = y_str.parse().map_err(|_| invalid_month_err())?;
            let parsed_m: i32 = m_str.parse().map_err(|_| invalid_month_err())?;
            if !(1..=12).contains(&parsed_m) {
                return Err(invalid_month_err());
            }
            return Ok((parsed_y, parsed_m));
        }
        let parsed_m: i32 = trimmed.parse().map_err(|_| invalid_month_err())?;
        if !(1..=12).contains(&parsed_m) {
            return Err(invalid_month_err());
        }
        if let Some(y) = year {
            return Ok((y, parsed_m));
        }
        return Err(invalid_month_err());
    }

    Err(invalid_month_err())
}

fn invalid_month_err() -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        ErrorCode::Validation,
        "invalid_month",
    )
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<MonthlyAnalysisQuery>,
) -> Result<Json<MonthlyAnalysisResponse>, ApiError> {
    let (year, month) = parse_year_month(query.year, query.month.as_deref())?;
    let report = compute_monthly_analysis(&state.db, active.id(), year, month).await?;
    Ok(Json(MonthlyAnalysisResponse::from(&report)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_year_month_variants() {
        assert_eq!(parse_year_month(None, Some("2026-12")).unwrap(), (2026, 12));
        assert_eq!(
            parse_year_month(Some(2026), Some("7")).unwrap(),
            (2026, 7)
        );
        assert_eq!(
            parse_year_month(None, Some("2026-13"))
                .unwrap_err()
                .error_key,
            "invalid_month"
        );
    }
}
