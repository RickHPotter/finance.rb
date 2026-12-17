use std::collections::BTreeSet;

use finance_domain::{AuditEventKind, AuditSource, MutationSource};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, begin_audit_operation_tx,
    record_audit_version_tx,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationOwnerType {
    CardTransaction,
    CashTransaction,
    Budget,
}

impl AllocationOwnerType {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CardTransaction => "CardTransaction",
            Self::CashTransaction => "CashTransaction",
            Self::Budget => "Budget",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationTargetKind {
    Category,
    Entity,
}

impl AllocationTargetKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Category => "category",
            Self::Entity => "entity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationOperationKind {
    Add,
    Remove,
    Switch,
}

impl AllocationOperationKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Switch => "switch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationApplyMode {
    Strict,
    EligibleOnly,
}

#[derive(Debug, Clone)]
pub struct AllocationMutationInput {
    pub owner_type: AllocationOwnerType,
    pub owner_ids: Vec<i64>,
    pub selected_row_count: usize,
    pub allocation_type: AllocationTargetKind,
    pub operation: AllocationOperationKind,
    pub source_id: Option<i64>,
    pub destination_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct AllocationApplyInput {
    pub mutation: AllocationMutationInput,
    pub mode: AllocationApplyMode,
    pub digest: String,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationPlanStatus {
    Eligible,
    Noop,
    Conflict,
}

impl AllocationPlanStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::Noop => "noop",
            Self::Conflict => "conflict",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AllocationOwnerRef {
    pub id: i64,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct AllocationReasonGroup {
    pub status: AllocationPlanStatus,
    pub reason_code: String,
    pub count: usize,
    pub owners: Vec<AllocationOwnerRef>,
}

#[derive(Debug, Clone)]
pub struct AllocationMutationPreview {
    pub allocation_type: AllocationTargetKind,
    pub operation: AllocationOperationKind,
    pub source_label: Option<String>,
    pub destination_label: Option<String>,
    pub selected_row_count: usize,
    pub unique_owner_count: usize,
    pub eligible_count: usize,
    pub affected_count: usize,
    pub noop_count: usize,
    pub conflict_count: usize,
    pub strict_apply_available: bool,
    pub eligible_only_available: bool,
    pub reasons: Vec<AllocationReasonGroup>,
    pub digest: String,
}

#[derive(Debug, Clone)]
pub struct AllocationMutationApplyOutcome {
    pub applied: bool,
    pub reason_code: String,
    pub affected_count: usize,
    pub audit_operation_id: Option<Uuid>,
    pub preview: AllocationMutationPreview,
}

#[derive(Debug, thiserror::Error)]
pub enum AllocationMutationError {
    #[error("selection cannot be empty")]
    EmptySelection,
    #[error("invalid allocation action arguments")]
    InvalidAction,
    #[error("some selected records were not found in the active context")]
    SelectionNotCurrent,
}

#[derive(Debug, Clone, FromRow)]
struct OwnerSummaryRow {
    id: i64,
    description: String,
    subscription_id: Option<i64>,
    structural: bool,
    has_line_items: bool,
}

#[derive(Debug, Clone, FromRow)]
struct TargetCatalogRow {
    label: String,
    active: bool,
    built_in: bool,
}

#[derive(Debug, Clone, FromRow)]
struct EntityAllocStateRow {
    entity_id: i64,
    is_payer: bool,
    price: i32,
    price_to_be_returned: i32,
    exchanges_count: i32,
}

#[derive(Debug, Clone)]
struct OwnerPlan {
    owner: OwnerSummaryRow,
    status: AllocationPlanStatus,
    reason_code: String,
    ids_before: Vec<i64>,
    ids_after: Vec<i64>,
}

const STRUCTURAL_CATEGORY_NAMES: &[&str] = &[
    "BORROW RETURN",
    "CARD ADVANCE",
    "CARD INSTALLMENT",
    "CARD PAYMENT",
    "EXCHANGE",
    "EXCHANGE RETURN",
    "FAILED LEND BORROW RETURN",
    "INVESTMENT",
    "PIGGY BANK",
    "PIGGY BANK RETURN",
];

fn normalize_owner_ids(owner_ids: &[i64]) -> Result<Vec<i64>, AllocationMutationError> {
    let unique: BTreeSet<i64> = owner_ids.iter().copied().filter(|id| *id > 0).collect();
    if unique.is_empty() {
        return Err(AllocationMutationError::EmptySelection);
    }
    Ok(unique.into_iter().collect())
}

fn validate_action_params(input: &AllocationMutationInput) -> Result<(), AllocationMutationError> {
    match input.operation {
        AllocationOperationKind::Add => {
            if input.destination_id.is_none() {
                return Err(AllocationMutationError::InvalidAction);
            }
        }
        AllocationOperationKind::Remove => {
            if input.source_id.is_none() {
                return Err(AllocationMutationError::InvalidAction);
            }
        }
        AllocationOperationKind::Switch => {
            if input.source_id.is_none() || input.destination_id.is_none() {
                return Err(AllocationMutationError::InvalidAction);
            }
        }
    }
    Ok(())
}

async fn fetch_owners(
    conn: &mut PgConnection,
    owner_type: AllocationOwnerType,
    user_id: i64,
    context_id: i64,
    owner_ids: &[i64],
    for_update: bool,
) -> Result<Vec<OwnerSummaryRow>, DbError> {
    let lock_suffix = if for_update { " FOR UPDATE" } else { "" };
    let sql = match owner_type {
        AllocationOwnerType::CardTransaction => format!(
            "SELECT ct.id, ct.description, ct.subscription_id, \
                    (ct.advance_cash_transaction_id IS NOT NULL) AS structural, \
                    EXISTS(SELECT 1 FROM line_items li WHERE li.transactable_type = 'CardTransaction' AND li.transactable_id = ct.id) AS has_line_items \
             FROM card_transactions ct \
             WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.id = ANY($3) \
             ORDER BY ct.id ASC{lock_suffix}"
        ),
        AllocationOwnerType::CashTransaction => format!(
            "SELECT ct.id, ct.description, ct.subscription_id, \
                    (ct.reference_transactable_id IS NOT NULL OR ct.cash_transaction_type IS NOT NULL OR ct.investment_type_id IS NOT NULL) AS structural, \
                    EXISTS(SELECT 1 FROM line_items li WHERE li.transactable_type = 'CashTransaction' AND li.transactable_id = ct.id) AS has_line_items \
             FROM cash_transactions ct \
             WHERE ct.user_id = $1 AND ct.context_id = $2 AND ct.id = ANY($3) \
             ORDER BY ct.id ASC{lock_suffix}"
        ),
        AllocationOwnerType::Budget => format!(
            "SELECT b.id, b.description, NULL::bigint AS subscription_id, \
                    false AS structural, false AS has_line_items \
             FROM budgets b \
             WHERE b.user_id = $1 AND b.context_id = $2 AND b.id = ANY($3) \
             ORDER BY b.id ASC{lock_suffix}"
        ),
    };

    sqlx::query_as::<_, OwnerSummaryRow>(&sql)
        .bind(user_id)
        .bind(context_id)
        .bind(owner_ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(DbError::from)
}

async fn fetch_target_row(
    conn: &mut PgConnection,
    kind: AllocationTargetKind,
    user_id: i64,
    id: i64,
) -> Result<Option<TargetCatalogRow>, DbError> {
    let sql = match kind {
        AllocationTargetKind::Category => {
            "SELECT category_name AS label, active, built_in FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1"
        }
        AllocationTargetKind::Entity => {
            "SELECT entity_name AS label, active, built_in FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1"
        }
    };
    sqlx::query_as::<_, TargetCatalogRow>(sql)
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(DbError::from)
}

async fn fetch_owner_category_ids(
    conn: &mut PgConnection,
    owner_type: AllocationOwnerType,
    owner_id: i64,
) -> Result<Vec<(i64, String, bool)>, DbError> {
    let sql = match owner_type {
        AllocationOwnerType::Budget => {
            "SELECT bc.category_id, c.category_name, c.built_in \
             FROM budget_categories bc \
             INNER JOIN categories c ON c.id = bc.category_id \
             WHERE bc.budget_id = $1 ORDER BY bc.category_id ASC"
        }
        _ => {
            "SELECT ct.category_id, c.category_name, c.built_in \
             FROM category_transactions ct \
             INNER JOIN categories c ON c.id = ct.category_id \
             WHERE ct.transactable_type = $2 AND ct.transactable_id = $1 \
             ORDER BY ct.category_id ASC"
        }
    };
    let mut query = sqlx::query_as::<_, (i64, String, bool)>(sql).bind(owner_id);
    if owner_type != AllocationOwnerType::Budget {
        query = query.bind(owner_type.as_str());
    }
    query.fetch_all(&mut *conn).await.map_err(DbError::from)
}

async fn fetch_owner_entity_states(
    conn: &mut PgConnection,
    owner_type: AllocationOwnerType,
    owner_id: i64,
) -> Result<Vec<EntityAllocStateRow>, DbError> {
    if owner_type == AllocationOwnerType::Budget {
        let rows: Vec<i64> = sqlx::query_scalar(
            "SELECT entity_id FROM budget_entities WHERE budget_id = $1 ORDER BY entity_id ASC",
        )
        .bind(owner_id)
        .fetch_all(&mut *conn)
        .await?;
        return Ok(rows
            .into_iter()
            .map(|entity_id| EntityAllocStateRow {
                entity_id,
                is_payer: false,
                price: 0,
                price_to_be_returned: 0,
                exchanges_count: 0,
            })
            .collect());
    }
    sqlx::query_as::<_, EntityAllocStateRow>(
        "SELECT entity_id, is_payer, price, price_to_be_returned, exchanges_count \
         FROM entity_transactions \
         WHERE transactable_type = $1 AND transactable_id = $2 \
         ORDER BY entity_id ASC",
    )
    .bind(owner_type.as_str())
    .bind(owner_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}

async fn subscription_owns_target(
    conn: &mut PgConnection,
    subscription_id: i64,
    kind: AllocationTargetKind,
    target_id: i64,
) -> Result<bool, DbError> {
    let table = match kind {
        AllocationTargetKind::Category => "subscription_categories",
        AllocationTargetKind::Entity => "subscription_entities",
    };
    let col = match kind {
        AllocationTargetKind::Category => "category_id",
        AllocationTargetKind::Entity => "entity_id",
    };
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE subscription_id = $1 AND {col} = $2)");
    sqlx::query_scalar(&sql)
        .bind(subscription_id)
        .bind(target_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(DbError::from)
}

fn target_validation_conflict(
    kind: AllocationTargetKind,
    op: AllocationOperationKind,
    source: Option<&TargetCatalogRow>,
    dest: Option<&TargetCatalogRow>,
) -> Option<&'static str> {
    let check_one = |row: Option<&TargetCatalogRow>, is_required: bool| -> Option<&'static str> {
        if !is_required {
            return None;
        }
        let Some(r) = row else {
            return Some(if kind == AllocationTargetKind::Category {
                "category_not_owned"
            } else {
                "entity_not_owned"
            });
        };
        if !r.active {
            return Some(if kind == AllocationTargetKind::Category {
                "category_inactive"
            } else {
                "entity_inactive"
            });
        }
        if r.built_in && (kind == AllocationTargetKind::Category || op != AllocationOperationKind::Switch) {
            return Some(if kind == AllocationTargetKind::Category {
                "category_protected"
            } else {
                "entity_protected"
            });
        }
        None
    };

    check_one(source, op != AllocationOperationKind::Add)
        .or_else(|| check_one(dest, op != AllocationOperationKind::Remove))
}

fn project_ids(
    before: &[i64],
    op: AllocationOperationKind,
    source_id: Option<i64>,
    dest_id: Option<i64>,
) -> Result<Vec<i64>, &'static str> {
    match op {
        AllocationOperationKind::Add => {
            let d = dest_id.unwrap_or_default();
            if before.contains(&d) {
                return Err("destination_present");
            }
            let mut next = before.to_vec();
            next.push(d);
            next.sort_unstable();
            next.dedup();
            Ok(next)
        }
        AllocationOperationKind::Remove => {
            let s = source_id.unwrap_or_default();
            if !before.contains(&s) {
                return Err("source_absent");
            }
            Ok(before.iter().copied().filter(|id| *id != s).collect())
        }
        AllocationOperationKind::Switch => {
            let s = source_id.unwrap_or_default();
            let d = dest_id.unwrap_or_default();
            if s == d {
                return Err("same_target");
            }
            if !before.contains(&s) {
                return Err("source_absent");
            }
            let mut next: Vec<i64> = before.iter().copied().filter(|id| *id != s).collect();
            next.push(d);
            next.sort_unstable();
            next.dedup();
            Ok(next)
        }
    }
}

fn build_owner_plan(
    owner: OwnerSummaryRow,
    status: AllocationPlanStatus,
    code: &str,
    ids_before: Vec<i64>,
    ids_after: Vec<i64>,
) -> OwnerPlan {
    OwnerPlan {
        owner,
        status,
        reason_code: code.to_owned(),
        ids_before,
        ids_after,
    }
}

async fn plan_owner(
    conn: &mut PgConnection,
    owner: OwnerSummaryRow,
    input: &AllocationMutationInput,
    target_conflict: Option<&'static str>,
) -> Result<OwnerPlan, DbError> {
    let is_cat = input.allocation_type == AllocationTargetKind::Category;
    let cats = fetch_owner_category_ids(conn, input.owner_type, owner.id).await?;
    let ents = fetch_owner_entity_states(conn, input.owner_type, owner.id).await?;
    let ids_before: Vec<i64> = if is_cat {
        cats.iter().map(|c| c.0).collect()
    } else {
        ents.iter().map(|e| e.entity_id).collect()
    };

    if owner.has_line_items {
        return Ok(build_owner_plan(owner, AllocationPlanStatus::Conflict, "composite_transaction", ids_before.clone(), ids_before));
    }
    if let Some(reason) = target_conflict {
        return Ok(build_owner_plan(owner, AllocationPlanStatus::Conflict, reason, ids_before.clone(), ids_before));
    }
    if input.operation == AllocationOperationKind::Switch && input.source_id == input.destination_id {
        let code = if is_cat { "same_category" } else { "same_entity" };
        return Ok(build_owner_plan(owner, AllocationPlanStatus::Noop, code, ids_before.clone(), ids_before));
    }

    let ids_after = match project_ids(&ids_before, input.operation, input.source_id, input.destination_id) {
        Ok(next) => next,
        Err(noop_code) => {
            return Ok(build_owner_plan(owner, AllocationPlanStatus::Noop, noop_code, ids_before.clone(), ids_before));
        }
    };

    if !is_cat {
        let structural_cat = cats.iter().any(|(_, name, built_in)| {
            *built_in && STRUCTURAL_CATEGORY_NAMES.contains(&name.as_str())
        });
        if owner.structural || structural_cat {
            return Ok(build_owner_plan(
                owner,
                AllocationPlanStatus::Conflict,
                "structural_entity_allocation",
                ids_before.clone(),
                ids_before,
            ));
        }
        if let Some(sid) = input.source_id
            && input.operation != AllocationOperationKind::Add
            && let Some(st) = ents.iter().find(|e| e.entity_id == sid)
            && (st.is_payer || st.price != 0 || st.price_to_be_returned != 0 || st.exchanges_count > 0)
        {
            return Ok(build_owner_plan(
                owner,
                AllocationPlanStatus::Conflict,
                "entity_allocation_not_neutral",
                ids_before.clone(),
                ids_before,
            ));
        }
    }

    if let Some(sub_id) = owner.subscription_id
        && input.operation != AllocationOperationKind::Add
        && let Some(sid) = input.source_id
        && subscription_owns_target(conn, sub_id, input.allocation_type, sid).await?
    {
        let code = if is_cat { "subscription_owned_category" } else { "subscription_owned_entity" };
        return Ok(build_owner_plan(owner, AllocationPlanStatus::Conflict, code, ids_before.clone(), ids_before));
    }

    if input.owner_type == AllocationOwnerType::Budget {
        let next_cats_len = if is_cat { ids_after.len() } else { cats.len() };
        let next_ents_len = if is_cat { ents.len() } else { ids_after.len() };
        if next_cats_len == 0 && next_ents_len == 0 {
            return Ok(build_owner_plan(owner, AllocationPlanStatus::Conflict, "invalid_final_state", ids_before.clone(), ids_before));
        }
    }

    Ok(build_owner_plan(owner, AllocationPlanStatus::Eligible, "ready", ids_before, ids_after))
}

async fn build_preview_with_conn(
    conn: &mut PgConnection,
    user_id: i64,
    context_id: i64,
    input: &AllocationMutationInput,
    for_update: bool,
) -> Result<Result<(AllocationMutationPreview, Vec<OwnerPlan>), AllocationMutationError>, DbError> {
    if let Err(err) = validate_action_params(input) {
        return Ok(Err(err));
    }
    let owner_ids = match normalize_owner_ids(&input.owner_ids) {
        Ok(ids) => ids,
        Err(err) => return Ok(Err(err)),
    };

    let owners = fetch_owners(conn, input.owner_type, user_id, context_id, &owner_ids, for_update).await?;
    if owners.len() != owner_ids.len() {
        return Ok(Err(AllocationMutationError::SelectionNotCurrent));
    }

    let source_row = match input.source_id {
        Some(id) => fetch_target_row(conn, input.allocation_type, user_id, id).await?,
        None => None,
    };
    let dest_row = match input.destination_id {
        Some(id) => fetch_target_row(conn, input.allocation_type, user_id, id).await?,
        None => None,
    };
    let target_conflict = target_validation_conflict(
        input.allocation_type,
        input.operation,
        source_row.as_ref(),
        dest_row.as_ref(),
    );

    let mut plans = Vec::with_capacity(owners.len());
    for owner in owners {
        plans.push(plan_owner(conn, owner, input, target_conflict).await?);
    }

    let eligible_count = plans.iter().filter(|p| p.status == AllocationPlanStatus::Eligible).count();
    let noop_count = plans.iter().filter(|p| p.status == AllocationPlanStatus::Noop).count();
    let conflict_count = plans.iter().filter(|p| p.status == AllocationPlanStatus::Conflict).count();
    let strict_apply_available = eligible_count > 0 && conflict_count == 0;
    let eligible_only_available = eligible_count > 0 && conflict_count > 0 && target_conflict.is_none();

    let mut reason_groups: Vec<AllocationReasonGroup> = Vec::new();
    for plan in &plans {
        if let Some(group) = reason_groups
            .iter_mut()
            .find(|g| g.status == plan.status && g.reason_code == plan.reason_code)
        {
            group.count += 1;
            if group.owners.len() < 5 {
                group.owners.push(AllocationOwnerRef {
                    id: plan.owner.id,
                    description: plan.owner.description.clone(),
                });
            }
        } else {
            reason_groups.push(AllocationReasonGroup {
                status: plan.status,
                reason_code: plan.reason_code.clone(),
                count: 1,
                owners: vec![AllocationOwnerRef {
                    id: plan.owner.id,
                    description: plan.owner.description.clone(),
                }],
            });
        }
    }

    let fingerprint_plans: Vec<_> = plans
        .iter()
        .map(|p| json!({
            "owner_id": p.owner.id,
            "status": p.status.as_str(),
            "reason_code": p.reason_code,
            "before": p.ids_before,
            "after": p.ids_after,
        }))
        .collect();
    let digest_payload = json!({
        "owner_type": input.owner_type.as_str(),
        "allocation_type": input.allocation_type.as_str(),
        "operation": input.operation.as_str(),
        "source_id": input.source_id,
        "destination_id": input.destination_id,
        "plans": fingerprint_plans,
    });
    let digest = hex::encode(Sha256::digest(digest_payload.to_string().as_bytes()));

    let preview = AllocationMutationPreview {
        allocation_type: input.allocation_type,
        operation: input.operation,
        source_label: source_row.map(|r| r.label),
        destination_label: dest_row.map(|r| r.label),
        selected_row_count: input.selected_row_count.max(plans.len()),
        unique_owner_count: plans.len(),
        eligible_count,
        affected_count: eligible_count,
        noop_count,
        conflict_count,
        strict_apply_available,
        eligible_only_available,
        reasons: reason_groups,
        digest,
    };

    Ok(Ok((preview, plans)))
}

/// Preview bulk allocation changes for a selection of transactions or budgets.
pub async fn preview_allocation_mutation(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: &AllocationMutationInput,
) -> Result<Result<AllocationMutationPreview, AllocationMutationError>, DbError> {
    let mut conn = pool.acquire().await?;
    Ok(build_preview_with_conn(&mut conn, user_id, context_id, input, false)
        .await?
        .map(|(preview, _)| preview))
}

async fn apply_owner_plan_tx(
    conn: &mut PgConnection,
    owner_type: AllocationOwnerType,
    allocation_type: AllocationTargetKind,
    plan: &OwnerPlan,
) -> Result<(), DbError> {
    let to_add: Vec<i64> = plan
        .ids_after
        .iter()
        .copied()
        .filter(|id| !plan.ids_before.contains(id))
        .collect();
    let to_remove: Vec<i64> = plan
        .ids_before
        .iter()
        .copied()
        .filter(|id| !plan.ids_after.contains(id))
        .collect();

    if owner_type == AllocationOwnerType::Budget {
        let (table, col) = match allocation_type {
            AllocationTargetKind::Category => ("budget_categories", "category_id"),
            AllocationTargetKind::Entity => ("budget_entities", "entity_id"),
        };
        if !to_remove.is_empty() {
            let del = format!("DELETE FROM {table} WHERE budget_id = $1 AND {col} = ANY($2)");
            sqlx::query(&del)
                .bind(plan.owner.id)
                .bind(&to_remove)
                .execute(&mut *conn)
                .await?;
        }
        for id in to_add {
            let ins = format!(
                "INSERT INTO {table} (budget_id, {col}, created_at, updated_at) \
                 VALUES ($1, $2, NOW(), NOW()) ON CONFLICT DO NOTHING"
            );
            sqlx::query(&ins).bind(plan.owner.id).bind(id).execute(&mut *conn).await?;
        }
        return Ok(());
    }

    match allocation_type {
        AllocationTargetKind::Category => {
            if !to_remove.is_empty() {
                sqlx::query(
                    "DELETE FROM category_transactions \
                     WHERE transactable_type = $1 AND transactable_id = $2 AND category_id = ANY($3)",
                )
                .bind(owner_type.as_str())
                .bind(plan.owner.id)
                .bind(&to_remove)
                .execute(&mut *conn)
                .await?;
            }
            for cid in to_add {
                sqlx::query(
                    "INSERT INTO category_transactions (category_id, transactable_type, transactable_id, created_at, updated_at) \
                     VALUES ($1, $2, $3, NOW(), NOW()) ON CONFLICT DO NOTHING",
                )
                .bind(cid)
                .bind(owner_type.as_str())
                .bind(plan.owner.id)
                .execute(&mut *conn)
                .await?;
            }
        }
        AllocationTargetKind::Entity => {
            if !to_remove.is_empty() {
                sqlx::query(
                    "DELETE FROM entity_transactions \
                     WHERE transactable_type = $1 AND transactable_id = $2 AND entity_id = ANY($3)",
                )
                .bind(owner_type.as_str())
                .bind(plan.owner.id)
                .bind(&to_remove)
                .execute(&mut *conn)
                .await?;
            }
            for eid in to_add {
                sqlx::query(
                    "INSERT INTO entity_transactions (entity_id, transactable_type, transactable_id, is_payer, status, price, price_to_be_returned, exchanges_count, loan_return_percentage, created_at, updated_at) \
                     VALUES ($1, $2, $3, false, 'pending', 0, 0, 0, 100.0, NOW(), NOW()) ON CONFLICT DO NOTHING",
                )
                .bind(eid)
                .bind(owner_type.as_str())
                .bind(plan.owner.id)
                .execute(&mut *conn)
                .await?;
            }
        }
    }

    Ok(())
}

fn validate_apply_outcome(
    input: &AllocationApplyInput,
    preview: &AllocationMutationPreview,
) -> Option<String> {
    if !input.confirmed {
        return Some("confirmation_required".to_owned());
    }
    if preview.digest != input.digest {
        return Some("stale_preview".to_owned());
    }
    let mode_ok = match input.mode {
        AllocationApplyMode::Strict => preview.strict_apply_available,
        AllocationApplyMode::EligibleOnly => preview.eligible_only_available,
    };
    if !mode_ok {
        return Some(if input.mode == AllocationApplyMode::Strict {
            "strict_apply_unavailable".to_owned()
        } else {
            "eligible_only_unavailable".to_owned()
        });
    }
    None
}

async fn execute_audited_plans(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    input: &AllocationApplyInput,
    plans: &[OwnerPlan],
) -> Result<(Uuid, usize), DbError> {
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
                "workflow": "allocation_mutation",
                "owner_type": input.mutation.owner_type.as_str(),
                "allocation_type": input.mutation.allocation_type.as_str(),
                "operation": input.mutation.operation.as_str(),
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    let mut applied_count = 0usize;
    let mut affected_targets = std::collections::BTreeSet::new();
    for plan in plans {
        if plan.status != AllocationPlanStatus::Eligible {
            continue;
        }
        affected_targets.extend(plan.ids_before.iter().copied());
        affected_targets.extend(plan.ids_after.iter().copied());
        apply_owner_plan_tx(
            tx.as_mut(),
            input.mutation.owner_type,
            input.mutation.allocation_type,
            plan,
        )
        .await?;
        record_audit_version_tx(
            tx,
            RecordAuditVersionInput {
                item_type: input.mutation.owner_type.as_str().to_owned(),
                item_subtype: None,
                item_id: plan.owner.id,
                event: AuditEventKind::Update,
                whodunnit: Some(user_id.to_string()),
                object: Some(json!({ "id": plan.owner.id, "allocation_ids": plan.ids_after })),
                object_changes: Some(json!({
                    "allocation_ids": [&plan.ids_before, &plan.ids_after]
                })),
                operation_id: op.id,
                owner_id: user_id,
                context_id: Some(context_id),
                mutation_source: MutationSource::Api,
                metadata: json!({ "allocation_type": input.mutation.allocation_type.as_str() }),
            },
        )
        .await?
        .map_err(|_| DbError::InvalidPoolSetting {
            detail: "audit snapshot overflow",
        })?;
        applied_count += 1;
    }

    if input.mutation.owner_type != AllocationOwnerType::Budget && !affected_targets.is_empty() {
        let affected_vec: Vec<i64> = affected_targets.into_iter().collect();
        match input.mutation.allocation_type {
            AllocationTargetKind::Category => {
                crate::repos::line_items::refresh_category_rollup_stats_tx(tx, &affected_vec)
                    .await?;
            }
            AllocationTargetKind::Entity => {
                for eid in affected_vec {
                    crate::repos::entities::refresh_entity_aggregates_tx(tx.as_mut(), user_id, eid)
                        .await?;
                }
            }
        }
    }

    Ok((op.id, applied_count))
}

/// Apply a confirmed bulk allocation mutation inside an audited transaction.
pub async fn apply_allocation_mutation(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: &AllocationApplyInput,
) -> Result<Result<AllocationMutationApplyOutcome, AllocationMutationError>, DbError> {
    let mut tx = pool.begin().await?;
    let (preview, plans) = match build_preview_with_conn(
        tx.as_mut(),
        user_id,
        context_id,
        &input.mutation,
        true,
    )
    .await?
    {
        Ok(res) => res,
        Err(err) => return Ok(Err(err)),
    };

    if let Some(reason_code) = validate_apply_outcome(input, &preview) {
        return Ok(Ok(AllocationMutationApplyOutcome {
            applied: false,
            reason_code,
            affected_count: 0,
            audit_operation_id: None,
            preview,
        }));
    }

    let (op_id, applied_count) =
        execute_audited_plans(&mut tx, user_id, context_id, input, &plans).await?;
    tx.commit().await?;

    Ok(Ok(AllocationMutationApplyOutcome {
        applied: true,
        reason_code: "applied".to_owned(),
        affected_count: applied_count,
        audit_operation_id: Some(op_id),
        preview,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_and_validates_allocation_targets() {
        assert_eq!(
            project_ids(&[1, 3], AllocationOperationKind::Add, None, Some(2)),
            Ok(vec![1, 2, 3])
        );
        assert_eq!(
            project_ids(&[1, 3], AllocationOperationKind::Add, None, Some(3)),
            Err("destination_present")
        );
        assert_eq!(
            project_ids(&[1, 3], AllocationOperationKind::Remove, Some(1), None),
            Ok(vec![3])
        );
        assert_eq!(
            project_ids(&[1, 3], AllocationOperationKind::Switch, Some(1), Some(4)),
            Ok(vec![3, 4])
        );

        let protected = TargetCatalogRow {
            label: "EXCHANGE".to_owned(),
            active: true,
            built_in: true,
        };
        assert_eq!(
            target_validation_conflict(
                AllocationTargetKind::Category,
                AllocationOperationKind::Add,
                None,
                Some(&protected),
            ),
            Some("category_protected")
        );
    }
}
