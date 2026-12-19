use std::collections::BTreeMap;

use finance_domain::{
    AuditEventKind, AuditSource, ColourContrastError, MutationSource, TextColourMode,
    assess_contrast, is_subscription_family_parent_name,
};
use serde_json::json;
use sqlx::{FromRow, PgConnection, PgPool};
use thiserror::Error;

use crate::pool::DbError;
use crate::repos::audits::{
    BeginAuditOperationInput, RecordAuditVersionInput, SimpleAuditEntry, begin_audit_operation_tx,
    record_audit_version_tx, record_simple_audit_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;

#[derive(Debug, Clone, FromRow)]
pub struct CategoryFullRow {
    pub id: i64,
    pub user_id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub active: bool,
    pub colour: String,
    pub text_colour_mode: String,
    pub text_colour: Option<String>,
    pub parent_category_id: Option<i64>,
    pub card_transactions_count: i32,
    pub card_transactions_total: i32,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: i32,
}

#[derive(Debug, Clone)]
pub struct CategoryDetail {
    pub id: i64,
    pub user_id: i64,
    pub category_name: String,
    pub built_in: bool,
    pub active: bool,
    pub colour: String,
    pub text_colour_mode: String,
    pub text_colour: Option<String>,
    pub resolved_text_colour: String,
    pub colour_contrast_ratio: f64,
    pub parent_category_id: Option<i64>,
    pub subtree_ids: Vec<i64>,
    pub subcategories_count: usize,
    pub card_transactions_count: i32,
    pub card_transactions_total: i32,
    pub cash_transactions_count: i32,
    pub cash_transactions_total: i32,
    pub rollup_card_transactions_count: i64,
    pub rollup_card_transactions_total: i64,
    pub rollup_cash_transactions_count: i64,
    pub rollup_cash_transactions_total: i64,
}

#[derive(Debug, Clone)]
pub struct CreateCategoryFullInput {
    pub category_name: String,
    pub colour: Option<String>,
    pub text_colour_mode: Option<TextColourMode>,
    pub text_colour: Option<String>,
    pub parent_category_id: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateCategoryInput {
    pub category_name: Option<String>,
    pub colour: Option<String>,
    pub text_colour_mode: Option<TextColourMode>,
    pub text_colour: Option<Option<String>>,
    pub parent_category_id: Option<Option<i64>>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CategoryError {
    #[error("category was not found")]
    NotFound,
    #[error("category name cannot be empty")]
    InvalidName,
    #[error("a category with this name already exists in this scope")]
    DuplicateName,
    #[error("colour must be a valid 3 or 6 digit hex colour")]
    InvalidColour,
    #[error("manual text colour contrast ratio must be at least 4.5:1")]
    InsufficientContrast,
    #[error("manual text colour requires text_colour")]
    ManualTextColourRequired,
    #[error("parent category was not found")]
    ParentNotFound,
    #[error("category cannot be its own parent")]
    CannotBeSelf,
    #[error("cannot nest categories deeper than two levels")]
    CannotBeChildOfChild,
    #[error("cannot become a subcategory while having child categories")]
    CannotHaveParentWhenHasChildren,
    #[error("built-in categories cannot have a parent")]
    BuiltInCannotHaveParent,
    #[error("built-in category cannot act as parent")]
    BuiltInCannotBeParent,
    #[error("cannot keep subcategory active when parent category is inactive")]
    ParentInactive,
    #[error("built-in category is protected")]
    BuiltInProtected,
    #[error("cannot delete category that still has subcategories")]
    HasChildren,
    #[error("category cannot be deleted while it has transactions, budgets, or subscriptions")]
    HasTransactions,
}

const CAT_SELECT: &str = "SELECT id, user_id, category_name, built_in, active, colour, \
    text_colour_mode, text_colour, parent_category_id, card_transactions_count, \
    card_transactions_total, cash_transactions_count, cash_transactions_total FROM categories ";

fn map_contrast_err(err: ColourContrastError) -> CategoryError {
    match err {
        ColourContrastError::InvalidHex => CategoryError::InvalidColour,
        ColourContrastError::ManualTextColourRequired => CategoryError::ManualTextColourRequired,
        ColourContrastError::InsufficientContrast => CategoryError::InsufficientContrast,
    }
}

fn enrich_categories(rows: &[CategoryFullRow]) -> Vec<CategoryDetail> {
    let mut children_map: BTreeMap<i64, Vec<&CategoryFullRow>> = BTreeMap::new();
    for r in rows {
        if let Some(pid) = r.parent_category_id {
            children_map.entry(pid).or_default().push(r);
        }
    }

    rows.iter()
        .map(|r| {
            let children = children_map.get(&r.id).map_or(&[][..], Vec::as_slice);
            let mut subtree_ids = vec![r.id];
            subtree_ids.extend(children.iter().map(|c| c.id));

            let rollup_card_count = i64::from(r.card_transactions_count)
                + children
                    .iter()
                    .map(|c| i64::from(c.card_transactions_count))
                    .sum::<i64>();
            let rollup_card_total = i64::from(r.card_transactions_total)
                + children
                    .iter()
                    .map(|c| i64::from(c.card_transactions_total))
                    .sum::<i64>();
            let rollup_cash_count = i64::from(r.cash_transactions_count)
                + children
                    .iter()
                    .map(|c| i64::from(c.cash_transactions_count))
                    .sum::<i64>();
            let rollup_cash_total = i64::from(r.cash_transactions_total)
                + children
                    .iter()
                    .map(|c| i64::from(c.cash_transactions_total))
                    .sum::<i64>();

            let mode = TextColourMode::parse(&r.text_colour_mode).unwrap_or(TextColourMode::Automatic);
            let assessment = assess_contrast(&r.colour, mode, r.text_colour.as_deref()).ok();
            let resolved_text_colour = assessment
                .as_ref()
                .map_or_else(|| "#000000".to_owned(), |a| a.foreground.clone());
            let colour_contrast_ratio = assessment.map_or(21.0, |a| a.ratio);

            CategoryDetail {
                id: r.id,
                user_id: r.user_id,
                category_name: r.category_name.clone(),
                built_in: r.built_in,
                active: r.active,
                colour: r.colour.clone(),
                text_colour_mode: r.text_colour_mode.clone(),
                text_colour: r.text_colour.clone(),
                resolved_text_colour,
                colour_contrast_ratio,
                parent_category_id: r.parent_category_id,
                subtree_ids,
                subcategories_count: children.len(),
                card_transactions_count: r.card_transactions_count,
                card_transactions_total: r.card_transactions_total,
                cash_transactions_count: r.cash_transactions_count,
                cash_transactions_total: r.cash_transactions_total,
                rollup_card_transactions_count: rollup_card_count,
                rollup_card_transactions_total: rollup_card_total,
                rollup_cash_transactions_count: rollup_cash_count,
                rollup_cash_transactions_total: rollup_cash_total,
            }
        })
        .collect()
}

pub async fn list_categories_detailed(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<CategoryDetail>, DbError> {
    let sql = format!("{CAT_SELECT} WHERE user_id = $1 ORDER BY category_name ASC, id ASC");
    let rows = sqlx::query_as::<_, CategoryFullRow>(&sql)
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(enrich_categories(&rows))
}

pub async fn find_category_detailed(
    pool: &PgPool,
    user_id: i64,
    category_id: i64,
) -> Result<Option<CategoryDetail>, DbError> {
    let all = list_categories_detailed(pool, user_id).await?;
    Ok(all.into_iter().find(|c| c.id == category_id))
}

pub async fn create_category_detailed(
    pool: &PgPool,
    user_id: i64,
    input: CreateCategoryFullInput,
) -> Result<Result<CategoryDetail, CategoryError>, DbError> {
    let trimmed = input.category_name.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        return Ok(Err(CategoryError::InvalidName));
    }
    let raw_colour = input.colour.as_deref().unwrap_or("#f1f5f9");
    let mode = input.text_colour_mode.unwrap_or(TextColourMode::Automatic);
    let assessment = match assess_contrast(raw_colour, mode, input.text_colour.as_deref()) {
        Ok(a) => a,
        Err(e) => return Ok(Err(map_contrast_err(e))),
    };
    let stored_text_colour = match mode {
        TextColourMode::Automatic => None,
        TextColourMode::Manual => Some(assessment.foreground.clone()),
    };

    let mut tx = pool.begin().await?;
    if let Some(pid) = input.parent_category_id
        && let Err(e) = validate_parent_target_tx(&mut tx, user_id, None, pid, true, false).await?
    {
        return Ok(Err(e));
    }

    let inserted = sqlx::query_scalar::<_, i64>(
        "INSERT INTO categories \
            (user_id, category_name, built_in, active, colour, text_colour_mode, text_colour, \
             parent_category_id, created_at, updated_at) \
         VALUES ($1, $2, false, true, $3, $4, $5, $6, NOW(), NOW()) RETURNING id",
    )
    .bind(user_id)
    .bind(trimmed)
    .bind(&assessment.background)
    .bind(mode.as_str())
    .bind(&stored_text_colour)
    .bind(input.parent_category_id)
    .fetch_one(&mut *tx)
    .await;

    let new_id = match inserted {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(CategoryError::DuplicateName));
        }
        Err(e) => return Err(DbError::Sqlx(e)),
    };

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: None,
            action: "create_category",
            item_type: "Category",
            item_id: new_id,
            event: AuditEventKind::Create,
            object: None,
            object_changes: Some(json!({
                "id": new_id,
                "category_name": trimmed,
                "colour": assessment.background,
                "parent_category_id": input.parent_category_id,
            })),
        },
    )
    .await?;

    tx.commit().await?;
    let created = find_category_detailed(pool, user_id, new_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "created category not found",
        })?;
    Ok(Ok(created))
}

