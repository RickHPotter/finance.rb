use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate};
use finance_domain::{APP_TIMEZONE, Cents};
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;
use crate::repos::audits::{
    record_graph_diff_audit_tx, snapshot_budget_graph_tx, snapshot_row_tx,
};
use crate::repos::card_transactions::{
    CatChipDbRow, MonthYearCount, TxCategoryChip, TxEntityChip, cat_chip_from_row,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::types::cents_to_pg;

#[derive(Debug, Clone, FromRow)]
pub struct CategoryRecord {
    pub id: i64,
    pub user_id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub active: bool,
    pub colour: String,
    pub parent_category_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct EntityRecord {
    pub id: i64,
    pub user_id: i64,
    pub entity_name: String,
    pub built_in: bool,
    pub active: bool,
    pub friendship_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct BudgetRecord {
    pub id: i64,
    pub user_id: i64,
    pub context_id: i64,
    pub description: String,
    pub month: i32,
    pub year: i32,
    pub value: i32,
    pub starting_value: i32,
    pub remaining_value: i32,
    pub balance: Option<i32>,
    pub order_id: Option<i32>,
    pub inclusive: bool,
    pub first_installment_only: bool,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct BudgetWithAllocations {
    pub budget: BudgetRecord,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct CreateBudgetInput {
    pub year: i32,
    pub month: i32,
    pub month_years: Vec<(i32, i32)>,
    pub value: Cents,
    pub inclusive: bool,
    pub first_installment_only: bool,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateBudgetInput {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub value: Option<Cents>,
    pub inclusive: Option<bool>,
    pub first_installment_only: Option<bool>,
    pub active: Option<bool>,
    pub category_ids: Option<Vec<i64>>,
    pub entity_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetError {
    InvalidMonthYear,
    ValueMustBeNonPositive,
    MissingAllocations,
    CategoryNotOwned,
    EntityNotOwned,
    DuplicateBudget,
    InvalidName,
    DuplicateName,
}

#[must_use]
pub fn synthesize_budget_description(
    category_names: &[String],
    entity_names: &[String],
    inclusive: bool,
) -> String {
    let mut groups = Vec::new();
    if !category_names.is_empty() {
        groups.push(format!("[ {} ]", category_names.join(" | ")));
    }
    if !entity_names.is_empty() {
        groups.push(format!("( {} )", entity_names.join(" | ")));
    }
    groups.join(if inclusive { " && " } else { " || " })
}

#[must_use]
pub fn compute_budget_values(requested_value: i32, matched_sum_i64: i64) -> (i32, i32) {
    let clamped_matched = i32::try_from(matched_sum_i64).unwrap_or(if matched_sum_i64 < 0 {
        i32::MIN
    } else {
        i32::MAX
    });
    let effective_value = requested_value.min(clamped_matched);
    let remaining_value = effective_value.saturating_sub(clamped_matched);
    (effective_value, remaining_value)
}

fn valid_month_year(year: i32, month: i32) -> bool {
    let Ok(m_u32) = u32::try_from(month) else {
        return false;
    };
    (1..=12).contains(&m_u32) && NaiveDate::from_ymd_opt(year, m_u32, 1).is_some()
}

pub async fn list_categories_for_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<CategoryRecord>, DbError> {
    sqlx::query_as::<_, CategoryRecord>(
        "SELECT id, user_id, category_name, built_in, active, colour, parent_category_id \
         FROM categories WHERE user_id = $1 ORDER BY category_name ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(DbError::Sqlx)
}

pub async fn create_category_for_user(
    pool: &PgPool,
    user_id: i64,
    name: &str,
    colour: Option<&str>,
) -> Result<Result<CategoryRecord, BudgetError>, DbError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        return Ok(Err(BudgetError::InvalidName));
    }

    let mut tx = pool.begin().await?;
    let hex = colour.map_or("#f1f5f9", str::trim);
    let row = sqlx::query_as::<_, CategoryRecord>(
        "INSERT INTO categories (user_id, category_name, built_in, active, colour, created_at, updated_at) \
         VALUES ($1, $2, false, true, $3, NOW(), NOW()) \
         RETURNING id, user_id, category_name, built_in, active, colour, parent_category_id",
    )
    .bind(user_id)
    .bind(trimmed)
    .bind(hex)
    .fetch_one(&mut *tx)
    .await;

    let cat = match row {
        Ok(cat) => cat,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(BudgetError::DuplicateName));
        }
        Err(e) => return Err(DbError::Sqlx(e)),
    };

    let after_snap = snapshot_row_tx(&mut tx, "Category", cat.id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    record_graph_diff_audit_tx(&mut tx, user_id, None, "create_category", &[], &after_snap).await?;
    tx.commit().await?;
    Ok(Ok(cat))
}

pub async fn list_entities_for_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<EntityRecord>, DbError> {
    sqlx::query_as::<_, EntityRecord>(
        "SELECT id, user_id, entity_name, built_in, active, friendship_id \
         FROM entities WHERE user_id = $1 ORDER BY entity_name ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .map_err(DbError::Sqlx)
}

pub async fn create_entity_for_user(
    pool: &PgPool,
    user_id: i64,
    name: &str,
    friendship_id: Option<i64>,
    avatar_name: Option<&str>,
    active: Option<bool>,
) -> Result<Result<EntityRecord, BudgetError>, DbError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        return Ok(Err(BudgetError::InvalidName));
    }

    if let Some(fid) = friendship_id {
        let valid: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM friendships WHERE id = $1 AND (user_id = $2 OR friend_id = $2) LIMIT 1",
        )
        .bind(fid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        if valid.is_none() {
            return Ok(Err(BudgetError::EntityNotOwned));
        }
    }

    let mut tx = pool.begin().await?;
    let default_avatar = if friendship_id.is_some() {
        "default"
    } else {
        "people/1.png"
    };
    let final_avatar = avatar_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_avatar);
    let final_active = active.unwrap_or(true);
    let row = sqlx::query_as::<_, EntityRecord>(
        "INSERT INTO entities (user_id, entity_name, built_in, active, friendship_id, avatar_name, created_at, updated_at) \
         VALUES ($1, $2, false, $3, $4, $5, NOW(), NOW()) \
         RETURNING id, user_id, entity_name, built_in, active, friendship_id",
    )
    .bind(user_id)
    .bind(trimmed)
    .bind(final_active)
    .bind(friendship_id)
    .bind(final_avatar)
    .fetch_one(&mut *tx)
    .await;

    let ent = match row {
        Ok(ent) => ent,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(BudgetError::DuplicateName));
        }
        Err(e) => return Err(DbError::Sqlx(e)),
    };

    let after_snap = snapshot_row_tx(&mut tx, "Entity", ent.id)
        .await?
        .into_iter()
        .collect::<Vec<_>>();
    record_graph_diff_audit_tx(&mut tx, user_id, None, "create_entity", &[], &after_snap).await?;
    tx.commit().await?;
    Ok(Ok(ent))
}

pub async fn list_budgets(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    year: Option<i32>,
    month: Option<i32>,
) -> Result<Vec<BudgetWithAllocations>, DbError> {
    let mut tx = pool.begin().await?;
    refresh_context_budgets_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let rows = sqlx::query_as::<_, BudgetRecord>(
        "SELECT id, user_id, context_id, description, month, year, value, starting_value, \
                remaining_value, balance, order_id, inclusive, first_installment_only, active \
         FROM budgets \
         WHERE user_id = $1 AND context_id = $2 \
           AND ($3::integer IS NULL OR year = $3) \
           AND ($4::integer IS NULL OR month = $4) \
         ORDER BY year ASC, month ASC, order_id ASC NULLS LAST, id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(year)
    .bind(month)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for budget in rows {
        let (category_ids, entity_ids) = fetch_budget_allocations(pool, budget.id).await?;
        out.push(BudgetWithAllocations {
            budget,
            category_ids,
            entity_ids,
        });
    }
    Ok(out)
}

pub async fn find_budget(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    budget_id: i64,
) -> Result<Option<BudgetWithAllocations>, DbError> {
    let row = sqlx::query_as::<_, BudgetRecord>(
        "SELECT id, user_id, context_id, description, month, year, value, starting_value, \
                remaining_value, balance, order_id, inclusive, first_installment_only, active \
         FROM budgets WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
    )
    .bind(budget_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    let Some(budget) = row else {
        return Ok(None);
    };
    let (category_ids, entity_ids) = fetch_budget_allocations(pool, budget.id).await?;
    Ok(Some(BudgetWithAllocations {
        budget,
        category_ids,
        entity_ids,
    }))
}

#[allow(clippy::too_many_lines)]
pub async fn create_budgets(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    input: CreateBudgetInput,
) -> Result<Result<Vec<BudgetWithAllocations>, BudgetError>, DbError> {
    let Ok(value_i32) = cents_to_pg(input.value) else {
        return Ok(Err(BudgetError::ValueMustBeNonPositive));
    };
    if value_i32 > 0 {
        return Ok(Err(BudgetError::ValueMustBeNonPositive));
    }

    let cat_ids = dedup(&input.category_ids);
    let ent_ids = dedup(&input.entity_ids);
    if cat_ids.is_empty() && ent_ids.is_empty() {
        return Ok(Err(BudgetError::MissingAllocations));
    }

    let targets = if input.month_years.is_empty() {
        vec![(input.year, input.month)]
    } else {
        input.month_years.clone()
    };
    for &(y, m) in &targets {
        if !valid_month_year(y, m) {
            return Ok(Err(BudgetError::InvalidMonthYear));
        }
    }

    let (cat_names, ent_names) = match load_owned_names(pool, user_id, &cat_ids, &ent_ids).await? {
        Ok(names) => names,
        Err(err) => return Ok(Err(err)),
    };
    let description = synthesize_budget_description(&cat_names, &ent_names, input.inclusive);

    let mut tx = pool.begin().await?;
    let mut created_ids = Vec::with_capacity(targets.len());

    for &(year, month) in &targets {
        if !check_budget_uniqueness_tx(
            &mut tx,
            context_id,
            None,
            year,
            month,
            input.inclusive,
            &cat_ids,
            &ent_ids,
        )
        .await?
        {
            return Ok(Err(BudgetError::DuplicateBudget));
        }

        let matched_sum = compute_matched_installments_sum_tx(
            &mut tx,
            user_id,
            context_id,
            year,
            month,
            input.inclusive,
            input.first_installment_only,
            &cat_ids,
            &ent_ids,
        )
        .await?;
        let (effective_val, remaining_val) = compute_budget_values(value_i32, matched_sum);

        let budget_id: i64 = sqlx::query_scalar(
            "INSERT INTO budgets \
                (user_id, context_id, description, month, year, value, starting_value, \
                 remaining_value, inclusive, first_installment_only, active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, true, NOW(), NOW()) RETURNING id",
        )
        .bind(user_id)
        .bind(context_id)
        .bind(&description)
        .bind(month)
        .bind(year)
        .bind(effective_val)
        .bind(value_i32)
        .bind(remaining_val)
        .bind(input.inclusive)
        .bind(input.first_installment_only)
        .fetch_one(&mut *tx)
        .await?;

        replace_budget_allocations_tx(&mut tx, budget_id, &cat_ids, &ent_ids).await?;
        let after_graph = snapshot_budget_graph_tx(&mut tx, budget_id).await?;
        record_graph_diff_audit_tx(
            &mut tx,
            user_id,
            Some(context_id),
            "create_budget",
            &[],
            &after_graph,
        )
        .await?;
        created_ids.push(budget_id);
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let mut result = Vec::with_capacity(created_ids.len());
    for id in created_ids {
        if let Some(found) = find_budget(pool, user_id, context_id, id).await? {
            result.push(found);
        }
    }
    Ok(Ok(result))
}

#[allow(clippy::too_many_lines)]
pub async fn update_budget(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    budget_id: i64,
    input: UpdateBudgetInput,
) -> Result<Option<Result<BudgetWithAllocations, BudgetError>>, DbError> {
    let Some(existing) = find_budget(pool, user_id, context_id, budget_id).await? else {
        return Ok(None);
    };

    let next_year = input.year.unwrap_or(existing.budget.year);
    let next_month = input.month.unwrap_or(existing.budget.month);
    if !valid_month_year(next_year, next_month) {
        return Ok(Some(Err(BudgetError::InvalidMonthYear)));
    }

    let next_value = match input.value {
        Some(v) => {
            let Ok(v_i32) = cents_to_pg(v) else {
                return Ok(Some(Err(BudgetError::ValueMustBeNonPositive)));
            };
            if v_i32 > 0 {
                return Ok(Some(Err(BudgetError::ValueMustBeNonPositive)));
            }
            v_i32
        }
        None => existing.budget.value,
    };

    let next_cat_ids = input
        .category_ids
        .as_deref()
        .map_or_else(|| existing.category_ids.clone(), dedup);
    let next_ent_ids = input
        .entity_ids
        .as_deref()
        .map_or_else(|| existing.entity_ids.clone(), dedup);
    if next_cat_ids.is_empty() && next_ent_ids.is_empty() {
        return Ok(Some(Err(BudgetError::MissingAllocations)));
    }

    let next_inclusive = input.inclusive.unwrap_or(existing.budget.inclusive);
    let next_first_only = input
        .first_installment_only
        .unwrap_or(existing.budget.first_installment_only);
    let next_active = input.active.unwrap_or(existing.budget.active);

    let (cat_names, ent_names) =
        match load_owned_names(pool, user_id, &next_cat_ids, &next_ent_ids).await? {
            Ok(names) => names,
            Err(err) => return Ok(Some(Err(err))),
        };
    let next_desc = synthesize_budget_description(&cat_names, &ent_names, next_inclusive);

    let mut tx = pool.begin().await?;
    let before_graph = snapshot_budget_graph_tx(&mut tx, budget_id).await?;
    if !check_budget_uniqueness_tx(
        &mut tx,
        context_id,
        Some(budget_id),
        next_year,
        next_month,
        next_inclusive,
        &next_cat_ids,
        &next_ent_ids,
    )
    .await?
    {
        return Ok(Some(Err(BudgetError::DuplicateBudget)));
    }

    let matched_sum = compute_matched_installments_sum_tx(
        &mut tx,
        user_id,
        context_id,
        next_year,
        next_month,
        next_inclusive,
        next_first_only,
        &next_cat_ids,
        &next_ent_ids,
    )
    .await?;
    let (effective_val, remaining_val) = compute_budget_values(next_value, matched_sum);

    sqlx::query(
        "UPDATE budgets \
         SET description = $1, month = $2, year = $3, value = $4, remaining_value = $5, \
             inclusive = $6, first_installment_only = $7, active = $8, updated_at = NOW() \
         WHERE id = $9",
    )
    .bind(next_desc)
    .bind(next_month)
    .bind(next_year)
    .bind(effective_val)
    .bind(remaining_val)
    .bind(next_inclusive)
    .bind(next_first_only)
    .bind(next_active)
    .bind(budget_id)
    .execute(&mut *tx)
    .await?;

    replace_budget_allocations_tx(&mut tx, budget_id, &next_cat_ids, &next_ent_ids).await?;
    let after_graph = snapshot_budget_graph_tx(&mut tx, budget_id).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "update_budget",
        &before_graph,
        &after_graph,
    )
    .await?;
    tx.commit().await?;

    Ok(find_budget(pool, user_id, context_id, budget_id).await?.map(Ok))
}

pub async fn delete_budget(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    budget_id: i64,
) -> Result<bool, DbError> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM budgets WHERE id = $1 AND user_id = $2 AND context_id = $3 LIMIT 1",
    )
    .bind(budget_id)
    .bind(user_id)
    .bind(context_id)
    .fetch_optional(pool)
    .await?;

    if existing.is_none() {
        return Ok(false);
    }

    let mut tx = pool.begin().await?;
    let before_graph = snapshot_budget_graph_tx(&mut tx, budget_id).await?;
    sqlx::query("DELETE FROM budget_categories WHERE budget_id = $1")
        .bind(budget_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM budget_entities WHERE budget_id = $1")
        .bind(budget_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM budgets WHERE id = $1")
        .bind(budget_id)
        .execute(&mut *tx)
        .await?;

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    record_graph_diff_audit_tx(
        &mut tx,
        user_id,
        Some(context_id),
        "delete_budget",
        &before_graph,
        &[],
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub(crate) async fn refresh_context_budgets_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
) -> Result<(), DbError> {
    let budgets = sqlx::query_as::<_, BudgetRecord>(
        "SELECT id, user_id, context_id, description, month, year, value, starting_value, \
                remaining_value, balance, order_id, inclusive, first_installment_only, active \
         FROM budgets WHERE context_id = $1",
    )
    .bind(context_id)
    .fetch_all(&mut **tx)
    .await?;

    for b in budgets {
        let cat_ids: Vec<i64> =
            sqlx::query_scalar("SELECT category_id FROM budget_categories WHERE budget_id = $1")
                .bind(b.id)
                .fetch_all(&mut **tx)
                .await?;
        let ent_ids: Vec<i64> =
            sqlx::query_scalar("SELECT entity_id FROM budget_entities WHERE budget_id = $1")
                .bind(b.id)
                .fetch_all(&mut **tx)
                .await?;

        let matched_sum = compute_matched_installments_sum_tx(
            tx,
            b.user_id,
            b.context_id,
            b.year,
            b.month,
            b.inclusive,
            b.first_installment_only,
            &cat_ids,
            &ent_ids,
        )
        .await?;
        let (eff_val, rem_val) = compute_budget_values(b.value, matched_sum);

        if eff_val != b.value || rem_val != b.remaining_value {
            sqlx::query(
                "UPDATE budgets SET value = $1, remaining_value = $2, updated_at = NOW() WHERE id = $3",
            )
            .bind(eff_val)
            .bind(rem_val)
            .bind(b.id)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

fn dedup(ids: &[i64]) -> Vec<i64> {
    let set: BTreeSet<i64> = ids.iter().copied().collect();
    set.into_iter().collect()
}

async fn load_owned_names(
    pool: &PgPool,
    user_id: i64,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<Result<(Vec<String>, Vec<String>), BudgetError>, DbError> {
    let mut cat_names = Vec::with_capacity(cat_ids.len());
    for &cid in cat_ids {
        let name: Option<String> = sqlx::query_scalar(
            "SELECT category_name FROM categories WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        let Some(name) = name else {
            return Ok(Err(BudgetError::CategoryNotOwned));
        };
        cat_names.push(name);
    }

    let mut ent_names = Vec::with_capacity(ent_ids.len());
    for &eid in ent_ids {
        let name: Option<String> = sqlx::query_scalar(
            "SELECT entity_name FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1",
        )
        .bind(eid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        let Some(name) = name else {
            return Ok(Err(BudgetError::EntityNotOwned));
        };
        ent_names.push(name);
    }

    Ok(Ok((cat_names, ent_names)))
}

async fn fetch_budget_allocations(
    pool: &PgPool,
    budget_id: i64,
) -> Result<(Vec<i64>, Vec<i64>), DbError> {
    let cat_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT category_id FROM budget_categories WHERE budget_id = $1 ORDER BY id ASC",
    )
    .bind(budget_id)
    .fetch_all(pool)
    .await?;
    let ent_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT entity_id FROM budget_entities WHERE budget_id = $1 ORDER BY id ASC",
    )
    .bind(budget_id)
    .fetch_all(pool)
    .await?;
    Ok((cat_ids, ent_ids))
}

async fn replace_budget_allocations_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    budget_id: i64,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<(), DbError> {
    sqlx::query("DELETE FROM budget_categories WHERE budget_id = $1")
        .bind(budget_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM budget_entities WHERE budget_id = $1")
        .bind(budget_id)
        .execute(&mut **tx)
        .await?;

    for &cid in cat_ids {
        sqlx::query(
            "INSERT INTO budget_categories (budget_id, category_id, created_at, updated_at) \
             VALUES ($1, $2, NOW(), NOW())",
        )
        .bind(budget_id)
        .bind(cid)
        .execute(&mut **tx)
        .await?;
    }
    for &eid in ent_ids {
        sqlx::query(
            "INSERT INTO budget_entities (budget_id, entity_id, created_at, updated_at) \
             VALUES ($1, $2, NOW(), NOW())",
        )
        .bind(budget_id)
        .bind(eid)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn check_budget_uniqueness_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context_id: i64,
    exclude_id: Option<i64>,
    year: i32,
    month: i32,
    inclusive: bool,
    cat_ids: &[i64],
    ent_ids: &[i64],
) -> Result<bool, DbError> {
    if inclusive && !cat_ids.is_empty() && !ent_ids.is_empty() {
        let conflict: Option<i64> = sqlx::query_scalar(
            "SELECT b.id FROM budgets b \
             JOIN budget_categories bc ON bc.budget_id = b.id \
             JOIN budget_entities be ON be.budget_id = b.id \
             WHERE b.context_id = $1 AND b.year = $2 AND b.month = $3 \
               AND ($4::bigint IS NULL OR b.id <> $4) \
               AND bc.category_id = ANY($5) AND be.entity_id = ANY($6) \
             LIMIT 1",
        )
        .bind(context_id)
        .bind(year)
        .bind(month)
        .bind(exclude_id)
        .bind(cat_ids)
        .bind(ent_ids)
        .fetch_optional(&mut **tx)
        .await?;
        return Ok(conflict.is_none());
    }

    if !cat_ids.is_empty() {
        let cat_conflict: Option<i64> = sqlx::query_scalar(
            "SELECT b.id FROM budgets b \
             JOIN budget_categories bc ON bc.budget_id = b.id \
             WHERE b.context_id = $1 AND b.year = $2 AND b.month = $3 \
               AND ($4::bigint IS NULL OR b.id <> $4) \
               AND bc.category_id = ANY($5) \
             LIMIT 1",
        )
        .bind(context_id)
        .bind(year)
        .bind(month)
        .bind(exclude_id)
        .bind(cat_ids)
        .fetch_optional(&mut **tx)
        .await?;
        if cat_conflict.is_some() {
            return Ok(false);
        }
    }

    if !ent_ids.is_empty() {
        let ent_conflict: Option<i64> = sqlx::query_scalar(
            "SELECT b.id FROM budgets b \
             JOIN budget_entities be ON be.budget_id = b.id \
             WHERE b.context_id = $1 AND b.year = $2 AND b.month = $3 \
               AND ($4::bigint IS NULL OR b.id <> $4) \
               AND be.entity_id = ANY($5) \
             LIMIT 1",
        )
        .bind(context_id)
        .bind(year)
        .bind(month)
        .bind(exclude_id)
        .bind(ent_ids)
        .fetch_optional(&mut **tx)
        .await?;
        if ent_conflict.is_some() {
            return Ok(false);
        }
    }

    Ok(true)
}

async fn expand_category_subtree_ids_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    root_ids: &[i64],
) -> Result<Vec<i64>, DbError> {
    if root_ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_scalar(
        "WITH RECURSIVE tree AS ( \
            SELECT id FROM categories WHERE user_id = $1 AND id = ANY($2) \
            UNION ALL \
            SELECT c.id FROM categories c JOIN tree t ON c.parent_category_id = t.id \
         ) SELECT DISTINCT id FROM tree",
    )
    .bind(user_id)
    .bind(root_ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(DbError::Sqlx)
}

#[allow(clippy::too_many_arguments)]
async fn compute_matched_installments_sum_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    context_id: i64,
    year: i32,
    month: i32,
    inclusive: bool,
    first_installment_only: bool,
    raw_category_ids: &[i64],
    entity_ids: &[i64],
) -> Result<i64, DbError> {
    let category_ids = expand_category_subtree_ids_tx(tx, user_id, raw_category_ids).await?;
    if category_ids.is_empty() && entity_ids.is_empty() {
        return Ok(0);
    }

    let has_cats = !category_ids.is_empty();
    let has_ents = !entity_ids.is_empty();
    let require_both = inclusive && has_cats && has_ents;

    let cash_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(i.price), 0) FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CashTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CashTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CashTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CashTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(context_id)
    .bind(year)
    .bind(month)
    .bind(first_installment_only)
    .bind(require_both)
    .bind(&category_ids)
    .bind(entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_one(&mut **tx)
    .await?;

    let card_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(i.price), 0) FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CardTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CardTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CardTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CardTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(context_id)
    .bind(year)
    .bind(month)
    .bind(first_installment_only)
    .bind(require_both)
    .bind(&category_ids)
    .bind(entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_one(&mut **tx)
    .await?;

    let composite_sum = compute_composite_installments_sum_tx(
        tx,
        CompositeBudgetMatchQuery {
            context_id,
            year,
            month,
            first_installment_only,
            require_both,
            category_ids: &category_ids,
            entity_ids,
        },
    )
    .await?;

    Ok(cash_sum + card_sum + composite_sum)
}

struct CompositeBudgetMatchQuery<'a> {
    context_id: i64,
    year: i32,
    month: i32,
    first_installment_only: bool,
    require_both: bool,
    category_ids: &'a [i64],
    entity_ids: &'a [i64],
}

async fn compute_composite_installments_sum_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    q: CompositeBudgetMatchQuery<'_>,
) -> Result<i64, DbError> {
    let has_cats = !q.category_ids.is_empty();
    let has_ents = !q.entity_ids.is_empty();
    let composite_cash_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(ROUND(i.price::numeric * li.price::numeric / NULLIF(ct.price, 0))::bigint), 0)::bigint \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         JOIN line_items li ON li.transactable_type = 'CashTransaction' AND li.transactable_id = ct.id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_one(&mut **tx)
    .await?;

    let composite_card_sum: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(ROUND(i.price::numeric * li.price::numeric / NULLIF(ct.price, 0))::bigint), 0)::bigint \
         FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         JOIN line_items li ON li.transactable_type = 'CardTransaction' AND li.transactable_id = ct.id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_one(&mut **tx)
    .await?;

    Ok(composite_cash_sum + composite_card_sum)
}

#[derive(Debug, Clone, Default)]
pub struct BudgetIndexFilter {
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub month_years: Vec<i32>,
    pub all_month_years: bool,
    pub use_default_period: bool,
    pub search: Option<String>,
    pub category_ids: Vec<i64>,
    pub entity_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct BudgetIndexResult {
    pub budgets: Vec<BudgetWithAllocations>,
    pub categories_by_budget: HashMap<i64, Vec<TxCategoryChip>>,
    pub entities_by_budget: HashMap<i64, Vec<TxEntityChip>>,
    pub month_year_counts: Vec<MonthYearCount>,
    pub available_years: Vec<i32>,
    pub default_month_years: Vec<i32>,
    pub active_month_years: Vec<i32>,
    pub total_filtered_cents: Cents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkBudgetAction {
    MakeInclusive,
    MakeExclusive,
    FirstInstallmentOnly,
    AllInstallments,
    Destroy,
}

impl BulkBudgetAction {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "make_inclusive" => Some(Self::MakeInclusive),
            "make_exclusive" => Some(Self::MakeExclusive),
            "first_installment_only" => Some(Self::FirstInstallmentOnly),
            "all_installments" => Some(Self::AllInstallments),
            "destroy" => Some(Self::Destroy),
            _ => None,
        }
    }
}

#[derive(FromRow)]
struct BudgetEntChipDbRow {
    transactable_id: i64,
    id: i64,
    entity_name: String,
    avatar_name: String,
    avatar_attachment_id: Option<i64>,
}

pub(crate) fn compute_default_budget_month_years(min_year: i32, min_month: i32) -> Vec<i32> {
    let first = min_year * 100 + min_month;
    let (next_y, next_m) = if min_month >= 12 {
        (min_year + 1, 1)
    } else {
        (min_year, min_month + 1)
    };
    vec![first, next_y * 100 + next_m]
}

pub async fn fetch_budget_chips_for_ids(
    pool: &PgPool,
    budget_ids: &[i64],
) -> Result<
    (
        HashMap<i64, Vec<TxCategoryChip>>,
        HashMap<i64, Vec<TxEntityChip>>,
    ),
    DbError,
> {
    let mut cats: HashMap<i64, Vec<TxCategoryChip>> = HashMap::new();
    let mut ents: HashMap<i64, Vec<TxEntityChip>> = HashMap::new();
    if budget_ids.is_empty() {
        return Ok((cats, ents));
    }

    let cat_rows = sqlx::query_as::<_, CatChipDbRow>(
        "SELECT DISTINCT bc.budget_id AS transactable_id, c.id, c.category_name, c.built_in, c.colour, \
                c.text_colour_mode, c.text_colour, c.parent_category_id, \
                parent.category_name AS parent_category_name, \
                COALESCE(parent.built_in, false) AS parent_built_in \
         FROM budget_categories bc \
         INNER JOIN categories c ON c.id = bc.category_id \
         LEFT JOIN categories parent ON parent.id = c.parent_category_id \
         WHERE bc.budget_id = ANY($1) \
         ORDER BY c.category_name ASC, c.id ASC",
    )
    .bind(budget_ids)
    .fetch_all(pool)
    .await?;

    for row in cat_rows {
        cats.entry(row.transactable_id)
            .or_default()
            .push(cat_chip_from_row(row));
    }

    let ent_rows = sqlx::query_as::<_, BudgetEntChipDbRow>(
        "SELECT DISTINCT be.budget_id AS transactable_id, e.id, e.entity_name, e.avatar_name, \
                COALESCE( \
                  (SELECT asa.id FROM active_storage_attachments asa \
                   WHERE asa.record_type = 'Entity' AND asa.record_id = e.id AND asa.name = 'avatar' \
                   ORDER BY asa.id DESC LIMIT 1), \
                  CASE WHEN e.avatar_name = 'default' AND e.friendship_id IS NOT NULL THEN \
                    (SELECT asa.id FROM friendships f \
                     INNER JOIN user_profiles up \
                       ON up.user_id = CASE WHEN f.user_id = e.user_id THEN f.friend_id ELSE f.user_id END \
                     INNER JOIN active_storage_attachments asa \
                       ON asa.record_type = 'UserProfile' AND asa.record_id = up.id AND asa.name = 'avatar' \
                     WHERE f.id = e.friendship_id AND f.state = 'accepted' \
                     ORDER BY asa.id DESC LIMIT 1) \
                  END \
                ) AS avatar_attachment_id \
         FROM budget_entities be \
         INNER JOIN entities e ON e.id = be.entity_id \
         WHERE be.budget_id = ANY($1) \
         ORDER BY e.entity_name ASC, e.id ASC",
    )
    .bind(budget_ids)
    .fetch_all(pool)
    .await?;

    for row in ent_rows {
        ents.entry(row.transactable_id)
            .or_default()
            .push(TxEntityChip {
                id: row.id,
                entity_name: row.entity_name,
                avatar_name: row.avatar_name,
                avatar_attachment_id: row.avatar_attachment_id,
                exchanges_count: 0,
                price_to_be_returned: Cents::ZERO,
                exchange_bound_type: None,
            });
    }

    Ok((cats, ents))
}

fn build_budget_period_summary(
    rows: &[BudgetRecord],
    filter: &BudgetIndexFilter,
    default_month_years: &[i32],
) -> (Vec<MonthYearCount>, Vec<i32>, Vec<i32>) {
    let mut counts: BTreeMap<i32, MonthYearCount> = BTreeMap::new();
    let mut years: BTreeSet<i32> = BTreeSet::new();

    for row in rows {
        let my = row.year * 100 + row.month;
        years.insert(row.year);
        let entry = counts.entry(my).or_insert(MonthYearCount {
            year: row.year,
            month: row.month,
            month_year: my,
            count: 0,
            total_cents: Cents::ZERO,
        });
        entry.count += 1;
        entry.total_cents = Cents::new(entry.total_cents.as_i64() + i64::from(row.value));
    }

    let mut active = if filter.all_month_years {
        Vec::new()
    } else if !filter.month_years.is_empty() {
        filter.month_years.clone()
    } else if filter.year.is_some() || filter.month.is_some() {
        Vec::new()
    } else if filter.use_default_period {
        default_month_years.to_vec()
    } else {
        Vec::new()
    };
    active.sort_unstable();
    active.dedup();

    (
        counts.into_values().collect(),
        years.into_iter().collect(),
        active,
    )
}

pub async fn list_budgets_index(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    filter: &BudgetIndexFilter,
) -> Result<BudgetIndexResult, DbError> {
    let mut tx = pool.begin().await?;
    refresh_context_budgets_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let cat_filter = (!filter.category_ids.is_empty()).then_some(&filter.category_ids[..]);
    let ent_filter = (!filter.entity_ids.is_empty()).then_some(&filter.entity_ids[..]);

    let all_matching = sqlx::query_as::<_, BudgetRecord>(
        "SELECT b.id, b.user_id, b.context_id, b.description, b.month, b.year, b.value, b.starting_value, \
                b.remaining_value, b.balance, b.order_id, b.inclusive, b.first_installment_only, b.active \
         FROM budgets b \
         WHERE b.user_id = $1 AND b.context_id = $2 \
           AND ($3::text IS NULL OR b.description ILIKE $3) \
           AND ($4::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM budget_categories bc \
             LEFT JOIN categories c ON c.id = bc.category_id \
             WHERE bc.budget_id = b.id AND (bc.category_id = ANY($4) OR c.parent_category_id = ANY($4)) \
           )) \
           AND ($5::bigint[] IS NULL OR EXISTS ( \
             SELECT 1 FROM budget_entities be \
             WHERE be.budget_id = b.id AND be.entity_id = ANY($5) \
           )) \
         ORDER BY b.year ASC, b.month ASC, b.order_id ASC NULLS LAST, b.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(search_pattern)
    .bind(cat_filter)
    .bind(ent_filter)
    .fetch_all(pool)
    .await?;

    let today = chrono::Utc::now().with_timezone(&APP_TIMEZONE).date_naive();
    let min_active = all_matching
        .iter()
        .filter(|b| b.active)
        .map(|b| (b.year, b.month))
        .min()
        .unwrap_or((today.year(), i32::try_from(today.month()).unwrap_or(1)));
    let default_month_years = compute_default_budget_month_years(min_active.0, min_active.1);

    let (month_year_counts, available_years, active_month_years) =
        build_budget_period_summary(&all_matching, filter, &default_month_years);
    let active_set: BTreeSet<i32> = active_month_years.iter().copied().collect();

    let visible: Vec<BudgetRecord> = all_matching
        .into_iter()
        .filter(|b| {
            if filter.all_month_years {
                return true;
            }
            if !active_set.is_empty() {
                return active_set.contains(&(b.year * 100 + b.month));
            }
            if let Some(y) = filter.year
                && b.year != y
            {
                return false;
            }
            if let Some(m) = filter.month
                && b.month != m
            {
                return false;
            }
            true
        })
        .collect();

    let total_filtered_cents = Cents::new(visible.iter().map(|b| i64::from(b.value)).sum());
    let visible_ids: Vec<i64> = visible.iter().map(|b| b.id).collect();
    let (categories_by_budget, entities_by_budget) =
        fetch_budget_chips_for_ids(pool, &visible_ids).await?;

    let mut budgets = Vec::with_capacity(visible.len());
    for budget in visible {
        let cat_ids = categories_by_budget
            .get(&budget.id)
            .map_or_default(|v| v.iter().map(|c| c.id).collect());
        let ent_ids = entities_by_budget
            .get(&budget.id)
            .map_or_default(|v| v.iter().map(|e| e.id).collect());
        budgets.push(BudgetWithAllocations {
            budget,
            category_ids: cat_ids,
            entity_ids: ent_ids,
        });
    }

    Ok(BudgetIndexResult {
        budgets,
        categories_by_budget,
        entities_by_budget,
        month_year_counts,
        available_years,
        default_month_years,
        active_month_years,
        total_filtered_cents,
    })
}

pub async fn bulk_mutate_budgets(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    ids: &[i64],
    action: BulkBudgetAction,
) -> Result<usize, DbError> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut tx = pool.begin().await?;
    let owned_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM budgets WHERE id = ANY($1) AND user_id = $2 AND context_id = $3",
    )
    .bind(ids)
    .bind(user_id)
    .bind(context_id)
    .fetch_all(&mut *tx)
    .await?;

    if owned_ids.is_empty() {
        tx.commit().await?;
        return Ok(0);
    }

    let mut before_graph = Vec::new();
    for &bid in &owned_ids {
        before_graph.extend(snapshot_budget_graph_tx(&mut tx, bid).await?);
    }

    let is_destroy = matches!(action, BulkBudgetAction::Destroy);
    let affected = match action {
        BulkBudgetAction::MakeInclusive => {
            sqlx::query("UPDATE budgets SET inclusive = true, updated_at = NOW() WHERE id = ANY($1)")
                .bind(&owned_ids)
                .execute(&mut *tx)
                .await?
                .rows_affected()
        }
        BulkBudgetAction::MakeExclusive => {
            sqlx::query("UPDATE budgets SET inclusive = false, updated_at = NOW() WHERE id = ANY($1)")
                .bind(&owned_ids)
                .execute(&mut *tx)
                .await?
                .rows_affected()
        }
        BulkBudgetAction::FirstInstallmentOnly => {
            sqlx::query(
                "UPDATE budgets SET first_installment_only = true, updated_at = NOW() WHERE id = ANY($1)",
            )
            .bind(&owned_ids)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        }
        BulkBudgetAction::AllInstallments => {
            sqlx::query(
                "UPDATE budgets SET first_installment_only = false, updated_at = NOW() WHERE id = ANY($1)",
            )
            .bind(&owned_ids)
            .execute(&mut *tx)
            .await?
            .rows_affected()
        }
        BulkBudgetAction::Destroy => {
            sqlx::query("DELETE FROM budget_categories WHERE budget_id = ANY($1)")
                .bind(&owned_ids)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM budget_entities WHERE budget_id = ANY($1)")
                .bind(&owned_ids)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM budgets WHERE id = ANY($1)")
                .bind(&owned_ids)
                .execute(&mut *tx)
                .await?
                .rows_affected()
        }
    };

    refresh_context_budgets_tx(&mut tx, context_id).await?;
    recalculate_context_balances_tx(&mut tx, context_id).await?;
    if affected > 0 {
        let mut after_graph = Vec::new();
        if !is_destroy {
            for &bid in &owned_ids {
                after_graph.extend(snapshot_budget_graph_tx(&mut tx, bid).await?);
            }
        }
        record_graph_diff_audit_tx(
            &mut tx,
            user_id,
            Some(context_id),
            "bulk_mutate_budgets",
            &before_graph,
            &after_graph,
        )
        .await?;
    }
    tx.commit().await?;

    Ok(usize::try_from(affected).unwrap_or(0))
}

#[derive(Debug, Clone, FromRow)]
pub struct BudgetMatchedTransactionRecord {
    pub transactable_type: String,
    pub transactable_id: i64,
    pub line_item_id: Option<i64>,
    pub description: String,
    pub line_item_description: Option<String>,
    pub comment: Option<String>,
    pub date: chrono::NaiveDateTime,
    pub installment_number: i32,
    pub installments_count: i32,
    pub source_name: Option<String>,
    pub paid: bool,
    pub amount_cents: i64,
}

pub async fn fetch_budget_matched_transactions(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    budget: &BudgetWithAllocations,
) -> Result<Vec<BudgetMatchedTransactionRecord>, DbError> {
    let mut tx = pool.begin().await?;
    let category_ids =
        expand_category_subtree_ids_tx(&mut tx, user_id, &budget.category_ids).await?;
    if category_ids.is_empty() && budget.entity_ids.is_empty() {
        return Ok(Vec::new());
    }
    let require_both =
        budget.budget.inclusive && !category_ids.is_empty() && !budget.entity_ids.is_empty();
    let q = CompositeBudgetMatchQuery {
        context_id,
        year: budget.budget.year,
        month: budget.budget.month,
        first_installment_only: budget.budget.first_installment_only,
        require_both,
        category_ids: &category_ids,
        entity_ids: &budget.entity_ids,
    };
    let mut rows = fetch_ordinary_budget_matches_tx(&mut tx, &q).await?;
    rows.extend(fetch_composite_budget_matches_tx(&mut tx, &q).await?);
    rows.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.transactable_id.cmp(&b.transactable_id))
            .then_with(|| a.installment_number.cmp(&b.installment_number))
    });
    Ok(rows)
}

