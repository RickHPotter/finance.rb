use sqlx::PgPool;
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::identity::{
    ContextRecord, find_active_context_by_id, find_main_context_by_user_id,
    find_preference_by_user_id,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMutationError {
    DuplicateName,
    SourceNotFound,
    MainContextForbidden,
    ArchiveRequired,
    HasDerivedContexts,
    HasDependentRecords,
    ContextArchived,
}

#[must_use]
pub fn validate_context_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

pub async fn list_contexts_for_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<ContextRecord>, DbError> {
    let rows = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE user_id = $1 \
         ORDER BY main DESC, created_at ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn find_owned_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<ContextRecord>, DbError> {
    let row = sqlx::query_as::<_, ContextRecord>(
        "SELECT id, user_id, source_context_id, name, description, main, \
                cloned_at, archived_at, scenario_key \
         FROM contexts \
         WHERE id = $1 AND user_id = $2 \
         LIMIT 1",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(row)
}

pub async fn resolve_active_context(
    pool: &PgPool,
    user_id: i64,
    explicit_context_id: Option<i64>,
    token_context_id: Option<i64>,
) -> Result<Option<ContextRecord>, DbError> {
    if let Some(cid) = explicit_context_id {
        return find_owned_context(pool, user_id, cid).await;
    }

    if let Some(cid) = token_context_id
        && let Some(ctx) = find_active_context_by_id(pool, user_id, cid).await?
    {
        return Ok(Some(ctx));
    }

    if let Some(pref) = find_preference_by_user_id(pool, user_id).await?
        && let Some(pref_cid) = pref.active_context_id
        && let Some(ctx) = find_active_context_by_id(pool, user_id, i64::from(pref_cid)).await?
    {
        return Ok(Some(ctx));
    }

    find_main_context_by_user_id(pool, user_id).await
}

pub async fn create_derived_context(
    pool: &PgPool,
    user_id: i64,
    name: &str,
    description: Option<&str>,
    source_context_id: Option<i64>,
) -> Result<Result<ContextRecord, ContextMutationError>, DbError> {
    if let Some(source_id) = source_context_id
        && find_owned_context(pool, user_id, source_id).await?.is_none()
    {
        return Ok(Err(ContextMutationError::SourceNotFound));
    }

    let existing_name: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND name = $2 LIMIT 1",
    )
    .bind(user_id)
    .bind(name)
    .fetch_optional(pool)
    .await?;

    if existing_name.is_some() {
        return Ok(Err(ContextMutationError::DuplicateName));
    }

    let scenario_key = Uuid::new_v4().to_string();
    let cloned_at_now = source_context_id.is_some();

    let created = sqlx::query_as::<_, ContextRecord>(
        "INSERT INTO contexts \
            (user_id, source_context_id, name, description, main, cloned_at, scenario_key, created_at, updated_at) \
         VALUES \
            ($1, $2, $3, $4, false, CASE WHEN $5 THEN NOW() ELSE NULL END, $6, NOW(), NOW()) \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(user_id)
    .bind(source_context_id)
    .bind(name)
    .bind(description)
    .bind(cloned_at_now)
    .bind(scenario_key)
    .fetch_one(pool)
    .await;

    match created {
        Ok(record) => Ok(Ok(record)),
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            Ok(Err(ContextMutationError::DuplicateName))
        }
        Err(err) => Err(DbError::Sqlx(err)),
    }
}

pub async fn archive_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }

    let mut tx = pool.begin().await?;

    let updated = sqlx::query_as::<_, ContextRecord>(
        "UPDATE contexts \
         SET archived_at = COALESCE(archived_at, NOW()), updated_at = NOW() \
         WHERE id = $1 AND user_id = $2 \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    // If active_context_id pointed at the newly archived context, reset it to main.
    let main_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM contexts WHERE user_id = $1 AND main = true LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(main_cid) = main_id
        && let Ok(main_i32) = i32::try_from(main_cid)
        && let Ok(archived_i32) = i32::try_from(context_id)
    {
        sqlx::query(
            "UPDATE user_preferences \
             SET active_context_id = $1, updated_at = NOW() \
             WHERE user_id = $2 AND active_context_id = $3",
        )
        .bind(main_i32)
        .bind(user_id)
        .bind(archived_i32)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(Some(Ok(updated)))
}

pub async fn unarchive_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }

    let updated = sqlx::query_as::<_, ContextRecord>(
        "UPDATE contexts \
         SET archived_at = NULL, updated_at = NOW() \
         WHERE id = $1 AND user_id = $2 \
         RETURNING id, user_id, source_context_id, name, description, main, cloned_at, archived_at, scenario_key",
    )
    .bind(context_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    Ok(Some(Ok(updated)))
}

pub async fn switch_active_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<ContextRecord, ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.archived_at.is_some() {
        return Ok(Some(Err(ContextMutationError::ContextArchived)));
    }

    if let Ok(cid_i32) = i32::try_from(context_id) {
        sqlx::query(
            "UPDATE user_preferences \
             SET active_context_id = $1, updated_at = NOW() \
             WHERE user_id = $2",
        )
        .bind(cid_i32)
        .bind(user_id)
        .execute(pool)
        .await?;
    }

    Ok(Some(Ok(existing)))
}

pub async fn delete_derived_context(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
) -> Result<Option<Result<(), ContextMutationError>>, DbError> {
    let Some(existing) = find_owned_context(pool, user_id, context_id).await? else {
        return Ok(None);
    };

    if existing.main {
        return Ok(Some(Err(ContextMutationError::MainContextForbidden)));
    }
    if existing.archived_at.is_none() {
        return Ok(Some(Err(ContextMutationError::ArchiveRequired)));
    }

    let child_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM contexts WHERE source_context_id = $1",
    )
    .bind(context_id)
    .fetch_one(pool)
    .await?;

    if child_count > 0 {
        return Ok(Some(Err(ContextMutationError::HasDerivedContexts)));
    }

    let res = sqlx::query("DELETE FROM contexts WHERE id = $1 AND user_id = $2")
        .bind(context_id)
        .bind(user_id)
        .execute(pool)
        .await;

    match res {
        Ok(_) => Ok(Some(Ok(()))),
        Err(sqlx::Error::Database(db_err)) if db_err.is_foreign_key_violation() => {
            Ok(Some(Err(ContextMutationError::HasDependentRecords)))
        }
        Err(err) => Err(DbError::Sqlx(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_trims_context_names() {
        assert_eq!(validate_context_name("  "), None);
        assert_eq!(validate_context_name(""), None);
        assert_eq!(validate_context_name(&"a".repeat(256)), None);
        assert_eq!(
            validate_context_name("  2027 Budget Plan "),
            Some("2027 Budget Plan".to_owned())
        );
    }
}
