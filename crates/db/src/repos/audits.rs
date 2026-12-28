use std::collections::BTreeMap;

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

    let item_subtype = input.item_subtype.unwrap_or_else(|| input.item_type.clone());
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
    .bind(item_subtype)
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

#[derive(Debug, Clone)]
pub struct GraphSnapshotItem {
    pub item_type: String,
    pub item_subtype: Option<String>,
    pub item_id: i64,
    pub row: Value,
}

#[derive(Debug, Clone)]
pub struct GraphAuditVersion {
    pub item_type: String,
    pub item_subtype: Option<String>,
    pub item_id: i64,
    pub event: AuditEventKind,
    pub object: Option<Value>,
    pub object_changes: Option<Value>,
}

pub(crate) fn item_type_to_table(item_type: &str) -> Option<&'static str> {
    match item_type {
        "Category" => Some("categories"),
        "Entity" => Some("entities"),
        "UserBankAccount" => Some("user_bank_accounts"),
        "UserCard" => Some("user_cards"),
        "Reference" => Some("references"),
        "CardTransaction" => Some("card_transactions"),
        "CashTransaction" => Some("cash_transactions"),
        "Installment" | "CardInstallment" | "CashInstallment" => Some("installments"),
        "CategoryTransaction" => Some("category_transactions"),
        "EntityTransaction" => Some("entity_transactions"),
        "LineItem" => Some("line_items"),
        "Exchange" => Some("exchanges"),
        "Budget" => Some("budgets"),
        "BudgetCategory" => Some("budget_categories"),
        "BudgetEntity" => Some("budget_entities"),
        "Investment" => Some("investments"),
        _ => None,
    }
}

pub(crate) fn quote_table(table: &str) -> &'static str {
    match table {
        "categories" => "categories",
        "entities" => "entities",
        "user_bank_accounts" => "user_bank_accounts",
        "user_cards" => "user_cards",
        "references" => r#""references""#,
        "card_transactions" => "card_transactions",
        "cash_transactions" => "cash_transactions",
        "installments" => "installments",
        "category_transactions" => "category_transactions",
        "entity_transactions" => "entity_transactions",
        "line_items" => "line_items",
        "exchanges" => "exchanges",
        "budgets" => "budgets",
        "budget_categories" => "budget_categories",
        "budget_entities" => "budget_entities",
        "investments" => "investments",
        _ => unreachable!("table name must be allowlisted"),
    }
}

pub async fn snapshot_row_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_type: &str,
    id: i64,
) -> Result<Option<GraphSnapshotItem>, DbError> {
    let Some(table) = item_type_to_table(item_type) else {
        return Ok(None);
    };
    let qt = quote_table(table);
    let sql = format!("SELECT to_jsonb(t) FROM {qt} t WHERE id = $1 LIMIT 1");
    let row: Option<Value> = sqlx::query_scalar(&sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(row.map(|r| {
        let item_subtype = if item_type == "Installment" {
            r.get("installment_type")
                .and_then(Value::as_str)
                .map_or_else(|| Some("Installment".to_owned()), |s| Some(s.to_owned()))
        } else {
            Some(item_type.to_owned())
        };
        GraphSnapshotItem {
            item_type: item_type.to_owned(),
            item_subtype,
            item_id: id,
            row: r,
        }
    }))
}

async fn snapshot_query_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item_type: &str,
    sql: &str,
    bind_id: i64,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let rows: Vec<Value> = sqlx::query_scalar(sql)
        .bind(bind_id)
        .fetch_all(&mut **tx)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let item_id = r.get("id")?.as_i64()?;
            let item_subtype = if item_type == "Installment" {
                r.get("installment_type")
                    .and_then(Value::as_str)
                    .map_or_else(|| Some("Installment".to_owned()), |s| Some(s.to_owned()))
            } else {
                Some(item_type.to_owned())
            };
            Some(GraphSnapshotItem {
                item_type: item_type.to_owned(),
                item_subtype,
                item_id,
                row: r,
            })
        })
        .collect())
}

