use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use finance_db::{
    PreferencePatch, ProfilePatch, ProfileValidationError, find_preference_by_user_id,
    find_profile_by_user_id, update_profile_and_preference,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::error::ApiError;
use crate::routes::auth::{UserPreferenceDto, UserProfileDto};
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ProfilePatchRequest {
    #[ts(optional)]
    pub first_name: Option<String>,
    #[ts(optional)]
    pub last_name: Option<String>,
    #[ts(optional)]
    pub locale: Option<String>,
    #[ts(optional)]
    pub timezone: Option<String>,
    #[ts(optional)]
    pub sex: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct PreferencePatchRequest {
    #[ts(optional)]
    pub theme: Option<String>,
    #[ts(optional)]
    pub landing_page: Option<String>,
    #[ts(optional)]
    pub exchange_default_bound_type: Option<String>,
    #[ts(optional)]
    pub row_color_mode: Option<String>,
    #[ts(optional)]
    pub default_card_transaction_date_order: Option<String>,
    #[ts(optional)]
    pub default_cash_transaction_date_order: Option<String>,
    #[ts(type = "number | null", optional)]
    pub default_cash_transaction_user_bank_account_id: Option<Option<i64>>,
    #[ts(optional)]
    pub time_format: Option<String>,
    #[ts(optional)]
    pub region: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateProfileRequest {
    #[ts(optional)]
    pub profile: Option<ProfilePatchRequest>,
    #[ts(optional)]
    pub preference: Option<PreferencePatchRequest>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateLocaleRequest {
    pub locale: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ProfileBundleResponse {
    pub profile: Option<UserProfileDto>,
    pub preference: Option<UserPreferenceDto>,
}

fn map_validation_error(err: ProfileValidationError) -> ApiError {
    let key = match err {
        ProfileValidationError::InvalidLocale => "invalid_locale",
        ProfileValidationError::InvalidTimezone => "invalid_timezone",
        ProfileValidationError::InvalidSex => "invalid_sex",
        ProfileValidationError::InvalidTheme => "invalid_theme",
        ProfileValidationError::InvalidLandingPage => "invalid_landing_page",
        ProfileValidationError::InvalidExchangeBoundType => "invalid_exchange_default_bound_type",
        ProfileValidationError::InvalidRowColorMode => "invalid_row_color_mode",
        ProfileValidationError::InvalidCardDateOrder => "invalid_card_transaction_date_order",
        ProfileValidationError::InvalidCashDateOrder => "invalid_cash_transaction_date_order",
        ProfileValidationError::InvalidTimeFormat => "invalid_time_format",
        ProfileValidationError::InvalidRegion => "invalid_region",
        ProfileValidationError::InvalidBankAccount => "invalid_bank_account",
    };
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
}

pub async fn show(
    State(state): State<AppState>,
    auth: BearerAuth,
) -> Result<Json<ProfileBundleResponse>, ApiError> {
    let profile = find_profile_by_user_id(&state.db, auth.user_id).await?;
    let preference = find_preference_by_user_id(&state.db, auth.user_id).await?;

    Ok(Json(ProfileBundleResponse {
        profile: profile.as_ref().map(UserProfileDto::from),
        preference: preference.as_ref().map(UserPreferenceDto::from),
    }))
}

pub async fn update(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<ProfileBundleResponse>, ApiError> {
    let profile_patch = payload.profile.map(|p| ProfilePatch {
        first_name: p.first_name,
        last_name: p.last_name,
        locale: p.locale,
        timezone: p.timezone,
        sex: p.sex,
    });

    let preference_patch = payload.preference.map(|p| PreferencePatch {
        theme: p.theme,
        landing_page: p.landing_page,
        exchange_default_bound_type: p.exchange_default_bound_type,
        row_color_mode: p.row_color_mode,
        default_card_transaction_date_order: p.default_card_transaction_date_order,
        default_cash_transaction_date_order: p.default_cash_transaction_date_order,
        default_cash_transaction_user_bank_account_id: p
            .default_cash_transaction_user_bank_account_id,
        time_format: p.time_format,
        region: p.region,
    });

    let (profile, preference) = update_profile_and_preference(
        &state.db,
        auth.user_id,
        profile_patch,
        preference_patch,
    )
    .await?
    .map_err(map_validation_error)?;

    Ok(Json(ProfileBundleResponse {
        profile: Some(UserProfileDto::from(&profile)),
        preference: Some(UserPreferenceDto::from(&preference)),
    }))
}

pub async fn update_locale(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<UpdateLocaleRequest>,
) -> Result<Json<ProfileBundleResponse>, ApiError> {
    let profile_patch = Some(ProfilePatch {
        locale: Some(payload.locale),
        ..ProfilePatch::default()
    });

    let (profile, preference) =
        update_profile_and_preference(&state.db, auth.user_id, profile_patch, None)
            .await?
            .map_err(map_validation_error)?;

    Ok(Json(ProfileBundleResponse {
        profile: Some(UserProfileDto::from(&profile)),
        preference: Some(UserPreferenceDto::from(&preference)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_validation_errors_to_422_error_keys() {
        let err = map_validation_error(ProfileValidationError::InvalidLocale);
        assert_eq!(err.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err.error_key, "invalid_locale");

        let landing_err = map_validation_error(ProfileValidationError::InvalidLandingPage);
        assert_eq!(landing_err.error_key, "invalid_landing_page");

        let time_err = map_validation_error(ProfileValidationError::InvalidTimeFormat);
        assert_eq!(time_err.error_key, "invalid_time_format");

        let region_err = map_validation_error(ProfileValidationError::InvalidRegion);
        assert_eq!(region_err.error_key, "invalid_region");
    }
}
