use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

/// Machine-readable error codes returned by the API.
///
/// User-facing copy lives in the React frontend i18n dictionaries (`en`, `pt-BR`),
/// keeping backend responses structured and locale-independent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    Validation,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    ArithmeticOverflow,
    Configuration,
    Database,
    Internal,
}

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("validation error ({code}): {detail}")]
    Validation {
        code: &'static str,
        detail: String,
    },

    #[error("unauthorized")]
    Unauthorized,

    #[error("forbidden")]
    Forbidden,

    #[error("not found: {resource}")]
    NotFound { resource: &'static str },

    #[error("conflict ({code}): {detail}")]
    Conflict {
        code: &'static str,
        detail: String,
    },

    #[error("integer arithmetic overflow in {operation}")]
    ArithmeticOverflow { operation: &'static str },
}

impl DomainError {
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::Validation { .. } => ErrorCode::Validation,
            Self::Unauthorized => ErrorCode::Unauthorized,
            Self::Forbidden => ErrorCode::Forbidden,
            Self::NotFound { .. } => ErrorCode::NotFound,
            Self::Conflict { .. } => ErrorCode::Conflict,
            Self::ArithmeticOverflow { .. } => ErrorCode::ArithmeticOverflow,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_errors_map_to_structured_codes() {
        let err = DomainError::Validation {
            code: "invalid_amount",
            detail: "must be non-zero".to_owned(),
        };
        assert_eq!(err.code(), ErrorCode::Validation);
        assert_eq!(
            serde_json::to_string(&err.code()).unwrap(),
            "\"validation\""
        );
    }
}