pub async fn snapshot_card_tx_graph_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    card_tx_id: i64,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(parent) = snapshot_row_tx(tx, "CardTransaction", card_tx_id).await? {
        items.push(parent);
    }
    items.extend(
        snapshot_query_tx(
            tx,
            "Installment",
            "SELECT to_jsonb(t) FROM installments t WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 ORDER BY id ASC",
            card_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "LineItem",
            "SELECT to_jsonb(t) FROM line_items t WHERE transactable_type = 'CardTransaction' AND transactable_id = $1 ORDER BY id ASC",
            card_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "CategoryTransaction",
            "SELECT to_jsonb(t) FROM category_transactions t \
             WHERE (transactable_type = 'CardTransaction' AND transactable_id = $1) \
                OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1)) \
             ORDER BY id ASC",
            card_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "EntityTransaction",
            "SELECT to_jsonb(t) FROM entity_transactions t \
             WHERE (transactable_type = 'CardTransaction' AND transactable_id = $1) \
                OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1)) \
             ORDER BY id ASC",
            card_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "Exchange",
            "SELECT to_jsonb(t) FROM exchanges t \
             WHERE entity_transaction_id IN ( \
                 SELECT id FROM entity_transactions \
                 WHERE (transactable_type = 'CardTransaction' AND transactable_id = $1) \
                    OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1)) \
             ) ORDER BY id ASC",
            card_tx_id,
        )
        .await?,
    );
    Ok(items)
}

pub async fn snapshot_cash_tx_graph_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_tx_id: i64,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(parent) = snapshot_row_tx(tx, "CashTransaction", cash_tx_id).await? {
        items.push(parent);
    }
    items.extend(
        snapshot_query_tx(
            tx,
            "Installment",
            "SELECT to_jsonb(t) FROM installments t WHERE installment_type = 'CashInstallment' AND cash_transaction_id = $1 ORDER BY id ASC",
            cash_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "LineItem",
            "SELECT to_jsonb(t) FROM line_items t WHERE transactable_type = 'CashTransaction' AND transactable_id = $1 ORDER BY id ASC",
            cash_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "CategoryTransaction",
            "SELECT to_jsonb(t) FROM category_transactions t \
             WHERE (transactable_type = 'CashTransaction' AND transactable_id = $1) \
                OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)) \
             ORDER BY id ASC",
            cash_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "EntityTransaction",
            "SELECT to_jsonb(t) FROM entity_transactions t \
             WHERE (transactable_type = 'CashTransaction' AND transactable_id = $1) \
                OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)) \
             ORDER BY id ASC",
            cash_tx_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "Exchange",
            "SELECT to_jsonb(t) FROM exchanges t \
             WHERE entity_transaction_id IN ( \
                 SELECT id FROM entity_transactions \
                 WHERE (transactable_type = 'CashTransaction' AND transactable_id = $1) \
                    OR (transactable_type = 'LineItem' AND transactable_id IN (SELECT id FROM line_items WHERE transactable_type = 'CashTransaction' AND transactable_id = $1)) \
             ) ORDER BY id ASC",
            cash_tx_id,
        )
        .await?,
    );
    Ok(items)
}

pub async fn snapshot_user_card_graph_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_card_id: i64,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(parent) = snapshot_row_tx(tx, "UserCard", user_card_id).await? {
        items.push(parent);
    }
    items.extend(
        snapshot_query_tx(
            tx,
            "Reference",
            r#"SELECT to_jsonb(t) FROM "references" t WHERE user_card_id = $1 ORDER BY id ASC"#,
            user_card_id,
        )
        .await?,
    );
    Ok(items)
}

pub async fn snapshot_budget_graph_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    budget_id: i64,
) -> Result<Vec<GraphSnapshotItem>, DbError> {
    let mut items = Vec::new();
    if let Some(parent) = snapshot_row_tx(tx, "Budget", budget_id).await? {
        items.push(parent);
    }
    items.extend(
        snapshot_query_tx(
            tx,
            "BudgetCategory",
            "SELECT to_jsonb(t) FROM budget_categories t WHERE budget_id = $1 ORDER BY id ASC",
            budget_id,
        )
        .await?,
    );
    items.extend(
        snapshot_query_tx(
            tx,
            "BudgetEntity",
            "SELECT to_jsonb(t) FROM budget_entities t WHERE budget_id = $1 ORDER BY id ASC",
            budget_id,
        )
        .await?,
    );
    Ok(items)
}