#[allow(clippy::too_many_lines)]
pub async fn update_category(
    pool: &PgPool,
    user_id: i64,
    category_id: i64,
    input: UpdateCategoryInput,
) -> Result<Result<CategoryDetail, CategoryError>, DbError> {
    let mut tx = pool.begin().await?;
    let sql = format!("{CAT_SELECT} WHERE id = $1 AND user_id = $2 FOR UPDATE");
    let Some(existing) = sqlx::query_as::<_, CategoryFullRow>(&sql)
        .bind(category_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(Err(CategoryError::NotFound));
    };

    if existing.built_in && (input.active == Some(false) || input.parent_category_id.is_some()) {
        return Ok(Err(CategoryError::BuiltInProtected));
    }

    let next_name = match input.category_name {
        Some(ref raw) => {
            let t = raw.trim();
            if t.is_empty() || t.len() > 255 {
                return Ok(Err(CategoryError::InvalidName));
            }
            t.to_owned()
        }
        None => existing.category_name.clone(),
    };
    let next_active = input.active.unwrap_or(existing.active);
    let next_parent = match input.parent_category_id {
        Some(opt) => opt,
        None => existing.parent_category_id,
    };

    if let Some(pid) = next_parent
        && let Err(e) = validate_parent_target_tx(
            &mut tx,
            user_id,
            Some(category_id),
            pid,
            next_active,
            existing.built_in,
        )
        .await?
    {
        return Ok(Err(e));
    }

    let next_mode = input.text_colour_mode.unwrap_or_else(|| {
        TextColourMode::parse(&existing.text_colour_mode).unwrap_or(TextColourMode::Automatic)
    });
    let next_text_colour = match input.text_colour {
        Some(opt) => opt,
        None => existing.text_colour.clone(),
    };
    let bg = input.colour.as_deref().unwrap_or(&existing.colour);
    let assessment = match assess_contrast(bg, next_mode, next_text_colour.as_deref()) {
        Ok(a) => a,
        Err(e) => return Ok(Err(map_contrast_err(e))),
    };
    let stored_fg = match next_mode {
        TextColourMode::Automatic => None,
        TextColourMode::Manual => Some(assessment.foreground.clone()),
    };

    let updated = sqlx::query(
        "UPDATE categories \
         SET category_name = $1, colour = $2, text_colour_mode = $3, text_colour = $4, \
             parent_category_id = $5, active = $6, updated_at = NOW() \
         WHERE id = $7 AND user_id = $8",
    )
    .bind(&next_name)
    .bind(&assessment.background)
    .bind(next_mode.as_str())
    .bind(&stored_fg)
    .bind(next_parent)
    .bind(next_active)
    .bind(category_id)
    .bind(user_id)
    .execute(&mut *tx)
    .await;

    if let Err(sqlx::Error::Database(ref db_err)) = updated
        && db_err.is_unique_violation()
    {
        return Ok(Err(CategoryError::DuplicateName));
    } else if let Err(e) = updated {
        return Err(DbError::Sqlx(e));
    }

    if existing.active && !next_active {
        sqlx::query("UPDATE categories SET active = false, updated_at = NOW() WHERE parent_category_id = $1")
            .bind(category_id)
            .execute(&mut *tx)
            .await?;
    }

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id,
            context_id: None,
            action: "update_category",
            item_type: "Category",
            item_id: category_id,
            event: AuditEventKind::Update,
            object: Some(json!({
                "id": category_id,
                "category_name": existing.category_name,
                "colour": existing.colour,
                "text_colour_mode": existing.text_colour_mode,
                "text_colour": existing.text_colour,
                "parent_category_id": existing.parent_category_id,
                "active": existing.active,
            })),
            object_changes: Some(json!({
                "category_name": [existing.category_name, next_name],
                "colour": [existing.colour, assessment.background],
                "parent_category_id": [existing.parent_category_id, next_parent],
                "active": [existing.active, next_active],
            })),
        },
    )
    .await?;

    tx.commit().await?;
    let detail = find_category_detailed(pool, user_id, category_id)
        .await?
        .ok_or(DbError::InvalidPoolSetting {
            detail: "updated category not found",
        })?;
    Ok(Ok(detail))
}

