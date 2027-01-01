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
    build_graph_diff_versions, record_audit_version_tx, snapshot_row_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;

#[derive(Debug, Clone)]
pub struct CategoryMergeRowPlan {
    pub join_table: String,
    pub join_id: i64,
    pub owner_type: String,
    pub owner_id: i64,
    pub action: CategoryMergeRowAction,
    pub conflict_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CategoryMergePlan {
    pub source_id: i64,
    pub destination_id: i64,
    pub outcome: CategoryMergeOutcome,
    pub reason_code: Option<String>,
    pub transfer_count: usize,
    pub collapse_count: usize,
    pub conflict_count: usize,
    pub rows: Vec<CategoryMergeRowPlan>,
    pub digest: String,
}

#[derive(Debug, Clone)]
pub struct CategoryMergeApplyOutcome {
    pub status: CategoryMergeApplyStatus,
    pub reason_code: Option<String>,
    pub plan: CategoryMergePlan,
    pub audit_operation_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
struct CatPairRow {
    id: i64,
    category_name: String,
    built_in: bool,
    active: bool,
}

#[derive(Debug, Clone, FromRow)]
struct CatTxJoinRow {
    id: i64,
    transactable_type: String,
    transactable_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct BudgetCatJoinRow {
    id: i64,
    budget_id: i64,
}

fn terminal_plan(
    source_id: i64,
    destination_id: i64,
    outcome: CategoryMergeOutcome,
    reason_code: &str,
) -> CategoryMergePlan {
    let payload = json!({
        "source_id": source_id,
        "destination_id": destination_id,
        "outcome": outcome,
        "reason_code": reason_code,
    });
    CategoryMergePlan {
        source_id,
        destination_id,
        outcome,
        reason_code: Some(reason_code.to_owned()),
        transfer_count: 0,
        collapse_count: 0,
        conflict_count: usize::from(outcome == CategoryMergeOutcome::Conflict),
        rows: vec![],
        digest: hex::encode(Sha256::digest(payload.to_string().as_bytes())),
    }
}

pub async fn preview_category_merge(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
) -> Result<CategoryMergePlan, DbError> {
    let mut conn = pool.acquire().await?;
    build_merge_plan_conn(&mut conn, user_id, context_id, source_id, destination_id).await
}

pub async fn apply_category_merge(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
    digest: &str,
    confirmed: bool,
) -> Result<CategoryMergeApplyOutcome, DbError> {
    let mut tx = pool.begin().await?;
    let (low, high) = if source_id <= destination_id {
        (source_id, destination_id)
    } else {
        (destination_id, source_id)
    };
    let _ = sqlx::query("SELECT id FROM categories WHERE user_id = $1 AND id IN ($2, $3) ORDER BY id ASC FOR UPDATE")
        .bind(user_id)
        .bind(low)
        .bind(high)
        .fetch_all(&mut *tx)
        .await?;

    let plan = build_merge_plan_conn(&mut tx, user_id, context_id, source_id, destination_id).await?;
    if !confirmed {
        return Ok(CategoryMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: Some("confirmation_required".to_owned()),
            plan,
            audit_operation_id: None,
        });
    }
    if digest.is_empty() || digest != plan.digest {
        return Ok(CategoryMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: Some("stale_preview".to_owned()),
            plan,
            audit_operation_id: None,
        });
    }
    if plan.outcome != CategoryMergeOutcome::Eligible {
        let code = plan
            .reason_code
            .clone()
            .unwrap_or_else(|| "merge_ineligible".to_owned());
        return Ok(CategoryMergeApplyOutcome {
            status: CategoryMergeApplyStatus::Rejected,
            reason_code: Some(code),
            plan,
            audit_operation_id: None,
        });
    }

