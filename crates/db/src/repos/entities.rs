use finance_domain::{
    AuditSource, CategoryMergeApplyStatus, CategoryMergeOutcome, CategoryMergeRowAction,
    MutationSource,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, GraphSnapshotItem, RecordAuditVersionInput, begin_audit_operation_tx,
    build_graph_diff_versions, record_audit_version_tx, record_graph_diff_audit_tx,
    snapshot_row_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;

#[derive(Debug, Clone, FromRow)]
pub struct EntityDetailRecord {
    pub id: i64,
    pub public_id: Uuid,
    pub user_id: i64,
    pub entity_name: String,
    pub built_in: bool,
    pub active: bool,
    pub friendship_id: Option<i64>,
    pub avatar_name: String,
    pub custom_avatar_attachment_id: Option<i64>,
    pub friend_avatar_attachment_id: Option<i64>,
    pub card_transactions_count: i32,
    pub card_transactions_total: i32,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: i32,
}

impl EntityDetailRecord {
    #[must_use]
    pub fn resolved_avatar_attachment_id(&self) -> Option<i64> {
        if self.custom_avatar_attachment_id.is_some() {
            return self.custom_avatar_attachment_id;
        }
        if self.avatar_name == "default" {
            return self.friend_avatar_attachment_id;
        }
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct UpdateEntityInput {
    pub entity_name: Option<String>,
    pub active: Option<bool>,
    pub avatar_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityError {
    NotFound,
    InvalidName,
    DuplicateName,
    BuiltInProtected,
    FriendshipProtected,
    HasDependencies,
}

#[derive(Debug, Clone)]
pub struct EntityMergeRowPlan {
    pub join_table: String,
    pub join_id: i64,
    pub owner_type: String,
    pub owner_id: i64,
    pub action: CategoryMergeRowAction,
    pub conflict_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EntityMergePlan {
    pub source_id: i64,
    pub destination_id: i64,
    pub outcome: CategoryMergeOutcome,
    pub reason_code: Option<String>,
    pub transfer_count: usize,
    pub collapse_count: usize,
    pub conflict_count: usize,
    pub rows: Vec<EntityMergeRowPlan>,
    pub digest: String,
}

#[derive(Debug, Clone)]
pub struct EntityMergeApplyOutcome {
    pub status: CategoryMergeApplyStatus,
    pub reason_code: Option<String>,
    pub plan: EntityMergePlan,
    pub audit_operation_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
struct EntTxRow {
    id: i64,
    transactable_type: String,
    transactable_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct BudgetEntRow {
    id: i64,
    budget_id: i64,
}

const ENTITY_SELECT: &str = "\
    SELECT id, public_id, user_id, entity_name, built_in, active, friendship_id, avatar_name, \
           (SELECT asa.id FROM active_storage_attachments asa \
            WHERE asa.record_type = 'Entity' AND asa.record_id = entities.id AND asa.name = 'avatar' \
            ORDER BY asa.id DESC LIMIT 1) AS custom_avatar_attachment_id, \
           (CASE WHEN entities.friendship_id IS NOT NULL THEN \
             (SELECT asa.id FROM friendships f \
              INNER JOIN user_profiles up \
                ON up.user_id = CASE WHEN f.user_id = entities.user_id THEN f.friend_id ELSE f.user_id END \
              INNER JOIN active_storage_attachments asa \
                ON asa.record_type = 'UserProfile' AND asa.record_id = up.id AND asa.name = 'avatar' \
              WHERE f.id = entities.friendship_id AND f.state = 'accepted' \
              ORDER BY asa.id DESC LIMIT 1) \
            END) AS friend_avatar_attachment_id, \
           card_transactions_count, card_transactions_total, \
           cash_transactions_count, cash_transactions_total \
    FROM entities";

pub async fn list_entities_detailed(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<EntityDetailRecord>, DbError> {
    let sql = format!("{ENTITY_SELECT} WHERE user_id = $1 ORDER BY active DESC, entity_name ASC, id ASC");
    sqlx::query_as::<_, EntityDetailRecord>(&sql)
        .bind(user_id)
        .fetch_all(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn find_entity_detailed(
    pool: &PgPool,
    user_id: i64,
    entity_id: i64,
) -> Result<Option<EntityDetailRecord>, DbError> {
    let sql = format!("{ENTITY_SELECT} WHERE id = $1 AND user_id = $2 LIMIT 1");
    sqlx::query_as::<_, EntityDetailRecord>(&sql)
        .bind(entity_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(DbError::Sqlx)
}

pub async fn update_entity(
    pool: &PgPool,
    user_id: i64,
    entity_id: i64,
    input: UpdateEntityInput,
) -> Result<Result<EntityDetailRecord, EntityError>, DbError> {
    let Some(existing) = find_entity_detailed(pool, user_id, entity_id).await? else {
        return Ok(Err(EntityError::NotFound));
    };

    if existing.built_in && (input.entity_name.is_some() || input.active.is_some()) {
        return Ok(Err(EntityError::BuiltInProtected));
    }

    let next_name = match input.entity_name {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 255 {
                return Ok(Err(EntityError::InvalidName));
            }
            trimmed.to_owned()
        }
        None => existing.entity_name.clone(),
    };
    let next_active = input.active.unwrap_or(existing.active);
    let next_avatar = input
        .avatar_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 255)
        .map_or_else(|| existing.avatar_name.clone(), ToOwned::to_owned);

    let mut tx = pool.begin().await?;
    let before_snap = snapshot_row_tx(&mut tx, "Entity", entity_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    let updated = sqlx::query_scalar::<_, i64>(
        "UPDATE entities \
         SET entity_name = $1, active = $2, avatar_name = $3, updated_at = NOW() \
         WHERE id = $4 AND user_id = $5 \
         RETURNING id",
    )
    .bind(&next_name)
    .bind(next_active)
    .bind(&next_avatar)
    .bind(entity_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await;

    let updated_id = match updated {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(EntityError::DuplicateName));
        }
        Err(e) => return Err(DbError::Sqlx(e)),
    };

    let after_snap = snapshot_row_tx(&mut tx, "Entity", updated_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "update_entity",
        &before_snap,
        &after_snap,
    )
    .await?;
    tx.commit().await?;

    let row = find_entity_detailed(pool, user_id, updated_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "updated entity missing",
        })?;

    Ok(Ok(row))
}

pub async fn delete_entity(
    pool: &PgPool,
    user_id: i64,
    entity_id: i64,
) -> Result<Result<(), EntityError>, DbError> {
    let Some(existing) = find_entity_detailed(pool, user_id, entity_id).await? else {
        return Ok(Err(EntityError::NotFound));
    };

    if existing.built_in {
        return Ok(Err(EntityError::BuiltInProtected));
    }
    if existing.friendship_id.is_some() {
        return Ok(Err(EntityError::FriendshipProtected));
    }

    let has_tx: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM entity_transactions WHERE entity_id = $1) \
             OR EXISTS(SELECT 1 FROM budget_entities WHERE entity_id = $1)",
    )
    .bind(entity_id)
    .fetch_one(pool)
    .await?;

    if has_tx {
        return Ok(Err(EntityError::HasDependencies));
    }

    let mut tx = pool.begin().await?;
    let before_snap = snapshot_row_tx(&mut tx, "Entity", entity_id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    sqlx::query("DELETE FROM entities WHERE id = $1 AND user_id = $2")
        .bind(entity_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        None,
        "delete_entity",
        &before_snap,
        &[],
    )
    .await?;
    tx.commit().await?;

    Ok(Ok(()))
}

fn terminal_entity_plan(
    source_id: i64,
    destination_id: i64,
    outcome: CategoryMergeOutcome,
    reason_code: &str,
) -> EntityMergePlan {
    let payload = json!({
        "source_id": source_id,
        "destination_id": destination_id,
        "outcome": outcome,
        "reason_code": reason_code,
    });
    let digest = format!("{:x}", Sha256::digest(payload.to_string().as_bytes()));
    EntityMergePlan {
        source_id,
        destination_id,
        outcome,
        reason_code: Some(reason_code.to_owned()),
        transfer_count: 0,
        collapse_count: 0,
        conflict_count: 0,
        rows: Vec::new(),
        digest,
    }
}

async fn collect_entity_plan_rows(
    conn: &mut PgConnection,
    source_id: i64,
    destination_id: i64,
) -> Result<(Vec<EntityMergeRowPlan>, usize, usize, usize), DbError> {
    let ent_tx_rows = sqlx::query_as::<_, EntTxRow>(
        "SELECT id, transactable_type, transactable_id FROM entity_transactions WHERE entity_id = $1 ORDER BY id ASC",
    )
    .bind(source_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut rows = Vec::new();
    let mut transfer_count = 0usize;
    let mut collapse_count = 0usize;
    let mut conflict_count = 0usize;

    for row in ent_tx_rows {
        let dest_has: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM entity_transactions WHERE entity_id = $1 AND transactable_type = $2 AND transactable_id = $3)",
        )
        .bind(destination_id)
        .bind(&row.transactable_type)
        .bind(row.transactable_id)
        .fetch_one(&mut *conn)
        .await?;

        if dest_has {
            conflict_count += 1;
            rows.push(EntityMergeRowPlan {
                join_table: "entity_transactions".to_owned(),
                join_id: row.id,
                owner_type: row.transactable_type,
                owner_id: row.transactable_id,
                action: CategoryMergeRowAction::Conflict,
                conflict_reason: Some("duplicate_transactable_entity".to_owned()),
            });
        } else {
            transfer_count += 1;
            rows.push(EntityMergeRowPlan {
                join_table: "entity_transactions".to_owned(),
                join_id: row.id,
                owner_type: row.transactable_type,
                owner_id: row.transactable_id,
                action: CategoryMergeRowAction::Transfer,
                conflict_reason: None,
            });
        }
    }

    let budget_rows = sqlx::query_as::<_, BudgetEntRow>(
        "SELECT id, budget_id FROM budget_entities WHERE entity_id = $1 ORDER BY id ASC",
    )
    .bind(source_id)
    .fetch_all(&mut *conn)
    .await?;

    for row in budget_rows {
        let dest_has: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM budget_entities WHERE entity_id = $1 AND budget_id = $2)",
        )
        .bind(destination_id)
        .bind(row.budget_id)
        .fetch_one(&mut *conn)
        .await?;

        if dest_has {
            collapse_count += 1;
            rows.push(EntityMergeRowPlan {
                join_table: "budget_entities".to_owned(),
                join_id: row.id,
                owner_type: "Budget".to_owned(),
                owner_id: row.budget_id,
                action: CategoryMergeRowAction::Collapse,
                conflict_reason: None,
            });
        } else {
            transfer_count += 1;
            rows.push(EntityMergeRowPlan {
                join_table: "budget_entities".to_owned(),
                join_id: row.id,
                owner_type: "Budget".to_owned(),
                owner_id: row.budget_id,
                action: CategoryMergeRowAction::Transfer,
                conflict_reason: None,
            });
        }
    }

    Ok((rows, transfer_count, collapse_count, conflict_count))
}

async fn compute_entity_merge_plan_conn(
    conn: &mut PgConnection,
    user_id: i64,
    source_id: i64,
    destination_id: i64,
) -> Result<EntityMergePlan, DbError> {
    if source_id == destination_id {
        return Ok(terminal_entity_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "same_entity",
        ));
    }

    let sql = format!("{ENTITY_SELECT} WHERE id = $1 AND user_id = $2 LIMIT 1");
    let Some(source) = sqlx::query_as::<_, EntityDetailRecord>(&sql)
        .bind(source_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
    else {
        return Ok(terminal_entity_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "source_not_found",
        ));
    };

    let Some(dest) = sqlx::query_as::<_, EntityDetailRecord>(&sql)
        .bind(destination_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
    else {
        return Ok(terminal_entity_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "destination_not_found",
        ));
    };

    if source.built_in || dest.built_in {
        return Ok(terminal_entity_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "built_in_protected",
        ));
    }
    if source.friendship_id.is_some() || dest.friendship_id.is_some() {
        return Ok(terminal_entity_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "friendship_protected",
        ));
    }

    let (rows, transfer_count, collapse_count, conflict_count) =
        collect_entity_plan_rows(conn, source_id, destination_id).await?;

    let (outcome, reason_code) = if conflict_count > 0 {
        (
            CategoryMergeOutcome::Conflict,
            Some("duplicate_transactable_entity".to_owned()),
        )
    } else {
        (CategoryMergeOutcome::Eligible, None)
    };

    let digest_input = json!({
        "source_id": source_id,
        "destination_id": destination_id,
        "outcome": outcome,
        "transfer_count": transfer_count,
        "collapse_count": collapse_count,
        "conflict_count": conflict_count,
        "rows": rows.iter().map(|r| json!({
            "t": r.join_table,
            "id": r.join_id,
            "a": r.action,
        })).collect::<Vec<_>>(),
    });
    let digest = format!("{:x}", Sha256::digest(digest_input.to_string().as_bytes()));

    Ok(EntityMergePlan {
        source_id,
        destination_id,
        outcome,
        reason_code,
        transfer_count,
        collapse_count,
        conflict_count,
        rows,
        digest,
    })
}

pub async fn preview_entity_merge(
    pool: &PgPool,
    user_id: i64,
    source_id: i64,
    destination_id: i64,
) -> Result<EntityMergePlan, DbError> {
    let mut conn = pool.acquire().await?;
    compute_entity_merge_plan_conn(&mut conn, user_id, source_id, destination_id).await
}

pub(crate) async fn refresh_entity_aggregates_tx(
    tx: &mut PgConnection,
    user_id: i64,
    entity_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE entities SET \
            card_transactions_count = ( \
                (SELECT COUNT(*)::integer FROM entity_transactions et \
                 WHERE et.entity_id = $1 AND et.transactable_type = 'CardTransaction') + \
                (SELECT COUNT(DISTINCT li.transactable_id)::integer FROM entity_transactions et \
                 INNER JOIN line_items li ON li.id = et.transactable_id \
                 WHERE et.entity_id = $1 AND et.transactable_type = 'LineItem' AND li.transactable_type = 'CardTransaction') \
            ), \
            card_transactions_total = ( \
                COALESCE(( \
                    SELECT SUM(ct.price)::integer FROM entity_transactions et \
                    INNER JOIN card_transactions ct ON ct.id = et.transactable_id \
                    WHERE et.entity_id = $1 AND et.transactable_type = 'CardTransaction' \
                ), 0) + \
                COALESCE(( \
                    SELECT SUM(li.price)::integer FROM entity_transactions et \
                    INNER JOIN line_items li ON li.id = et.transactable_id \
                    WHERE et.entity_id = $1 AND et.transactable_type = 'LineItem' AND li.transactable_type = 'CardTransaction' \
                ), 0) \
            ), \
            cash_transactions_count = ( \
                (SELECT COUNT(*)::integer FROM entity_transactions et \
                 WHERE et.entity_id = $1 AND et.transactable_type = 'CashTransaction') + \
                (SELECT COUNT(DISTINCT li.transactable_id)::integer FROM entity_transactions et \
                 INNER JOIN line_items li ON li.id = et.transactable_id \
                 WHERE et.entity_id = $1 AND et.transactable_type = 'LineItem' AND li.transactable_type = 'CashTransaction') \
            ), \
            cash_transactions_total = ( \
                COALESCE(( \
                    SELECT SUM(ct.price)::integer FROM entity_transactions et \
                    INNER JOIN cash_transactions ct ON ct.id = et.transactable_id \
                    WHERE et.entity_id = $1 AND et.transactable_type = 'CashTransaction' \
                ), 0) + \
                COALESCE(( \
                    SELECT SUM(li.price)::integer FROM entity_transactions et \
                    INNER JOIN line_items li ON li.id = et.transactable_id \
                    WHERE et.entity_id = $1 AND et.transactable_type = 'LineItem' AND li.transactable_type = 'CashTransaction' \
                ), 0) \
            ), \
            updated_at = NOW() \
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entity_id)
    .bind(user_id)
    .execute(tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn execute_entity_merge_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
    plan: &EntityMergePlan,
) -> Result<Uuid, DbError> {
    let tx_reassign_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "entity_transactions" && r.action == CategoryMergeRowAction::Transfer)
        .count();
    let tx_dedup_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "entity_transactions" && r.action == CategoryMergeRowAction::Collapse)
        .count();
    let budget_reassign_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_entities" && r.action == CategoryMergeRowAction::Transfer)
        .count();
    let budget_dedup_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_entities" && r.action == CategoryMergeRowAction::Collapse)
        .count();

    let op = begin_audit_operation_tx(
        tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "action": "entity_merge",
                "source_id": source_id,
                "destination_id": destination_id,
                "transaction_reassign_count": tx_reassign_count,
                "transaction_dedup_count": tx_dedup_count,
                "budget_reassign_count": budget_reassign_count,
                "budget_dedup_count": budget_dedup_count,
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let mut before_graph: Vec<GraphSnapshotItem> = Vec::new();
    if let Some(src) = snapshot_row_tx(tx, "Entity", source_id).await? {
        before_graph.push(src);
    }
    for row in &plan.rows {
        let item_type = match row.join_table.as_str() {
            "entity_transactions" => "EntityTransaction",
            "budget_entities" => "BudgetEntity",
            _ => continue,
        };
        if let Some(s) = snapshot_row_tx(tx, item_type, row.join_id).await? {
            before_graph.push(s);
        }
    }

    for row in &plan.rows {
        match (row.join_table.as_str(), row.action) {
            ("entity_transactions", CategoryMergeRowAction::Transfer) => {
                sqlx::query("UPDATE entity_transactions SET entity_id = $1, updated_at = NOW() WHERE id = $2")
                    .bind(destination_id)
                    .bind(row.join_id)
                    .execute(&mut **tx)
                    .await?;
            }
            ("budget_entities", CategoryMergeRowAction::Transfer) => {
                sqlx::query("UPDATE budget_entities SET entity_id = $1, updated_at = NOW() WHERE id = $2")
                    .bind(destination_id)
                    .bind(row.join_id)
                    .execute(&mut **tx)
                    .await?;
            }
            ("budget_entities", CategoryMergeRowAction::Collapse) => {
                sqlx::query("DELETE FROM budget_entities WHERE id = $1")
                    .bind(row.join_id)
                    .execute(&mut **tx)
                    .await?;
            }
            _ => {}
        }
    }

    refresh_entity_aggregates_tx(tx, user_id, destination_id).await?;

    let mut after_graph: Vec<GraphSnapshotItem> = Vec::new();
    for row in &plan.rows {
        if row.action != CategoryMergeRowAction::Transfer {
            continue;
        }
        let item_type = match row.join_table.as_str() {
            "entity_transactions" => "EntityTransaction",
            "budget_entities" => "BudgetEntity",
            _ => continue,
        };
        if let Some(s) = snapshot_row_tx(tx, item_type, row.join_id).await? {
            after_graph.push(s);
        }
    }

    sqlx::query("DELETE FROM entities WHERE id = $1 AND user_id = $2")
        .bind(source_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    for v in build_graph_diff_versions(&before_graph, &after_graph) {
        let ver_meta = if v.item_type == "Entity" {
            json!({ "merged_into": destination_id })
        } else {
            json!({ "action": "entity_merge", "merged_into": destination_id })
        };
        record_audit_version_tx(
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
                context_id: Some(context_id),
                mutation_source: MutationSource::Api,
                metadata: ver_meta,
            },
        )
        .await?
        .map_err(|_| DbError::InvalidPoolSetting {
            detail: "audit snapshot overflow",
        })?;
    }

    recalculate_context_balances_tx(tx, context_id).await?;
    Ok(op.id)
}

pub async fn apply_entity_merge(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
    digest: &str,
    confirmed: bool,
) -> Result<EntityMergeApplyOutcome, DbError> {
    if !confirmed {
        let plan = preview_entity_merge(pool, user_id, source_id, destination_id).await?;
        return Ok(EntityMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: Some("confirmation_required".to_owned()),
            plan,
            audit_operation_id: None,
        });
    }

    let mut tx = pool.begin().await?;
    let plan = compute_entity_merge_plan_conn(&mut tx, user_id, source_id, destination_id).await?;

    if plan.digest != digest.trim() {
        return Ok(EntityMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: Some("stale_preview_digest".to_owned()),
            plan,
            audit_operation_id: None,
        });
    }

    if plan.outcome != CategoryMergeOutcome::Eligible {
        return Ok(EntityMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: plan.reason_code.clone(),
            plan,
            audit_operation_id: None,
        });
    }

    let op_id =
        execute_entity_merge_tx(&mut tx, user_id, context_id, source_id, destination_id, &plan)
            .await?;
    tx.commit().await?;

    Ok(EntityMergeApplyOutcome {
        status: CategoryMergeApplyStatus::Applied,
        reason_code: None,
        plan,
        audit_operation_id: Some(op_id),
    })
}