pub async fn delete_category(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    category_id: i64,
) -> Result<Result<(), CategoryError>, DbError> {
    let mut tx = pool.begin().await?;
    let sql = format!("{CAT_SELECT} WHERE id = $1 AND user_id = $2 FOR UPDATE");
    let Some(existing) = sqlx::query_as::<_, CategoryFullRow>(&sql)
        .bind(category_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(Err(CategoryError::NotFound));
    };

    if existing.built_in {
        return Ok(Err(CategoryError::BuiltInProtected));
    }

    let has_children: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM categories WHERE parent_category_id = $1)",
    )
    .bind(category_id)
    .fetch_one(&mut *tx)
    .await?;
    if has_children {
        return Ok(Err(CategoryError::HasChildren));
    }

    let in_use: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM category_transactions WHERE category_id = $1) \
             OR EXISTS(SELECT 1 FROM budget_categories WHERE category_id = $1) \
             OR EXISTS(SELECT 1 FROM finance_subscriptions WHERE main_category_id = $1)",
    )
    .bind(category_id)
    .fetch_one(&mut *tx)
    .await?;
    if in_use {
        return Ok(Err(CategoryError::HasTransactions));
    }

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
            metadata: json!({ "action": "delete_category", "category_id": category_id }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    record_audit_version_tx(
        &mut tx,
        RecordAuditVersionInput {
            item_type: "Category".to_owned(),
            item_subtype: None,
            item_id: category_id,
            event: AuditEventKind::Destroy,
            whodunnit: Some(user_id.to_string()),
            object: Some(json!({
                "id": existing.id,
                "category_name": existing.category_name,
                "parent_category_id": existing.parent_category_id,
            })),
            object_changes: None,
            operation_id: op.id,
            owner_id: user_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Api,
            metadata: json!({}),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    sqlx::query("DELETE FROM category_transactions WHERE category_id = $1")
        .bind(category_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM budget_categories WHERE category_id = $1")
        .bind(category_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM categories WHERE id = $1 AND user_id = $2")
        .bind(category_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

async fn validate_parent_target_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    self_id: Option<i64>,
    parent_id: i64,
    child_active: bool,
    child_built_in: bool,
) -> Result<Result<(), CategoryError>, DbError> {
    if child_built_in {
        return Ok(Err(CategoryError::BuiltInCannotHaveParent));
    }
    if self_id == Some(parent_id) {
        return Ok(Err(CategoryError::CannotBeSelf));
    }
    if let Some(sid) = self_id {
        let has_children: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM categories WHERE parent_category_id = $1)",
        )
        .bind(sid)
        .fetch_one(&mut **tx)
        .await?;
        if has_children {
            return Ok(Err(CategoryError::CannotHaveParentWhenHasChildren));
        }
    }

    let sql = format!("{CAT_SELECT} WHERE id = $1 AND user_id = $2 LIMIT 1");
    let Some(parent) = sqlx::query_as::<_, CategoryFullRow>(&sql)
        .bind(parent_id)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(Err(CategoryError::ParentNotFound));
    };

    if parent.parent_category_id.is_some() {
        return Ok(Err(CategoryError::CannotBeChildOfChild));
    }
    if parent.built_in && !is_subscription_family_parent_name(&parent.category_name) {
        return Ok(Err(CategoryError::BuiltInCannotBeParent));
    }
    if child_active && !parent.active {
        return Ok(Err(CategoryError::ParentInactive));
    }
    Ok(Ok(()))
}

pub async fn subtree_ids_for(pool: &PgPool, user_id: i64, ids: &[i64]) -> Result<Vec<i64>, DbError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = pool.acquire().await?;
    subtree_ids_for_conn(&mut conn, user_id, ids).await
}

pub(crate) async fn subtree_ids_for_conn(
    conn: &mut PgConnection,
    user_id: i64,
    ids: &[i64],
) -> Result<Vec<i64>, DbError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_scalar(
        "SELECT id FROM categories WHERE user_id = $1 AND (id = ANY($2) OR parent_category_id = ANY($2)) ORDER BY id ASC",
    )
    .bind(user_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(DbError::from)
}
