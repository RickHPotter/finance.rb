use sqlx::PgPool;
use std::str::FromStr;

use crate::pool::DbError;
use crate::repos::identity::{
    UserPreferenceRecord, UserProfileRecord, find_preference_by_user_id, find_profile_by_user_id,
};

pub const SUPPORTED_LOCALES: &[&str] = &["en", "pt-BR"];
pub const THEMES: &[&str] = &["system", "light", "dark"];
pub const EXCHANGE_BOUND_TYPES: &[&str] = &["standalone", "card_bound"];
pub const ROW_COLOR_MODES: &[&str] = &["badges_only", "row_coloured"];
pub const CARD_DATE_ORDERS: &[&str] = &["card_installment_date", "card_transaction_date"];
pub const CASH_DATE_ORDERS: &[&str] = &["cash_installment_date", "cash_transaction_date"];
pub const TIME_FORMATS: &[&str] = &["24h", "12h"];
pub const REGIONS: &[&str] = &["br", "us", "iso"];
pub const LANDING_PAGES: &[&str] = &[
    "cash_transactions",
    "card_transactions",
    "balance",
    "investments",
    "budgets",
    "subscriptions",
];
pub const SEX_VALUES: &[&str] = &[
    "not_specified",
    "masculine",
    "feminine",
    "male",
    "female",
    "other",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileValidationError {
    InvalidLocale,
    InvalidTimezone,
    InvalidSex,
    InvalidTheme,
    InvalidLandingPage,
    InvalidExchangeBoundType,
    InvalidRowColorMode,
    InvalidCardDateOrder,
    InvalidCashDateOrder,
    InvalidTimeFormat,
    InvalidRegion,
    InvalidBankAccount,
}

#[derive(Debug, Clone, Default)]
pub struct ProfilePatch {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub locale: Option<String>,
    pub timezone: Option<String>,
    pub sex: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PreferencePatch {
    pub theme: Option<String>,
    pub landing_page: Option<String>,
    pub exchange_default_bound_type: Option<String>,
    pub row_color_mode: Option<String>,
    pub default_card_transaction_date_order: Option<String>,
    pub default_cash_transaction_date_order: Option<String>,
    pub default_cash_transaction_user_bank_account_id: Option<Option<i64>>,
    pub time_format: Option<String>,
    pub region: Option<String>,
}

#[must_use]
pub fn compute_display_name(first_name: Option<&str>, last_name: Option<&str>) -> String {
    let first = first_name.map_or_default(str::trim);
    let last = last_name.map_or_default(str::trim);
    let combined = match (first.is_empty(), last.is_empty()) {
        (true, true) => String::new(),
        (false, true) => first.to_owned(),
        (true, false) => last.to_owned(),
        (false, false) => format!("{first} {last}"),
    };
    if combined.is_empty() {
        "User".to_owned()
    } else {
        combined
    }
}

#[must_use]
pub fn is_valid_locale(locale: &str) -> bool {
    SUPPORTED_LOCALES.contains(&locale)
}

#[must_use]
pub fn is_valid_time_format(raw: &str) -> bool {
    TIME_FORMATS.contains(&raw)
}

#[must_use]
pub fn is_valid_region(raw: &str) -> bool {
    REGIONS.contains(&raw)
}

#[must_use]
pub fn is_valid_timezone(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    trimmed == "Brasilia" || chrono_tz::Tz::from_str(trimmed).is_ok()
}

#[must_use]
pub fn is_valid_landing_page(raw: &str) -> bool {
    if LANDING_PAGES.contains(&raw) {
        return true;
    }
    if let Some(suffix) = raw.strip_prefix("card_transactions_") {
        return !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn validate_in_set(value: &str, allowed: &[&str]) -> bool {
    allowed.contains(&value)
}

pub fn validate_profile_patch(patch: &ProfilePatch) -> Result<(), ProfileValidationError> {
    if let Some(ref locale) = patch.locale
        && !is_valid_locale(locale)
    {
        return Err(ProfileValidationError::InvalidLocale);
    }
    if let Some(ref tz) = patch.timezone
        && !is_valid_timezone(tz)
    {
        return Err(ProfileValidationError::InvalidTimezone);
    }
    if let Some(ref sex) = patch.sex
        && !validate_in_set(sex, SEX_VALUES)
    {
        return Err(ProfileValidationError::InvalidSex);
    }
    Ok(())
}

pub fn validate_preference_patch(patch: &PreferencePatch) -> Result<(), ProfileValidationError> {
    if let Some(ref theme) = patch.theme
        && !validate_in_set(theme, THEMES)
    {
        return Err(ProfileValidationError::InvalidTheme);
    }
    if let Some(ref landing) = patch.landing_page
        && !is_valid_landing_page(landing)
    {
        return Err(ProfileValidationError::InvalidLandingPage);
    }
    if let Some(ref bound) = patch.exchange_default_bound_type
        && !validate_in_set(bound, EXCHANGE_BOUND_TYPES)
    {
        return Err(ProfileValidationError::InvalidExchangeBoundType);
    }
    if let Some(ref row_mode) = patch.row_color_mode
        && !validate_in_set(row_mode, ROW_COLOR_MODES)
    {
        return Err(ProfileValidationError::InvalidRowColorMode);
    }
    if let Some(ref card_order) = patch.default_card_transaction_date_order
        && !validate_in_set(card_order, CARD_DATE_ORDERS)
    {
        return Err(ProfileValidationError::InvalidCardDateOrder);
    }
    if let Some(ref cash_order) = patch.default_cash_transaction_date_order
        && !validate_in_set(cash_order, CASH_DATE_ORDERS)
    {
        return Err(ProfileValidationError::InvalidCashDateOrder);
    }
    if let Some(ref time_format) = patch.time_format
        && !is_valid_time_format(time_format)
    {
        return Err(ProfileValidationError::InvalidTimeFormat);
    }
    if let Some(ref region) = patch.region
        && !is_valid_region(region)
    {
        return Err(ProfileValidationError::InvalidRegion);
    }
    Ok(())
}

async fn ensure_and_update_profile(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &PgPool,
    user_id: i64,
    profile_patch: Option<ProfilePatch>,
) -> Result<UserProfileRecord, DbError> {
    let profile = match find_profile_by_user_id(pool, user_id).await? {
        Some(p) => p,
        None => sqlx::query_as::<_, UserProfileRecord>(
            "INSERT INTO user_profiles (user_id, display_name, locale, timezone, sex, created_at, updated_at) \
             VALUES ($1, 'User', 'en', 'UTC', 'not_specified', NOW(), NOW()) \
             RETURNING id, user_id, display_name, first_name, last_name, locale, timezone, sex",
        )
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await?,
    };

    let Some(patch) = profile_patch else {
        return Ok(profile);
    };

    let first = patch.first_name.or(profile.first_name);
    let last = patch.last_name.or(profile.last_name);
    let display = compute_display_name(first.as_deref(), last.as_deref());
    let locale = patch.locale.unwrap_or(profile.locale);
    let timezone = patch.timezone.unwrap_or(profile.timezone);
    let sex = patch.sex.unwrap_or(profile.sex);

    sqlx::query_as::<_, UserProfileRecord>(
        "UPDATE user_profiles \
         SET first_name = $1, last_name = $2, display_name = $3, locale = $4, timezone = $5, sex = $6, updated_at = NOW() \
         WHERE user_id = $7 \
         RETURNING id, user_id, display_name, first_name, last_name, locale, timezone, sex",
    )
    .bind(first)
    .bind(last)
    .bind(display)
    .bind(locale)
    .bind(timezone)
    .bind(sex)
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

async fn ensure_and_update_preference(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pool: &PgPool,
    user_id: i64,
    preference_patch: Option<PreferencePatch>,
) -> Result<UserPreferenceRecord, DbError> {
    let preference = match find_preference_by_user_id(pool, user_id).await? {
        Some(p) => p,
        None => sqlx::query_as::<_, UserPreferenceRecord>(
            "INSERT INTO user_preferences (user_id, created_at, updated_at) \
             VALUES ($1, NOW(), NOW()) \
             RETURNING id, user_id, theme, landing_page, active_context_id, \
                       exchange_default_bound_type, row_color_mode, \
                       default_cash_transaction_user_bank_account_id, \
                       default_card_transaction_date_order, default_cash_transaction_date_order, \
                       time_format, region",
        )
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await?,
    };

    let Some(patch) = preference_patch else {
        return Ok(preference);
    };

    let theme = patch.theme.unwrap_or(preference.theme);
    let landing_page = patch.landing_page.unwrap_or(preference.landing_page);
    let bound_type = patch
        .exchange_default_bound_type
        .unwrap_or(preference.exchange_default_bound_type);
    let row_mode = patch.row_color_mode.unwrap_or(preference.row_color_mode);
    let card_order = patch
        .default_card_transaction_date_order
        .unwrap_or(preference.default_card_transaction_date_order);
    let cash_order = patch
        .default_cash_transaction_date_order
        .unwrap_or(preference.default_cash_transaction_date_order);
    let bank_account_id = match patch.default_cash_transaction_user_bank_account_id {
        Some(Some(id)) => Some(i32::try_from(id).map_err(|_| DbError::InvalidPoolSetting {
            detail: "bank_account_id out of i32 range",
        })?),
        Some(None) => None,
        None => preference.default_cash_transaction_user_bank_account_id,
    };
    let time_format = patch.time_format.unwrap_or(preference.time_format);
    let region = patch.region.unwrap_or(preference.region);

    sqlx::query_as::<_, UserPreferenceRecord>(
        "UPDATE user_preferences \
         SET theme = $1, landing_page = $2, exchange_default_bound_type = $3, \
             row_color_mode = $4, default_card_transaction_date_order = $5, \
             default_cash_transaction_date_order = $6, \
             default_cash_transaction_user_bank_account_id = $7, \
             time_format = $8, region = $9, updated_at = NOW() \
         WHERE user_id = $10 \
         RETURNING id, user_id, theme, landing_page, active_context_id, \
                   exchange_default_bound_type, row_color_mode, \
                   default_cash_transaction_user_bank_account_id, \
                   default_card_transaction_date_order, default_cash_transaction_date_order, \
                   time_format, region",
    )
    .bind(theme)
    .bind(landing_page)
    .bind(bound_type)
    .bind(row_mode)
    .bind(card_order)
    .bind(cash_order)
    .bind(bank_account_id)
    .bind(time_format)
    .bind(region)
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

pub async fn update_profile_and_preference(
    pool: &PgPool,
    user_id: i64,
    profile_patch: Option<ProfilePatch>,
    preference_patch: Option<PreferencePatch>,
) -> Result<
    Result<(UserProfileRecord, UserPreferenceRecord), ProfileValidationError>,
    DbError,
> {
    if let Some(ref patch) = profile_patch
        && let Err(err) = validate_profile_patch(patch)
    {
        return Ok(Err(err));
    }
    if let Some(ref patch) = preference_patch
        && let Err(err) = validate_preference_patch(patch)
    {
        return Ok(Err(err));
    }

    if let Some(Some(bank_id)) = preference_patch
        .as_ref()
        .and_then(|p| p.default_cash_transaction_user_bank_account_id)
    {
        let owned: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM user_bank_accounts WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(bank_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        if owned.is_none() {
            return Ok(Err(ProfileValidationError::InvalidBankAccount));
        }
    }

    let mut tx = pool.begin().await?;
    let profile = ensure_and_update_profile(&mut tx, pool, user_id, profile_patch).await?;
    let preference = ensure_and_update_preference(&mut tx, pool, user_id, preference_patch).await?;
    tx.commit().await?;

    Ok(Ok((profile, preference)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_display_name_matching_rails_user_profile() {
        assert_eq!(compute_display_name(Some("  Minato "), Some("Namikaze ")), "Minato Namikaze");
        assert_eq!(compute_display_name(Some("Orochimaru"), None), "Orochimaru");
        assert_eq!(compute_display_name(Some(" "), Some("")), "User");
        assert_eq!(compute_display_name(None, None), "User");
    }

    #[test]
    fn validates_locales_timezones_and_landing_pages() {
        assert!(is_valid_locale("en"));
        assert!(is_valid_locale("pt-BR"));
        assert!(!is_valid_locale("es"));

        assert!(is_valid_timezone("UTC"));
        assert!(is_valid_timezone("America/Sao_Paulo"));
        assert!(is_valid_timezone("Brasilia"));
        assert!(!is_valid_timezone("Mars/Olympus"));

        assert!(is_valid_landing_page("cash_transactions"));
        assert!(is_valid_landing_page("balance"));
        assert!(is_valid_landing_page("card_transactions_42"));
        assert!(!is_valid_landing_page("card_transactions_abc"));
        assert!(!is_valid_landing_page("card_transactions_"));
        assert!(!is_valid_landing_page("unknown_page"));
    }
}