#[must_use]
pub fn compute_json_diff(before: &Value, after: &Value) -> Option<Value> {
    let (Some(b_map), Some(a_map)) = (before.as_object(), after.as_object()) else {
        return None;
    };
    let mut changes = serde_json::Map::new();
    for (k, av) in a_map {
        if k == "updated_at" {
            continue;
        }
        let bv = b_map.get(k);
        if bv != Some(av) {
            changes.insert(
                k.clone(),
                json!([bv.cloned().unwrap_or(Value::Null), av.clone()]),
            );
        }
    }
    for (k, bv) in b_map {
        if k == "updated_at" || a_map.contains_key(k) {
            continue;
        }
        changes.insert(k.clone(), json!([bv.clone(), Value::Null]));
    }
    (!changes.is_empty()).then_some(Value::Object(changes))
}

#[must_use]
pub fn build_graph_diff_versions(
    before: &[GraphSnapshotItem],
    after: &[GraphSnapshotItem],
) -> Vec<GraphAuditVersion> {
    let before_map: BTreeMap<(&str, i64), &GraphSnapshotItem> = before
        .iter()
        .map(|i| ((i.item_type.as_str(), i.item_id), i))
        .collect();
    let after_map: BTreeMap<(&str, i64), &GraphSnapshotItem> = after
        .iter()
        .map(|i| ((i.item_type.as_str(), i.item_id), i))
        .collect();

    let mut versions = Vec::new();
    for (key, a) in &after_map {
        match before_map.get(key) {
            None => {
                versions.push(GraphAuditVersion {
                    item_type: a.item_type.clone(),
                    item_subtype: a.item_subtype.clone(),
                    item_id: a.item_id,
                    event: AuditEventKind::Create,
                    object: Some(a.row.clone()),
                    object_changes: compute_json_diff(&json!({}), &a.row),
                });
            }
            Some(b) => {
                if let Some(diff) = compute_json_diff(&b.row, &a.row) {
                    versions.push(GraphAuditVersion {
                        item_type: a.item_type.clone(),
                        item_subtype: a.item_subtype.clone(),
                        item_id: a.item_id,
                        event: AuditEventKind::Update,
                        object: Some(b.row.clone()),
                        object_changes: Some(diff),
                    });
                }
            }
        }
    }
    for (key, b) in &before_map {
        if !after_map.contains_key(key) {
            versions.push(GraphAuditVersion {
                item_type: b.item_type.clone(),
                item_subtype: b.item_subtype.clone(),
                item_id: b.item_id,
                event: AuditEventKind::Destroy,
                object: Some(b.row.clone()),
                object_changes: compute_json_diff(&b.row, &json!({})),
            });
        }
    }
    versions
}

pub async fn record_graph_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: Option<i64>,
    action: &str,
    versions: Vec<GraphAuditVersion>,
) -> Result<(), DbError> {
    if versions.is_empty() {
        return Ok(());
    }
    let meta = json!({ "action": action });
    let Ok(op) = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id,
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

    for v in versions {
        let ver_context_id = context_id.or_else(|| {
            v.object
                .as_ref()
                .and_then(|o| o.get("context_id"))
                .and_then(Value::as_i64)
        });
        let _ = record_audit_version_tx(
            tx,
            RecordAuditVersionInput {
                item_type: v.item_type,
                item_subtype: v.item_subtype,
                item_id: v.item_id,
                event: v.event,
                whodunnit: Some(user_id.to_string()),
                object: v.object,
                object_changes: v.object_changes,
                operation_id: op.id,
                owner_id: user_id,
                context_id: ver_context_id,
                mutation_source: MutationSource::Api,
                metadata: meta.clone(),
            },
        )
        .await?;
    }
    Ok(())
}

pub async fn record_graph_diff_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: Option<i64>,
    action: &str,
    before: &[GraphSnapshotItem],
    after: &[GraphSnapshotItem],
) -> Result<(), DbError> {
    let versions = build_graph_diff_versions(before, after);
    record_graph_audit_tx(tx, user_id, context_id, action, versions).await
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
