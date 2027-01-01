use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::header::HeaderName;
use axum::http::request::Parts;
use finance_db::{ContextRecord, resolve_active_context};
use finance_domain::ErrorCode;

use crate::auth::BearerAuth;
use crate::error::ApiError;
use crate::state::AppState;

pub const CONTEXT_ID_HEADER: HeaderName = HeaderName::from_static("x-context-id");

#[derive(Debug, Clone)]
pub struct ActiveContext {
    pub user_id: i64,
    pub context: ContextRecord,
}

impl ActiveContext {
    #[must_use]
    pub const fn id(&self) -> i64 {
        self.context.id
    }

    pub fn ensure_writable(&self) -> Result<(), ApiError> {
        if self.context.archived_at.is_some() {
            return Err(ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorCode::Validation,
                "context_archived",
            ));
        }
        Ok(())
    }
}

pub fn parse_context_header(parts: &Parts) -> Result<Option<i64>, ApiError> {
    let Some(raw_header) = parts.headers.get(&CONTEXT_ID_HEADER) else {
        return Ok(None);
    };

    let raw = raw_header.to_str().map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_context_header",
        )
    })?;

    let parsed = raw.trim().parse::<i64>().map_err(|_| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_context_header",
        )
    })?;

    if parsed <= 0 {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_context_header",
        ));
    }

    Ok(Some(parsed))
}

impl FromRequestParts<AppState> for ActiveContext {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth = BearerAuth::from_request_parts(parts, state).await?;
        let explicit_context_id = parse_context_header(parts)?;

        let context = resolve_active_context(
            &state.db,
            auth.user_id,
            explicit_context_id,
            auth.context_id,
        )
        .await?
        .ok_or_else(|| ApiError::not_found("context"))?;

        Ok(Self {
            user_id: auth.user_id,
            context,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;

    #[test]
    fn parses_valid_and_rejects_invalid_context_headers() {
        let none_req = Request::builder().uri("/").body(()).unwrap();
        let (parts, ()) = none_req.into_parts();
        assert_eq!(parse_context_header(&parts).unwrap(), None);

        let ok_req = Request::builder()
            .header("x-context-id", " 42 ")
            .body(())
            .unwrap();
        let (parts, ()) = ok_req.into_parts();
        assert_eq!(parse_context_header(&parts).unwrap(), Some(42));

        for bad in ["abc", "0", "-5", ""] {
            let req = Request::builder()
                .header("x-context-id", bad)
                .body(())
                .unwrap();
            let (parts, ()) = req.into_parts();
            let err = parse_context_header(&parts).unwrap_err();
            assert_eq!(err.error_key, "invalid_context_header");
        }
    }

    #[test]
    fn ensure_writable_rejects_archived_context() {
        let archived = ActiveContext {
            user_id: 1,
            context: ContextRecord {
                id: 10,
                user_id: 1,
                source_context_id: Some(1),
                name: "Old".to_owned(),
                description: None,
                main: false,
                cloned_at: None,
                archived_at: Some(chrono::Utc::now().naive_utc()),
                scenario_key: Some("uuid".to_owned()),
            },
        };
        assert_eq!(
            archived.ensure_writable().unwrap_err().error_key,
            "context_archived"
        );
    }
}
