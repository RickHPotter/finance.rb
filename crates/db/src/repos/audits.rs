use chrono::NaiveDateTime;
use finance_domain::{
    AuditEventKind, AuditResult, AuditSource, MutationSource, validate_audit_metadata_size,
    validate_audit_snapshot_size,
};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;

#[derive(Debug, Clone, FromRow)]
pub struct AuditOperationRecord {
    pub id: Uuid,
    pub actor_id: Option<i64>,
    pub context_id: Option<i64>,
    pub request_id: Option<String>,
    pub source: String,
    pub result: String,
    pub parent_operation_id: Option<Uuid>,
    pub rollback_of_operation_id: Option<Uuid>,
    pub selected_version_id: Option<i64>,
    pub metadata: Value,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone, FromRow)]
pub struct AuditVersionRecord {
    pub id: i64,
    pub item_type: String,
    pub item_subtype: Option<String>,
    pub item_id: i64,
    pub event: String,
    pub whodunnit: Option<String>,
    pub object: Option<Value>,
    pub object_changes: Option<Value>,
    pub operation_id: Uuid,
    pub owner_id: i64,
    pub context_id: Option<i64>,
    pub mutation_source: String,
    pub metadata: Value,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct BeginAuditOperationInput {
    pub actor_id: Option<i64>,
    pub context_id: Option<i64>,
    pub request_id: Option<String>,
    pub source: AuditSource,
    pub parent_operation_id: Option<Uuid>,
    pub rollback_of_operation_id: Option<Uuid>,
    pub selected_version_id: Option<i64>,
    pub metadata: Value,
}

#[derive(Debug, Clone)]
pub struct RecordAuditVersionInput {
    pub item_type: String,
    pub item_subtype: Option<String>,
    pub item_id: i64,
    pub event: AuditEventKind,
    pub whodunnit: Option<String>,
    pub object: Option<Value>,
    pub object_changes: Option<Value>,
    pub operation_id: Uuid,
    pub owner_id: i64,
    pub context_id: Option<i64>,
    pub mutation_source: MutationSource,
    pub metadata: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditError {
    MetadataTooLarge,
    SnapshotTooLarge,
}

pub async fn begin_audit_operation_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: BeginAuditOperationInput,
) -> Result<Result<AuditOperationRecord, AuditError>, DbError> {
    if validate_audit_metadata_size(&input.metadata).is_err() {
        return Ok(Err(AuditError::MetadataTooLarge));
    }

    let op = sqlx::query_as::<_, AuditOperationRecord>(
        "INSERT INTO audit_operations \
            (id, actor_id, context_id, request_id, source, result, parent_operation_id, \
             rollback_of_operation_id, selected_version_id, metadata, created_at) \
         VALUES \
            (gen_random_uuid(), $1, $2, $3, $4, $5, $6, $7, $8, $9, NOW()) \
         RETURNING id, actor_id, context_id, request_id, source, result, parent_operation_id, \
                   rollback_of_operation_id, selected_version_id, metadata, created_at",
    )
    .bind(input.actor_id)
    .bind(input.context_id)
    .bind(input.request_id)
    .bind(input.source.as_str())
    .bind(AuditResult::Committed.as_str())
    .bind(input.parent_operation_id)
    .bind(input.rollback_of_operation_id)
    .bind(input.selected_version_id)
    .bind(input.metadata)
    .fetch_one(&mut **tx)
    .await?;

    Ok(Ok(op))
}

pub async fn record_audit_version_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: RecordAuditVersionInput,
) -> Result<Result<AuditVersionRecord, AuditError>, DbError> {
    if validate_audit_metadata_size(&input.metadata).is_err() {
        return Ok(Err(AuditError::MetadataTooLarge));
    }
    if let Some(obj) = &input.object
        && validate_audit_snapshot_size(obj).is_err()
    {
        return Ok(Err(AuditError::SnapshotTooLarge));
    }
    if let Some(changes) = &input.object_changes
        && validate_audit_snapshot_size(changes).is_err()
    {
        return Ok(Err(AuditError::SnapshotTooLarge));
    }

    let version = sqlx::query_as::<_, AuditVersionRecord>(
        "INSERT INTO audit_versions \
            (item_type, item_subtype, item_id, event, whodunnit, object, object_changes, \
             operation_id, owner_id, context_id, mutation_source, metadata, created_at) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NOW()) \
         RETURNING id, item_type, item_subtype, item_id, event, whodunnit, object, \
                   object_changes, operation_id, owner_id, context_id, mutation_source, metadata, created_at",
    )
    .bind(input.item_type)
    .bind(input.item_subtype)
    .bind(input.item_id)
    .bind(input.event.as_str())
    .bind(input.whodunnit)
    .bind(input.object)
    .bind(input.object_changes)
    .bind(input.operation_id)
    .bind(input.owner_id)
    .bind(input.context_id)
    .bind(input.mutation_source.as_str())
    .bind(input.metadata)
    .fetch_one(&mut **tx)
    .await?;

    Ok(Ok(version))
}

