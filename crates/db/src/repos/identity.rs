use chrono::NaiveDateTime;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterError {
    DuplicateEmail,
}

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
    pub time_format: String,
    pub region: String,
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
                default_card_transaction_date_order, default_cash_transaction_date_order, \
                time_format, region \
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

pub async fn create_registered_user(
    pool: &PgPool,
    email: &str,
    encrypted_password: &str,
    first_name: &str,
    last_name: &str,
    locale: &str,
) -> Result<Result<(UserRecord, ContextRecord), RegisterError>, DbError> {
    let normalized = normalize_email(email);
    let trimmed_first = first_name.trim();
    let trimmed_last = last_name.trim();
    let display_name = format!("{trimmed_first} {trimmed_last}").trim().to_owned();
    let stored_locale = match locale.trim() {
        "pt-BR" | "pt" => "pt-BR",
        _ => "en",
    };
    let public_id = Uuid::new_v4().to_string();

    let mut tx = pool.begin().await?;
    let user_row = sqlx::query_as::<_, UserRecord>(
        "INSERT INTO users \
            (email, encrypted_password, confirmed_at, admin, public_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), false, $3, NOW(), NOW()) \
         RETURNING id, email, encrypted_password, confirmed_at, admin, public_id",
    )
    .bind(&normalized)
    .bind(encrypted_password)
    .bind(&public_id)
    .fetch_one(&mut *tx)
    .await;

    let user = match user_row {
        Ok(u) => u,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(RegisterError::DuplicateEmail));
        }
        Err(e) => return Err(DbError::Sqlx(e)),
    };

    sqlx::query(
        "INSERT INTO user_profiles \
            (user_id, display_name, first_name, last_name, locale, timezone, sex, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'UTC', 'not_specified', NOW(), NOW())",
    )
    .bind(user.id)
    .bind(&display_name)
    .bind(trimmed_first)
    .bind(trimmed_last)
    .bind(stored_locale)
    .execute(&mut *tx)
    .await?;

    let context = sqlx::query_as::<_, ContextRecord>(
        "INSERT INTO contexts (user_id, name, main, created_at, updated_at) \
         VALUES ($1, 'Main', true, NOW(), NOW()) \
         RETURNING id, user_id, source_context_id, name, description, main, \
                   cloned_at, archived_at, scenario_key",
    )
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;

    let active_ctx_i32 = i32::try_from(context.id).ok();
    sqlx::query(
        "INSERT INTO user_preferences (user_id, active_context_id, created_at, updated_at) \
         VALUES ($1, $2, NOW(), NOW())",
    )
    .bind(user.id)
    .bind(active_ctx_i32)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Ok((user, context)))
}

#[must_use]
pub fn hash_reset_token(raw_token: &str) -> String {
    let digest = Sha256::digest(raw_token.trim().as_bytes());
    hex::encode(digest)
}

pub async fn set_reset_password_token(
    pool: &PgPool,
    user_id: i64,
    token_digest: &str,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE users \
         SET reset_password_token = $1, reset_password_sent_at = NOW(), updated_at = NOW() \
         WHERE id = $2",
    )
    .bind(token_digest)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn consume_reset_password_token(
    pool: &PgPool,
    token_digest: &str,
    new_encrypted_password: &str,
) -> Result<Option<i64>, DbError> {
    let user_id: Option<i64> = sqlx::query_scalar(
        "UPDATE users \
         SET encrypted_password = $2, reset_password_token = NULL, reset_password_sent_at = NULL, updated_at = NOW() \
         WHERE reset_password_token = $1 \
           AND reset_password_sent_at IS NOT NULL \
           AND reset_password_sent_at >= NOW() - INTERVAL '6 hours' \
         RETURNING id",
    )
    .bind(token_digest)
    .bind(new_encrypted_password)
    .fetch_optional(pool)
    .await?;
    Ok(user_id)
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
