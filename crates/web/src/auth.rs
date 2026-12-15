use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use chrono::{Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TokenKind {
    Access,
    Refresh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: i64,
    pub context_id: Option<i64>,
    pub token_type: TokenKind,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Error)]
pub enum JwtError {
    #[error("failed to encode JWT: {0}")]
    Encode(#[from] jsonwebtoken::errors::Error),
}

pub fn issue_token(
    secret: &str,
    user_id: i64,
    context_id: Option<i64>,
    token_type: TokenKind,
    ttl: Duration,
) -> Result<String, JwtError> {
    let now = Utc::now();
    let exp = now + ttl;
    let claims = TokenClaims {
        sub: user_id,
        context_id,
        token_type,
        iat: now.timestamp(),
        exp: exp.timestamp(),
    };

    let token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )?;
    Ok(token)
}

pub fn verify_token(
    secret: &str,
    token: &str,
    expected_kind: TokenKind,
) -> Result<TokenClaims, ApiError> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 5;

    let data = decode::<TokenClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .map_err(|err| match err.kind() {
        jsonwebtoken::errors::ErrorKind::ExpiredSignature => {
            ApiError::unauthorized("expired_token")
        }
        _ => ApiError::unauthorized("invalid_token"),
    })?;

    if data.claims.token_type != expected_kind {
        return Err(ApiError::unauthorized("invalid_token_type"));
    }

    Ok(data.claims)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BearerAuth {
    pub user_id: i64,
    pub context_id: Option<i64>,
}

fn extract_bearer_auth(parts: &Parts, state: &AppState) -> Result<BearerAuth, ApiError> {
    let header_value = parts
        .headers
        .get(AUTHORIZATION)
        .ok_or_else(|| ApiError::unauthorized("missing_authorization_header"))?;

    let raw = header_value
        .to_str()
        .map_err(|_| ApiError::unauthorized("invalid_authorization_header"))?;

    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| ApiError::unauthorized("invalid_authorization_header"))?;

    let claims = verify_token(&state.config.jwt_secret, token, TokenKind::Access)?;

    Ok(BearerAuth {
        user_id: claims.sub,
        context_id: claims.context_id,
    })
}

impl FromRequestParts<AppState> for BearerAuth {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(extract_bearer_auth(parts, state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_and_verifies_access_and_refresh_tokens() {
        let secret = "unit-test-secret";
        let access =
            issue_token(secret, 42, Some(7), TokenKind::Access, Duration::minutes(15)).unwrap();
        let claims = verify_token(secret, &access, TokenKind::Access).unwrap();

        assert_eq!(claims.sub, 42);
        assert_eq!(claims.context_id, Some(7));
        assert_eq!(claims.token_type, TokenKind::Access);

        let wrong_kind = verify_token(secret, &access, TokenKind::Refresh).unwrap_err();
        assert_eq!(wrong_kind.error_key, "invalid_token_type");
    }

    #[test]
    fn rejects_expired_and_tampered_tokens() {
        let secret = "unit-test-secret";
        let expired =
            issue_token(secret, 42, None, TokenKind::Access, Duration::seconds(-30)).unwrap();

        let err = verify_token(secret, &expired, TokenKind::Access).unwrap_err();
        assert_eq!(err.error_key, "expired_token");

        let tampered = verify_token("wrong-secret", &expired, TokenKind::Access).unwrap_err();
        assert_eq!(tampered.error_key, "invalid_token");
    }
}