    let tx_reassign_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "category_transactions" && r.action == CategoryMergeRowAction::Transfer)
        .count();
    let tx_dedup_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "category_transactions" && r.action == CategoryMergeRowAction::Collapse)
        .count();
    let budget_reassign_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_categories" && r.action == CategoryMergeRowAction::Transfer)
        .count();
    let budget_dedup_count = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_categories" && r.action == CategoryMergeRowAction::Collapse)
        .count();

    let op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(user_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Api,
            parent_operation_id: None,
            rollback_of_operation_id: None,
            selected_version_id: None,
            metadata: json!({
                "operation_kind": "category_merge",
                "source_id": source_id,
                "destination_id": destination_id,
                "digest": plan.digest,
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

    execute_merge_tx(&mut tx, user_id, context_id, &plan, op.id).await?;
    tx.commit().await?;

    Ok(CategoryMergeApplyOutcome {
        status: CategoryMergeApplyStatus::Applied,
        reason_code: None,
        plan,
        audit_operation_id: Some(op.id),
    })
}

#[allow(clippy::too_many_lines)]
async fn execute_merge_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    plan: &CategoryMergePlan,
    op_id: Uuid,
) -> Result<(), DbError> {
    let collapse_ct_ids: Vec<i64> = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "category_transactions" && r.action == CategoryMergeRowAction::Collapse)
        .map(|r| r.join_id)
        .collect();
    let transfer_ct_ids: Vec<i64> = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "category_transactions" && r.action == CategoryMergeRowAction::Transfer)
        .map(|r| r.join_id)
        .collect();
    let collapse_bc_ids: Vec<i64> = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_categories" && r.action == CategoryMergeRowAction::Collapse)
        .map(|r| r.join_id)
        .collect();
    let transfer_bc_ids: Vec<i64> = plan
        .rows
        .iter()
        .filter(|r| r.join_table == "budget_categories" && r.action == CategoryMergeRowAction::Transfer)
        .map(|r| r.join_id)
        .collect();

    let mut before_graph: Vec<GraphSnapshotItem> = Vec::new();
    if let Some(src) = snapshot_row_tx(tx, "Category", plan.source_id).await? {
        before_graph.push(src);
    }
    for &id in collapse_ct_ids.iter().chain(transfer_ct_ids.iter()) {
        if let Some(s) = snapshot_row_tx(tx, "CategoryTransaction", id).await? {
            before_graph.push(s);
        }
    }
    for &id in collapse_bc_ids.iter().chain(transfer_bc_ids.iter()) {
        if let Some(s) = snapshot_row_tx(tx, "BudgetCategory", id).await? {
            before_graph.push(s);
        }
    }

    if !collapse_ct_ids.is_empty() {
        sqlx::query("DELETE FROM category_transactions WHERE id = ANY($1)")
            .bind(&collapse_ct_ids)
            .execute(&mut **tx)
            .await?;
    }
    if !transfer_ct_ids.is_empty() {
        sqlx::query("UPDATE category_transactions SET category_id = $1, updated_at = NOW() WHERE id = ANY($2)")
            .bind(plan.destination_id)
            .bind(&transfer_ct_ids)
            .execute(&mut **tx)
            .await?;
    }
    if !collapse_bc_ids.is_empty() {
        sqlx::query("DELETE FROM budget_categories WHERE id = ANY($1)")
            .bind(&collapse_bc_ids)
            .execute(&mut **tx)
            .await?;
    }
    if !transfer_bc_ids.is_empty() {
        sqlx::query("UPDATE budget_categories SET category_id = $1, updated_at = NOW() WHERE id = ANY($2)")
            .bind(plan.destination_id)
            .bind(&transfer_bc_ids)
            .execute(&mut **tx)
            .await?;
    }

    crate::repos::line_items::refresh_category_rollup_stats_tx(tx, &[plan.destination_id]).await?;

    let mut after_graph: Vec<GraphSnapshotItem> = Vec::new();
    for &id in &transfer_ct_ids {
        if let Some(s) = snapshot_row_tx(tx, "CategoryTransaction", id).await? {
            after_graph.push(s);
        }
    }
    for &id in &transfer_bc_ids {
        if let Some(s) = snapshot_row_tx(tx, "BudgetCategory", id).await? {
            after_graph.push(s);
        }
    }

    sqlx::query("DELETE FROM categories WHERE id = $1 AND user_id = $2")
        .bind(plan.source_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

    for v in build_graph_diff_versions(&before_graph, &after_graph) {
        let ver_meta = if v.item_type == "Category" {
            json!({ "merged_into": plan.destination_id })
        } else {
            json!({ "action": "category_merge", "merged_into": plan.destination_id })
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
                operation_id: op_id,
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
    Ok(())
}

async fn build_merge_plan_conn(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
) -> Result<CategoryMergePlan, DbError> {
    if source_id == destination_id {
        return Ok(terminal_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Noop,
            "same_category",
        ));
    }

    let Some(source) = fetch_cat_pair(conn, source_id, user_id).await? else {
        return Ok(terminal_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "source_not_found",
        ));
    };
    let Some(dest) = fetch_cat_pair(conn, destination_id, user_id).await? else {
        return Ok(terminal_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            "destination_not_found",
        ));
    };

    if let Some(reason) = validate_cat_pair(conn, &source, &dest).await? {
        return Ok(terminal_plan(
            source_id,
            destination_id,
            CategoryMergeOutcome::Conflict,
            reason,
        ));
    }

    let mut rows = Vec::new();
    collect_ct_rows(conn, user_id, context_id, source_id, destination_id, &mut rows).await?;
    collect_bc_rows(conn, user_id, context_id, source_id, destination_id, &mut rows).await?;

    let transfer_count = rows
        .iter()
        .filter(|r| r.action == CategoryMergeRowAction::Transfer)
        .count();
    let collapse_count = rows
        .iter()
        .filter(|r| r.action == CategoryMergeRowAction::Collapse)
        .count();
    let conflict_count = rows
        .iter()
        .filter(|r| r.action == CategoryMergeRowAction::Conflict)
        .count();
    let outcome = if conflict_count == 0 {
        CategoryMergeOutcome::Eligible
    } else {
        CategoryMergeOutcome::Conflict
    };
    let reason_code = rows.iter().find_map(|r| r.conflict_reason.clone());

    let digest_payload = json!({
        "user_id": user_id,
        "context_id": context_id,
        "source_id": source_id,
        "source_name": source.category_name,
        "destination_id": destination_id,
        "destination_name": dest.category_name,
        "outcome": outcome,
        "rows": rows.iter().map(|r| json!({
            "table": r.join_table,
            "join_id": r.join_id,
            "action": r.action,
        })).collect::<Vec<_>>(),
    });
    let digest = hex::encode(Sha256::digest(digest_payload.to_string().as_bytes()));

    Ok(CategoryMergePlan {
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

async fn validate_cat_pair(
    conn: &mut PgConnection,
    source: &CatPairRow,
    dest: &CatPairRow,
) -> Result<Option<&'static str>, DbError> {
    let has_children: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM categories WHERE parent_category_id = $1)",
    )
    .bind(source.id)
    .fetch_one(&mut *conn)
    .await?;
    if has_children {
        return Ok(Some("source_has_children"));
    }
    if !source.active {
        return Ok(Some("source_inactive"));
    }
    if !dest.active {
        return Ok(Some("destination_inactive"));
    }
    if source.built_in {
        return Ok(Some("source_protected"));
    }
    if dest.built_in {
        return Ok(Some("destination_protected"));
    }
    Ok(None)
}