pub async fn list_audit_operations(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    limit: i64,
) -> Result<Vec<AuditOperationRecord>, DbError> {
    sqlx::query_as::<_, AuditOperationRecord>(
        "SELECT id, actor_id, context_id, request_id, source, result, parent_operation_id, \
                rollback_of_operation_id, selected_version_id, metadata, created_at \
         FROM audit_operations \
         WHERE actor_id = $1 AND (context_id = $2 OR context_id IS NULL) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $3",
    )
    .bind(actor_id)
    .bind(context_id)
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(DbError::Sqlx)
}

pub async fn find_audit_operation_with_versions(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    operation_id: Uuid,
) -> Result<Option<(AuditOperationRecord, Vec<AuditVersionRecord>)>, DbError> {
    let op = sqlx::query_as::<_, AuditOperationRecord>(
        "SELECT id, actor_id, context_id, request_id, source, result, parent_operation_id, \
                rollback_of_operation_id, selected_version_id, metadata, created_at \
         FROM audit_operations \
         WHERE id = $1 AND actor_id = $2 AND (context_id = $3 OR context_id IS NULL) \
         LIMIT 1",
    )
    .bind(operation_id)
    .bind(actor_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let Some(op) = op else {
        return Ok(None);
    };

    let versions = sqlx::query_as::<_, AuditVersionRecord>(
        "SELECT id, item_type, item_subtype, item_id, event, whodunnit, object, \
                object_changes, operation_id, owner_id, context_id, mutation_source, metadata, created_at \
         FROM audit_versions \
         WHERE operation_id = $1 AND owner_id = $2 \
         ORDER BY id ASC",
    )
    .bind(operation_id)
    .bind(actor_id)
    .fetch_all(pool)
    .await?;

    Ok(Some((op, versions)))
}

pub async fn list_audit_versions_for_item(
    pool: &PgPool,
    owner_id: i64,
    context_id: i64,
    item_type: Option<&str>,
    item_id: Option<i64>,
    limit: i64,
) -> Result<Vec<AuditVersionRecord>, DbError> {
    sqlx::query_as::<_, AuditVersionRecord>(
        "SELECT id, item_type, item_subtype, item_id, event, whodunnit, object, \
                object_changes, operation_id, owner_id, context_id, mutation_source, metadata, created_at \
         FROM audit_versions \
         WHERE owner_id = $1 AND (context_id = $2 OR context_id IS NULL) \
           AND ($3::text IS NULL OR item_type = $3) \
           AND ($4::bigint IS NULL OR item_id = $4) \
         ORDER BY id DESC \
         LIMIT $5",
    )
    .bind(owner_id)
    .bind(context_id)
    .bind(item_type)
    .bind(item_id)
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
    .map_err(DbError::Sqlx)
}

pub struct SimpleAuditEntry<'a> {
    pub user_id: i64,
    pub context_id: Option<i64>,
    pub action: &'a str,
    pub item_type: &'a str,
    pub item_id: i64,
    pub event: AuditEventKind,
    pub object: Option<Value>,
    pub object_changes: Option<Value>,
}

pub async fn record_simple_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    entry: SimpleAuditEntry<'_>,
) -> Result<(), DbError> {
    let meta = json!({ "action": entry.action });
    let Ok(op) = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(entry.user_id),
            context_id: entry.context_id,
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: meta.clone(),
        },
    )
    .await?
    else {
        return Ok(());
    };

    let _ = record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: entry.item_type.to_owned(),
            item_subtype: None,
            item_id: entry.item_id,
            event: entry.event,
            whodunnit: Some(entry.user_id.to_string()),
            object: entry.object,
            object_changes: entry.object_changes,
            operation_id: op.id,
            owner_id: entry.user_id,
            context_id: entry.context_id,
            mutation_source: MutationSource::Api,
            metadata: meta,
        },
    )
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_audit_source_and_mutation_source_strings() {
        assert_eq!(AuditSource::ActionableMessage.as_str(), "actionable_message");
        assert_eq!(
            AuditSource::parse("rollback"),
            Some(AuditSource::Rollback)
        );
        assert_eq!(MutationSource::PiggyBankSync.as_str(), "piggy_bank_sync");
        assert!(validate_audit_metadata_size(&json!({"k": "v"})).is_ok());
    }
}
