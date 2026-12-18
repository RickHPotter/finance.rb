use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::Duration;
use finance_db::{
    ContextRecord, UserPreferenceRecord, UserProfileRecord, UserRecord,
    find_preference_by_user_id, find_profile_by_user_id, find_user_by_email, find_user_by_id,
    resolve_login_context,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::{BearerAuth, TokenKind, issue_token, verify_token};
use crate::error::ApiError;
use crate::password::verify_devise_bcrypt_async;
use crate::state::AppState;

const ACCESS_TOKEN_TTL_SECS: i64 = 15 * 60;
const REFRESH_TOKEN_TTL_DAYS: i64 = 30;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct RefreshRequest {
    pub refresh_token: String,
    #[ts(type = "number | null", optional)]
    pub context_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuthUserDto {
    #[ts(type = "number")]
    pub id: i64,
    pub public_id: String,
    pub email: String,
    pub admin: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ContextDto {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub main: bool,
    pub archived_at: Option<String>,
    pub scenario_key: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct UserProfileDto {
    #[ts(type = "number")]
    pub id: i64,
    pub display_name: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub locale: String,
    pub timezone: String,
    pub sex: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct UserPreferenceDto {
    pub theme: String,
    pub landing_page: String,
    #[ts(type = "number | null")]
    pub active_context_id: Option<i64>,
    pub exchange_default_bound_type: String,
    pub row_color_mode: String,
    pub default_card_transaction_date_order: String,
    pub default_cash_transaction_date_order: String,
    #[ts(type = "number | null")]
    pub default_cash_transaction_user_bank_account_id: Option<i64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuthTokensResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    #[ts(type = "number")]
    pub expires_in: i64,
    pub user: AuthUserDto,
    pub active_context: Option<ContextDto>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MeResponse {
    pub user: AuthUserDto,
    pub profile: Option<UserProfileDto>,
    pub preference: Option<UserPreferenceDto>,
    pub active_context: Option<ContextDto>,
}

impl From<&UserRecord> for AuthUserDto {
    fn from(user: &UserRecord) -> Self {
        Self {
            id: user.id,
            public_id: user.public_id.clone(),
            email: user.email.clone(),
            admin: user.admin,
        }
    }
}

impl From<&ContextRecord> for ContextDto {
    fn from(ctx: &ContextRecord) -> Self {
        Self {
            id: ctx.id,
            name: ctx.name.clone(),
            description: ctx.description.clone(),
            main: ctx.main,
            archived_at: ctx.archived_at.map(|ts| ts.and_utc().to_rfc3339()),
            scenario_key: ctx.scenario_key.clone(),
        }
    }
}

impl From<&UserProfileRecord> for UserProfileDto {
    fn from(p: &UserProfileRecord) -> Self {
        Self {
            id: p.id,
            display_name: p.display_name.clone(),
            first_name: p.first_name.clone(),
            last_name: p.last_name.clone(),
            locale: p.locale.clone(),
            timezone: p.timezone.clone(),
            sex: p.sex.clone(),
        }
    }
}

impl From<&UserPreferenceRecord> for UserPreferenceDto {
    fn from(p: &UserPreferenceRecord) -> Self {
        Self {
            theme: p.theme.clone(),
            landing_page: p.landing_page.clone(),
            active_context_id: p.active_context_id.map(i64::from),
            exchange_default_bound_type: p.exchange_default_bound_type.clone(),
            row_color_mode: p.row_color_mode.clone(),
            default_card_transaction_date_order: p.default_card_transaction_date_order.clone(),
            default_cash_transaction_date_order: p.default_cash_transaction_date_order.clone(),
            default_cash_transaction_user_bank_account_id: p
                .default_cash_transaction_user_bank_account_id
                .map(i64::from),
        }
    }
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthTokensResponse>, ApiError> {
    let email = payload.email.trim();
    if email.is_empty() || payload.password.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_credentials_payload",
        ));
    }

    let Some(user) = find_user_by_email(&state.db, email).await? else {
        return Err(ApiError::unauthorized("invalid_credentials"));
    };

    let valid_password =
        verify_devise_bcrypt_async(payload.password, user.encrypted_password.clone())
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::Internal,
                    "password_verification_failed",
                )
            })?;

    if !valid_password {
        return Err(ApiError::unauthorized("invalid_credentials"));
    }

    if user.confirmed_at.is_none() {
        return Err(ApiError::unauthorized("email_not_confirmed"));
    }

    let preference = find_preference_by_user_id(&state.db, user.id).await?;
    let active_context =
        resolve_login_context(&state.db, user.id, preference.as_ref(), None).await?;

    let response = build_tokens_response(
        &state.config.jwt_secret,
        &user,
        active_context.as_ref(),
    )?;

    Ok(Json(response))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> Result<Json<AuthTokensResponse>, ApiError> {
    let claims = verify_token(
        &state.config.jwt_secret,
        payload.refresh_token.trim(),
        TokenKind::Refresh,
    )?;

    let Some(user) = find_user_by_id(&state.db, claims.sub).await? else {
        return Err(ApiError::unauthorized("invalid_token"));
    };

    if user.confirmed_at.is_none() {
        return Err(ApiError::unauthorized("email_not_confirmed"));
    }

    let preference = find_preference_by_user_id(&state.db, user.id).await?;
    let requested = payload.context_id.or(claims.context_id);
    let active_context =
        resolve_login_context(&state.db, user.id, preference.as_ref(), requested).await?;

    if payload.context_id.is_some() && active_context.is_none() {
        return Err(ApiError::not_found("context"));
    }

    let response = build_tokens_response(
        &state.config.jwt_secret,
        &user,
        active_context.as_ref(),
    )?;

    Ok(Json(response))
}

pub async fn me(
    State(state): State<AppState>,
    auth: BearerAuth,
) -> Result<Json<MeResponse>, ApiError> {
    let Some(user) = find_user_by_id(&state.db, auth.user_id).await? else {
        return Err(ApiError::unauthorized("invalid_token"));
    };

    let profile = find_profile_by_user_id(&state.db, user.id).await?;
    let preference = find_preference_by_user_id(&state.db, user.id).await?;
    let active_context =
        resolve_login_context(&state.db, user.id, preference.as_ref(), auth.context_id).await?;

    Ok(Json(MeResponse {
        user: AuthUserDto::from(&user),
        profile: profile.as_ref().map(UserProfileDto::from),
        preference: preference.as_ref().map(UserPreferenceDto::from),
        active_context: active_context.as_ref().map(ContextDto::from),
    }))
}

pub(crate) fn build_tokens_response(
    secret: &str,
    user: &UserRecord,
    active_context: Option<&ContextRecord>,
) -> Result<AuthTokensResponse, ApiError> {
    let context_id = active_context.map(|c| c.id);

    let access_token = issue_token(
        secret,
        user.id,
        context_id,
        TokenKind::Access,
        Duration::seconds(ACCESS_TOKEN_TTL_SECS),
    )
    .map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Internal,
            "token_issue_failed",
        )
    })?;

    let refresh_token = issue_token(
        secret,
        user.id,
        context_id,
        TokenKind::Refresh,
        Duration::days(REFRESH_TOKEN_TTL_DAYS),
    )
    .map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Internal,
            "token_issue_failed",
        )
    })?;

    Ok(AuthTokensResponse {
        access_token,
        refresh_token,
        token_type: "Bearer",
        expires_in: ACCESS_TOKEN_TTL_SECS,
        user: AuthUserDto::from(user),
        active_context: active_context.map(ContextDto::from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dto_conversions_map_fields_accurately() {
        let user = UserRecord {
            id: 7,
            email: "alice@example.com".to_owned(),
            encrypted_password: "redacted".to_owned(),
            confirmed_at: None,
            admin: true,
            public_id: "uuid-1".to_owned(),
        };
        let dto = AuthUserDto::from(&user);
        assert_eq!(dto.id, 7);
        assert_eq!(dto.email, "alice@example.com");
        assert!(dto.admin);

        let pref = UserPreferenceRecord {
            id: 1,
            user_id: 7,
            theme: "dark".to_owned(),
            landing_page: "balance".to_owned(),
            active_context_id: Some(3),
            exchange_default_bound_type: "standalone".to_owned(),
            row_color_mode: "row_coloured".to_owned(),
            default_cash_transaction_user_bank_account_id: Some(9),
            default_card_transaction_date_order: "card_installment_date".to_owned(),
            default_cash_transaction_date_order: "cash_installment_date".to_owned(),
        };
        let pref_dto = UserPreferenceDto::from(&pref);
        assert_eq!(pref_dto.active_context_id, Some(3));
        assert_eq!(pref_dto.default_cash_transaction_user_bank_account_id, Some(9));
    }
}