async fn collect_ct_rows(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
    out: &mut Vec<CategoryMergeRowPlan>,
) -> Result<(), DbError> {
    let joins = sqlx::query_as::<_, CatTxJoinRow>(
        "SELECT id, transactable_type, transactable_id FROM category_transactions \
         WHERE category_id = $1 ORDER BY id ASC",
    )
    .bind(source_id)
    .fetch_all(&mut *conn)
    .await?;

    for j in joins {
        let conflict = inspect_ct_owner_conflict(conn, user_id, context_id, &j).await?;
        let action = if conflict.is_some() {
            CategoryMergeRowAction::Conflict
        } else {
            let dup: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM category_transactions \
                 WHERE category_id = $1 AND transactable_type = $2 AND transactable_id = $3)",
            )
            .bind(destination_id)
            .bind(&j.transactable_type)
            .bind(j.transactable_id)
            .fetch_one(&mut *conn)
            .await?;
            if dup {
                CategoryMergeRowAction::Collapse
            } else {
                CategoryMergeRowAction::Transfer
            }
        };
        out.push(CategoryMergeRowPlan {
            join_table: "category_transactions".to_owned(),
            join_id: j.id,
            owner_type: j.transactable_type,
            owner_id: j.transactable_id,
            action,
            conflict_reason: conflict,
        });
    }
    Ok(())
}

