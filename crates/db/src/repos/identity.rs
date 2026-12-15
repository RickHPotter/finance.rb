use chrono::NaiveDateTime;
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;

#[derive(Debug, Clone, FromRow)]
pub struct UserRecord {
    pub id: i64,
    pub email: String,
    pub encrypted_password: String,
    pub confirmed_at: Option<NaiveDateTime>,
    pub admin: bool,
    pub public_id: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserProfileRecord {
    pub id: i64,
    pub user_id: i64,
    pub display_name: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub locale: String,
    pub timezone: String,
    pub sex: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserPreferenceRecord {
    pub id: i64,
    pub user_id: i64,
    pub theme: String,
    pub landing_page: String,
    pub active_context_id: Option<i32>,
    pub exchange_default_bound_type: String,
    pub row_color_mode: String,
    pub default_cash_transaction_user_bank_account_id: Option<i32>,
    pub default_card_transaction_date_order: String,
    pub default_cash_transaction_date_order: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct ContextRecord {
    pub id: i64,
    pub user_id: i64,
    pub source_context_id: Option<i64>,
    pub name: String,
    pub description: Option<String>,
    pub main: bool,
    pub cloned_at: Option<NaiveDateTime>,
    pub archived_at: Option<NaiveDateTime>,
    pub scenario_key: Option<String>,
}

#[must_use]
pub fn normalize_email(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

pub async fn find_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<UserRecord>, DbError> {
    let normalized = normalize_email(email);
    let user = sqlx::query_as::<_, UserRecord>(
        "SELECT id, email, encrypted_password, confirmed_at, admin, public_id \
         FROM users \
         WHERE LOWER(email) = $1 \
         LIMIT 1",
    )
    .bind(normalized)
    .fetch_optional(pool)
    .await?;

    Ok(user)
}

pub async fn find_user_by_id(pool: &PgPool, user_id: i64) -> Result<Option<UserRecord>, DbError> {
    let user = sqlx::query_as::<_, UserRecord>(
        "SELECT id, email, encrypted_password, confirmed_at, admin, public_id \
         FROM users \
         WHERE id = $1 \
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(user)
}

pub async fn find_profile_by_user_id(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<UserProfileRecord>, DbError> {
    let profile = sqlx::query_as::<_, UserProfileRecord>(
        "SELECT id, user_id, display_name, first_name, last_name, locale, timezone, sex \
         FROM user_profiles \
         WHERE user_id = $1 \
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(profile)
}

pub async fn find_preference_by_user_id(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<UserPreferenceRecord>, DbError> {
    let pref = sqlx::query_as::<_, UserPreferenceRecord>(
        "SELECT id, user_id, theme, landing_page, active_context_id, \
                exchange_default_bound_type, row_color_mode, \
                default_cash_transaction_user_bank_account_id, \
                default_card_transaction_date_order, default_cash_transaction_date_order \
         FROM user_preferences \
         WHERE user_id = $1 \
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(pref)
}

pub async fn find_active_context_by_id(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<ContextRecord>, DbError> {
    let ctx = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE id = $1 AND user_id = $2 AND archived_at IS NULL \
         LIMIT 1",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(ctx)
}

pub async fn find_main_context_by_user_id(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<ContextRecord>, DbError> {
    let ctx = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE user_id = $1 AND main = true \
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(ctx)
}

/// Resolves the active context for `user_id` using:
/// 1. Explicit `requested_context_id` if provided (returns `Ok(None)` if not owned or archived)
/// 2. `preference.active_context_id` if set and active
/// 3. User's `main` context fallback
pub async fn resolve_login_context(
    pool: &PgPool,
    user_id: i64,
    preference: Option<&UserPreferenceRecord>,
    requested_context_id: Option<i64>,
) -> Result<Option<ContextRecord>, DbError> {
    if let Some(cid) = requested_context_id {
        return find_active_context_by_id(pool, user_id, cid).await;
    }

    if let Some(pref_cid) = preference.and_then(|p| p.active_context_id)
        && let Some(ctx) = find_active_context_by_id(pool, user_id, i64::from(pref_cid)).await?
    {
        return Ok(Some(ctx));
    }

    find_main_context_by_user_id(pool, user_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_email_consistently_with_devise() {
        assert_eq!(normalize_email("  Alice@Example.COM "), "alice@example.com");
        assert_eq!(normalize_email("bob@30fev.com"), "bob@30fev.com");
    }
}