async fn fetch_ordinary_budget_matches_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    q: &CompositeBudgetMatchQuery<'_>,
) -> Result<Vec<BudgetMatchedTransactionRecord>, DbError> {
    let has_cats = !q.category_ids.is_empty();
    let has_ents = !q.entity_ids.is_empty();
    let mut rows = sqlx::query_as::<_, BudgetMatchedTransactionRecord>(
        "SELECT 'CashTransaction' AS transactable_type, ct.id AS transactable_id, \
                NULL::bigint AS line_item_id, ct.description, NULL::text AS line_item_description, \
                ct.comment, i.date, \
                i.number AS installment_number, ct.cash_installments_count AS installments_count, \
                uba.user_bank_account_name AS source_name, COALESCE(i.paid, false) AS paid, \
                i.price::bigint AS amount_cents \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         LEFT JOIN user_bank_accounts uba ON uba.id = ct.user_bank_account_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CashTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CashTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CashTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CashTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_all(&mut **tx)
    .await?;

    let card_rows = sqlx::query_as::<_, BudgetMatchedTransactionRecord>(
        "SELECT 'CardTransaction' AS transactable_type, ct.id AS transactable_id, \
                NULL::bigint AS line_item_id, ct.description, NULL::text AS line_item_description, \
                ct.comment, i.date, \
                i.number AS installment_number, ct.card_installments_count AS installments_count, \
                uc.user_card_name AS source_name, COALESCE(i.paid, false) AS paid, \
                i.price::bigint AS amount_cents \
         FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         LEFT JOIN user_cards uc ON uc.id = ct.user_card_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CardTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CardTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'CardTransaction' AND c.transactable_id = ct.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'CardTransaction' AND e.transactable_id = ct.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_all(&mut **tx)
    .await?;

    rows.extend(card_rows);
    Ok(rows)
}

async fn fetch_composite_budget_matches_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    q: &CompositeBudgetMatchQuery<'_>,
) -> Result<Vec<BudgetMatchedTransactionRecord>, DbError> {
    let has_cats = !q.category_ids.is_empty();
    let has_ents = !q.entity_ids.is_empty();
    let mut rows = sqlx::query_as::<_, BudgetMatchedTransactionRecord>(
        "SELECT 'CashTransaction' AS transactable_type, ct.id AS transactable_id, \
                li.id AS line_item_id, ct.description, li.description AS line_item_description, \
                COALESCE(li.comment, ct.comment) AS comment, i.date, \
                i.number AS installment_number, ct.cash_installments_count AS installments_count, \
                uba.user_bank_account_name AS source_name, COALESCE(i.paid, false) AS paid, \
                ROUND(i.price::numeric * li.price::numeric / NULLIF(ct.price, 0))::bigint AS amount_cents \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         JOIN line_items li ON li.transactable_type = 'CashTransaction' AND li.transactable_id = ct.id \
         LEFT JOIN user_bank_accounts uba ON uba.id = ct.user_bank_account_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_all(&mut **tx)
    .await?;

    let card_rows = sqlx::query_as::<_, BudgetMatchedTransactionRecord>(
        "SELECT 'CardTransaction' AS transactable_type, ct.id AS transactable_id, \
                li.id AS line_item_id, ct.description, li.description AS line_item_description, \
                COALESCE(li.comment, ct.comment) AS comment, i.date, \
                i.number AS installment_number, ct.card_installments_count AS installments_count, \
                uc.user_card_name AS source_name, COALESCE(i.paid, false) AS paid, \
                ROUND(i.price::numeric * li.price::numeric / NULLIF(ct.price, 0))::bigint AS amount_cents \
         FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         JOIN line_items li ON li.transactable_type = 'CardTransaction' AND li.transactable_id = ct.id \
         LEFT JOIN user_cards uc ON uc.id = ct.user_card_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3 \
           AND ($4::boolean = false OR i.number = 1) \
           AND ( \
             ($5::boolean = true AND \
              EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6)) AND \
              EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             OR \
             ($5::boolean = false AND ( \
              ($8::boolean = true AND EXISTS(SELECT 1 FROM category_transactions c WHERE c.transactable_type = 'LineItem' AND c.transactable_id = li.id AND c.category_id = ANY($6))) \
              OR \
              ($9::boolean = true AND EXISTS(SELECT 1 FROM entity_transactions e WHERE e.transactable_type = 'LineItem' AND e.transactable_id = li.id AND e.entity_id = ANY($7))) \
             )) \
           )",
    )
    .bind(q.context_id)
    .bind(q.year)
    .bind(q.month)
    .bind(q.first_installment_only)
    .bind(q.require_both)
    .bind(q.category_ids)
    .bind(q.entity_ids)
    .bind(has_cats)
    .bind(has_ents)
    .fetch_all(&mut **tx)
    .await?;

    rows.extend(card_rows);
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_descriptions_and_computes_remaining_values() {
        let cats = vec!["Food".to_owned(), "Drinks".to_owned()];
        let ents = vec!["Market".to_owned()];
        assert_eq!(
            synthesize_budget_description(&cats, &ents, true),
            "[ Food | Drinks ] && ( Market )"
        );
        assert_eq!(
            synthesize_budget_description(&cats, &ents, false),
            "[ Food | Drinks ] || ( Market )"
        );
        assert_eq!(synthesize_budget_description(&cats, &[], false), "[ Food | Drinks ]");

        // Underspent budget: -1000 budget, -400 spent -> value -1000, remaining -600
        assert_eq!(compute_budget_values(-1000, -400), (-1000, -600));
        // Overspent budget: -1000 budget, -1250 spent -> value clamped to -1250, remaining 0
        assert_eq!(compute_budget_values(-1000, -1250), (-1250, 0));
    }
}
