use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::Duration;
use finance_db::{
    ContextRecord, RegisterError, UserPreferenceRecord, UserProfileRecord, UserRecord,
    consume_reset_password_token, create_registered_user, find_preference_by_user_id,
    find_profile_by_user_id, find_user_by_email, find_user_by_id, hash_reset_token,
    resolve_login_context, set_reset_password_token,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::auth::{BearerAuth, TokenKind, issue_token, verify_token};
use crate::error::ApiError;
use crate::password::{hash_password, verify_devise_bcrypt_async};
use crate::state::AppState;

const ACCESS_TOKEN_TTL_SECS: i64 = 15 * 60;
const REFRESH_TOKEN_TTL_DAYS: i64 = 30;
const SESSION_REFRESH_TOKEN_TTL_DAYS: i64 = 1;
const MIN_PASSWORD_LEN: usize = 6;
const REGISTER_BCRYPT_COST: u32 = 12;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    #[ts(optional)]
    pub remember_me: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct RegisterRequest {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub password: String,
    pub password_confirmation: String,
    #[ts(optional)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub password: String,
    pub password_confirmation: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct AuthStatusResponse {
    pub status: &'static str,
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
    pub time_format: String,
    pub region: String,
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
            time_format: p.time_format.clone(),
            region: p.region.clone(),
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

    let refresh_ttl_days = if payload.remember_me.unwrap_or(true) {
        REFRESH_TOKEN_TTL_DAYS
    } else {
        SESSION_REFRESH_TOKEN_TTL_DAYS
    };
    let response = build_tokens_response_with_ttl(
        &state.config.jwt_secret,
        &user,
        active_context.as_ref(),
        refresh_ttl_days,
    )?;

    Ok(Json(response))
}

pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthTokensResponse>), ApiError> {
    let first_name = payload.first_name.trim();
    let last_name = payload.last_name.trim();
    let email = payload.email.trim();
    if first_name.is_empty() || last_name.is_empty() || email.is_empty() || !email.contains('@') {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_registration",
        ));
    }
    if payload.password.len() < MIN_PASSWORD_LEN {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "password_too_short",
        ));
    }
    if payload.password != payload.password_confirmation {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "password_mismatch",
        ));
    }

    let raw_password = payload.password;
    let encrypted_password =
        tokio::task::spawn_blocking(move || hash_password(&raw_password, REGISTER_BCRYPT_COST))
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::Internal,
                    "password_hash_failed",
                )
            })?
            .map_err(|_| {
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::Internal,
                    "password_hash_failed",
                )
            })?;

    let locale = payload.locale.as_deref().unwrap_or("en");
    let (user, context) = create_registered_user(
        &state.db,
        email,
        &encrypted_password,
        first_name,
        last_name,
        locale,
    )
    .await?
    .map_err(|err| match err {
        RegisterError::DuplicateEmail => {
            ApiError::new(StatusCode::CONFLICT, ErrorCode::Conflict, "email_taken")
        }
    })?;

    let response = build_tokens_response_with_ttl(
        &state.config.jwt_secret,
        &user,
        Some(&context),
        REFRESH_TOKEN_TTL_DAYS,
    )?;

    Ok((StatusCode::CREATED, Json(response)))
}

pub async fn forgot_password(
    State(state): State<AppState>,
    Json(payload): Json<ForgotPasswordRequest>,
) -> Result<Json<AuthStatusResponse>, ApiError> {
    let email = payload.email.trim();
    if email.is_empty() || !email.contains('@') {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_email",
        ));
    }

    if let Some(user) = find_user_by_email(&state.db, email).await? {
        let raw_token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let token_digest = hash_reset_token(&raw_token);
        set_reset_password_token(&state.db, user.id, &token_digest).await?;
        if let Some(smtp) = state.config.smtp.as_ref() {
            match crate::mailer::send_password_reset_email(
                smtp,
                &user.email,
                state.config.app_host.as_deref(),
                &raw_token,
            )
            .await
            {
                Ok(()) => {
                    tracing::info!(
                        user_id = user.id,
                        email = %user.email,
                        "password reset email sent"
                    );
                }
                Err(err) => {
                    tracing::error!(
                        user_id = user.id,
                        email = %user.email,
                        error = %err,
                        "failed to send password reset email"
                    );
                }
            }
        } else {
            tracing::info!(
                user_id = user.id,
                email = %user.email,
                reset_token = %raw_token,
                "password reset token generated"
            );
        }
    }

    Ok(Json(AuthStatusResponse { status: "ok" }))
}

pub async fn reset_password(
    State(state): State<AppState>,
    Json(payload): Json<ResetPasswordRequest>,
) -> Result<Json<AuthStatusResponse>, ApiError> {
    let raw_token = payload.token.trim();
    if raw_token.is_empty() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_reset_token",
        ));
    }
    if payload.password.len() < MIN_PASSWORD_LEN {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "password_too_short",
        ));
    }
    if payload.password != payload.password_confirmation {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "password_mismatch",
        ));
    }

    let raw_password = payload.password;
    let encrypted_password =
        tokio::task::spawn_blocking(move || hash_password(&raw_password, REGISTER_BCRYPT_COST))
            .await
            .map_err(|_| {
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::Internal,
                    "password_hash_failed",
                )
            })?
            .map_err(|_| {
                ApiError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorCode::Internal,
                    "password_hash_failed",
                )
            })?;

    let token_digest = hash_reset_token(raw_token);
    let updated =
        consume_reset_password_token(&state.db, &token_digest, &encrypted_password).await?;
    if updated.is_none() {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_reset_token",
        ));
    }

    Ok(Json(AuthStatusResponse { status: "ok" }))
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
    build_tokens_response_with_ttl(secret, user, active_context, REFRESH_TOKEN_TTL_DAYS)
}

pub(crate) fn build_tokens_response_with_ttl(
    secret: &str,
    user: &UserRecord,
    active_context: Option<&ContextRecord>,
    refresh_ttl_days: i64,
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
        Duration::days(refresh_ttl_days),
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
            time_format: "24h".to_owned(),
            region: "br".to_owned(),
        };
        let pref_dto = UserPreferenceDto::from(&pref);
        assert_eq!(pref_dto.active_context_id, Some(3));
        assert_eq!(pref_dto.default_cash_transaction_user_bank_account_id, Some(9));
    }
}
