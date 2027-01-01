use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use finance_db::DbError;
use finance_domain::{DomainError, ErrorCode};
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ApiErrorBody {
    pub code: ErrorCode,
    pub error_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: ErrorCode,
    pub error_key: String,
    pub detail: Option<String>,
}

impl ApiError {
    #[must_use]
    pub fn new(status: StatusCode, code: ErrorCode, error_key: impl Into<String>) -> Self {
        Self {
            status,
            code,
            error_key: error_key.into(),
            detail: None,
        }
    }

    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    #[must_use]
    pub fn unauthorized(error_key: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized, error_key)
    }

    #[must_use]
    pub fn not_found(resource: &str) -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            ErrorCode::NotFound,
            format!("{resource}_not_found"),
        )
    }

    #[must_use]
    pub fn service_unavailable(error_key: impl Into<String>) -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::Database,
            error_key,
        )
    }
}

impl From<DomainError> for ApiError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::Validation { code, detail } => Self {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: ErrorCode::Validation,
                error_key: code.to_owned(),
                detail: Some(detail),
            },
            DomainError::Unauthorized => Self::unauthorized("unauthorized"),
            DomainError::Forbidden => Self::new(StatusCode::FORBIDDEN, ErrorCode::Forbidden, "forbidden"),
            DomainError::NotFound { resource } => Self::not_found(resource),
            DomainError::Conflict { code, detail } => Self {
                status: StatusCode::CONFLICT,
                code: ErrorCode::Conflict,
                error_key: code.to_owned(),
                detail: Some(detail),
            },
            DomainError::ArithmeticOverflow { operation } => Self {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                code: ErrorCode::ArithmeticOverflow,
                error_key: "arithmetic_overflow".to_owned(),
                detail: Some(operation.to_owned()),
            },
        }
    }
}

impl From<DbError> for ApiError {
    fn from(err: DbError) -> Self {
        tracing::error!(error = %err, "database error");
        Self::service_unavailable("database_unavailable")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ApiErrorBody {
            code: self.code,
            error_key: self.error_key,
            detail: self.detail,
        };
        (self.status, Json(body)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn domain_errors_serialize_to_expected_http_status_and_json() {
        let api_err = ApiError::from(DomainError::Conflict {
            code: "duplicate_fiscal_key",
            detail: "already linked".to_owned(),
        });

        let response = api_err.into_response();
        assert_eq!(response.status(), StatusCode::CONFLICT);

        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["code"], "conflict");
        assert_eq!(json["error_key"], "duplicate_fiscal_key");
        assert_eq!(json["detail"], "already linked");
    }

    #[test]
    fn maps_forbidden_and_not_found_statuses() {
        let forbidden = ApiError::from(DomainError::Forbidden);
        assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
        assert_eq!(forbidden.code, ErrorCode::Forbidden);

        let not_found = ApiError::from(DomainError::NotFound {
            resource: "transaction",
        });
        assert_eq!(not_found.status, StatusCode::NOT_FOUND);
        assert_eq!(not_found.error_key, "transaction_not_found");
    }
}