async fn inspect_ct_owner_conflict(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    row: &CatTxJoinRow,
) -> Result<Option<String>, DbError> {
    if row.transactable_type == "Subscription" {
        return Ok(Some("subscription_owned_category".to_owned()));
    }
    let owner: Option<(i64, i64)> = match row.transactable_type.as_str() {
        "CashTransaction" => {
            sqlx::query_as("SELECT user_id, context_id FROM cash_transactions WHERE id = $1 LIMIT 1")
                .bind(row.transactable_id)
                .fetch_optional(&mut *conn)
                .await?
        }
        "CardTransaction" => {
            sqlx::query_as("SELECT user_id, context_id FROM card_transactions WHERE id = $1 LIMIT 1")
                .bind(row.transactable_id)
                .fetch_optional(&mut *conn)
                .await?
        }
        "Investment" => {
            sqlx::query_as("SELECT user_id, context_id FROM investments WHERE id = $1 LIMIT 1")
                .bind(row.transactable_id)
                .fetch_optional(&mut *conn)
                .await?
        }
        _ => return Ok(Some("unsupported_owner".to_owned())),
    };
    let Some((owner_user_id, owner_ctx_id)) = owner else {
        return Ok(Some("unsupported_owner".to_owned()));
    };
    if owner_user_id != user_id {
        return Ok(Some("unowned_allocation".to_owned()));
    }
    if owner_ctx_id != context_id {
        return Ok(Some("cross_context_allocation".to_owned()));
    }
    Ok(None)
}

async fn collect_bc_rows(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    source_id: i64,
    destination_id: i64,
    out: &mut Vec<CategoryMergeRowPlan>,
) -> Result<(), DbError> {
    let joins = sqlx::query_as::<_, BudgetCatJoinRow>(
        "SELECT id, budget_id FROM budget_categories WHERE category_id = $1 ORDER BY id ASC",
    )
    .bind(source_id)
    .fetch_all(&mut *conn)
    .await?;

    for j in joins {
        let owner: Option<(i64, i64)> =
            sqlx::query_as("SELECT user_id, context_id FROM budgets WHERE id = $1 LIMIT 1")
                .bind(j.budget_id)
                .fetch_optional(&mut *conn)
                .await?;
        let conflict = match owner {
            None => Some("unsupported_owner".to_owned()),
            Some((uid, _)) if uid != user_id => Some("unowned_allocation".to_owned()),
            Some((_, cid)) if cid != context_id => Some("cross_context_allocation".to_owned()),
            _ => None,
        };
        let action = if conflict.is_some() {
            CategoryMergeRowAction::Conflict
        } else {
            let dup: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM budget_categories WHERE category_id = $1 AND budget_id = $2)",
            )
            .bind(destination_id)
            .bind(j.budget_id)
            .fetch_one(&mut *conn)
            .await?;
            if dup {
                CategoryMergeRowAction::Collapse
            } else {
                CategoryMergeRowAction::Transfer
            }
        };
        out.push(CategoryMergeRowPlan {
            join_table: "budget_categories".to_owned(),
            join_id: j.id,
            owner_type: "Budget".to_owned(),
            owner_id: j.budget_id,
            action,
            conflict_reason: conflict,
        });
    }
    Ok(())
}

async fn fetch_cat_pair(
    conn: &mut PgConnection,
    category_id: i64,
    user_id: i64,
) -> Result<Option<CatPairRow>, DbError> {
    sqlx::query_as::<_, CatPairRow>(
        "SELECT id, category_name, built_in, active \
         FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(category_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(DbError::from)
}
