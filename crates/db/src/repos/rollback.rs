use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};
use finance_domain::{
    AuditEventKind, AuditSource, MutationSource, RollbackAction, RollbackExecuteStatus,
    RollbackPreviewState,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{
    AuditOperationRecord, AuditVersionRecord, BeginAuditOperationInput, RecordAuditVersionInput,
    begin_audit_operation_tx, item_type_to_table, quote_table, record_audit_version_tx,
};
use crate::repos::cash_transactions::recalculate_context_balances_tx;
use crate::repos::piggy_banks::sync_return_projection_tx;

#[derive(Debug, Clone)]
pub struct RollbackPreviewRow {
    pub key: String,
    pub record_type: String,
    pub item_id: i64,
    pub action: RollbackAction,
    pub before_state: Option<Value>,
    pub live_state: Option<Value>,
    pub conflicts: Vec<String>,
    pub prohibitions: Vec<String>,
    pub support_issues: Vec<String>,
    pub max_version_id: i64,
}

#[derive(Debug, Clone)]
pub struct RollbackPreview {
    pub operation_id: Uuid,
    pub state: RollbackPreviewState,
    pub global_issues: Vec<String>,
    pub rows: Vec<RollbackPreviewRow>,
    pub preview_digest: String,
}

#[derive(Debug, Clone)]
pub struct RollbackExecuteOutcome {
    pub status: RollbackExecuteStatus,
    pub reason_code: Option<String>,
    pub operation_id: Uuid,
    pub rollback_operation_id: Option<Uuid>,
    pub preview_digest: String,
}

#[derive(Debug, Clone, FromRow)]
struct LiveCashRow {
    id: i64,
    description: String,
    price: i32,
    paid: Option<bool>,
    cash_transaction_type: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
struct LivePiggyBankRow {
    id: i64,
    return_cash_transaction_id: Option<i64>,
    return_price: i32,
    iof_exempt_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, FromRow)]
struct LiveEntityTxRow {
    id: i64,
    entity_id: i64,
    price: i32,
    status: String,
}

#[derive(Debug, Clone, FromRow)]
struct LiveInvestmentRow {
    id: i64,
    price: i32,
    piggy_bank_return_cash_transaction_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
struct LiveCardTxRow {
    id: i64,
    description: String,
    price: i32,
    paid: Option<bool>,
    user_card_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct LiveCategoryRow {
    id: i64,
    category_name: String,
    colour: Option<String>,
    active: bool,
    parent_category_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
struct LiveEntityRow {
    id: i64,
    entity_name: String,
    active: bool,
    avatar_name: String,
}

#[derive(Debug, Clone, FromRow)]
struct LiveBankAccountRow {
    id: i64,
    user_bank_account_name: String,
    active: bool,
}

#[derive(Debug, Clone, FromRow)]
struct LiveUserCardRow {
    id: i64,
    user_card_name: String,
    active: bool,
}

pub async fn preview_operation_rollback(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    operation_id: Uuid,
) -> Result<Option<RollbackPreview>, DbError> {
    let mut conn = pool.acquire().await?;
    let Some(op) = fetch_owned_operation(&mut conn, operation_id, actor_id, context_id).await? else {
        return Ok(None);
    };
    let preview = build_preview_with_conn(&mut conn, &op, actor_id).await?;
    Ok(Some(preview))
}

pub async fn execute_operation_rollback(
    pool: &PgPool,
    actor_id: i64,
    context_id: i64,
    operation_id: Uuid,
    expected_digest: &str,
) -> Result<Option<RollbackExecuteOutcome>, DbError> {
    if let Some(existing_rb_id) =
        find_existing_rollback_op(pool, operation_id, actor_id, expected_digest).await?
    {
        return Ok(Some(RollbackExecuteOutcome {
            status: RollbackExecuteStatus::Duplicate,
            reason_code: None,
            operation_id,
            rollback_operation_id: Some(existing_rb_id),
            preview_digest: expected_digest.to_owned(),
        }));
    }

    let mut tx = pool.begin().await?;
    let Some(op) = sqlx::query_as::<_, AuditOperationRecord>(
        "SELECT id, actor_id, context_id, request_id, source, result, parent_operation_id, \
                rollback_of_operation_id, selected_version_id, metadata, created_at \
         FROM audit_operations WHERE id = $1 AND actor_id = $2 AND (context_id = $3 OR context_id IS NULL) FOR UPDATE",
    )
    .bind(operation_id)
    .bind(actor_id)
    .bind(context_id)
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };

    if let Some(existing_rb_id) =
        find_existing_rollback_op_conn(&mut tx, operation_id, actor_id, expected_digest).await?
    {
        return Ok(Some(RollbackExecuteOutcome {
            status: RollbackExecuteStatus::Duplicate,
            reason_code: None,
            operation_id,
            rollback_operation_id: Some(existing_rb_id),
            preview_digest: expected_digest.to_owned(),
        }));
    }

    let preview = build_preview_with_conn(&mut tx, &op, actor_id).await?;
    if expected_digest.is_empty() || expected_digest != preview.preview_digest {
        return Ok(Some(RollbackExecuteOutcome {
            status: RollbackExecuteStatus::Rejected,
            reason_code: Some("stale_preview".to_owned()),
            operation_id,
            rollback_operation_id: None,
            preview_digest: preview.preview_digest,
        }));
    }

    if preview.state != RollbackPreviewState::Previewable {
        return Ok(Some(RollbackExecuteOutcome {
            status: RollbackExecuteStatus::Rejected,
            reason_code: Some("preview_not_applyable".to_owned()),
            operation_id,
            rollback_operation_id: None,
            preview_digest: preview.preview_digest,
        }));
    }

    let rb_op = begin_audit_operation_tx(
        &mut tx,
        BeginAuditOperationInput {
            actor_id: Some(actor_id),
            context_id: Some(context_id),
            request_id: None,
            source: AuditSource::Rollback,
            parent_operation_id: None,
            rollback_of_operation_id: Some(op.id),
            selected_version_id: None,
            metadata: json!({
                "preview_digest": preview.preview_digest,
                "target_operation_id": op.id.to_string(),
            }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit metadata overflow",
    })?;

    if let Err(reason) = apply_compensation_plan_tx(&mut tx, &preview, actor_id, context_id, rb_op.id).await? {
        return Ok(Some(RollbackExecuteOutcome {
            status: RollbackExecuteStatus::Rejected,
            reason_code: Some(reason),
            operation_id,
            rollback_operation_id: None,
            preview_digest: preview.preview_digest,
        }));
    }

    recalculate_context_balances_tx(&mut tx, context_id).await?;
    tx.commit().await?;

    Ok(Some(RollbackExecuteOutcome {
        status: RollbackExecuteStatus::Applied,
        reason_code: None,
        operation_id,
        rollback_operation_id: Some(rb_op.id),
        preview_digest: preview.preview_digest,
    }))
}

fn destroy_order(record_type: &str) -> u8 {
    match record_type {
        "Exchange" => 0,
        "EntityTransaction" => 1,
        "CategoryTransaction" => 2,
        "LineItem" => 3,
        "Installment" | "CardInstallment" | "CashInstallment" => 4,
        "BudgetCategory" | "BudgetEntity" => 5,
        "Reference" => 6,
        "Investment" => 7,
        "PiggyBank" => 8,
        "CardTransaction" => 9,
        "CashTransaction" => 10,
        "Budget" => 11,
        "UserCard" => 12,
        "UserBankAccount" => 13,
        "Entity" => 14,
        "Category" => 15,
        _ => 16,
    }
}

fn recreate_order(record_type: &str) -> u8 {
    match record_type {
        "Category" => 0,
        "Entity" => 1,
        "UserBankAccount" => 2,
        "UserCard" => 3,
        "Reference" => 4,
        "Budget" => 5,
        "CashTransaction" => 6,
        "CardTransaction" => 7,
        "PiggyBank" => 8,
        "Investment" => 9,
        "LineItem" => 10,
        "Installment" | "CardInstallment" | "CashInstallment" => 11,
        "CategoryTransaction" => 12,
        "EntityTransaction" => 13,
        "Exchange" => 14,
        "BudgetCategory" | "BudgetEntity" => 15,
        _ => 16,
    }
}

fn is_skipped_column(table: &str, col: &str) -> bool {
    table == "installments" && matches!(col, "date_year" | "date_month")
}

async fn recreate_row_from_json_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    table: &str,
    snapshot: &Value,
) -> Result<(), DbError> {
    let mut cleaned = snapshot.clone();
    if table == "installments"
        && let Some(obj) = cleaned.as_object_mut()
        && let Some(cid) = obj.get("cash_transaction_id").and_then(Value::as_i64)
    {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE id = $1)")
                .bind(cid)
                .fetch_one(&mut **tx)
                .await?;
        if !exists {
            obj.insert("cash_transaction_id".to_owned(), Value::Null);
        }
    }

    let Some(obj) = cleaned.as_object() else {
        return Ok(());
    };
    let cols: Vec<String> = obj
        .keys()
        .filter(|k| {
            !is_skipped_column(table, k)
                && k.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .map(|k| format!("\"{k}\""))
        .collect();
    if cols.is_empty() {
        return Ok(());
    }

    let qt = quote_table(table);
    let col_list = cols.join(", ");
    let insert_sql = format!(
        "INSERT INTO {qt} ({col_list}) SELECT {col_list} FROM jsonb_populate_record(NULL::{qt}, $1::jsonb) ON CONFLICT (id) DO NOTHING"
    );
    sqlx::query(&insert_sql)
        .bind(&cleaned)
        .execute(&mut **tx)
        .await?;

    if let Some(recreated_id) = cleaned.get("id").and_then(Value::as_i64)
        && recreated_id > 0
    {
        let seq_sql = format!(
            "SELECT CASE \
                 WHEN seq IS NOT NULL AND $1 > COALESCE(pg_sequence_last_value(seq::regclass), 0) \
                 THEN setval(seq, $1, true) \
                 ELSE NULL \
             END \
             FROM (SELECT pg_get_serial_sequence('{qt}', 'id') AS seq) s"
        );
        let _ = sqlx::query(&seq_sql)
            .bind(recreated_id)
            .execute(&mut **tx)
            .await;
    }
    Ok(())
}

async fn restore_row_from_json_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    table: &str,
    id: i64,
    snapshot: &Value,
) -> Result<(), DbError> {
    let mut cleaned = snapshot.clone();
    if table == "installments"
        && let Some(obj) = cleaned.as_object_mut()
        && let Some(cid) = obj.get("cash_transaction_id").and_then(Value::as_i64)
    {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE id = $1)")
                .bind(cid)
                .fetch_one(&mut **tx)
                .await?;
        if !exists {
            obj.insert("cash_transaction_id".to_owned(), Value::Null);
        }
    }

    let Some(obj) = cleaned.as_object() else {
        return Ok(());
    };
    let cols: Vec<String> = obj
        .keys()
        .filter(|k| {
            *k != "id"
                && *k != "updated_at"
                && !is_skipped_column(table, k)
                && k.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .map(|k| format!("\"{k}\""))
        .collect();
    if cols.is_empty() {
        return Ok(());
    }

    let qt = quote_table(table);
    let col_list = cols.join(", ");
    let sql = if cols.len() == 1 {
        format!(
            "UPDATE {qt} AS t SET {col_list} = (SELECT {col_list} FROM jsonb_populate_record(NULL::{qt}, $1::jsonb)), updated_at = NOW() WHERE t.id = $2"
        )
    } else {
        format!(
            "UPDATE {qt} AS t SET ({col_list}) = (SELECT {col_list} FROM jsonb_populate_record(NULL::{qt}, $1::jsonb)), updated_at = NOW() WHERE t.id = $2"
        )
    };
    sqlx::query(&sql)
        .bind(&cleaned)
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn is_full_snapshot(val: Option<&Value>) -> bool {
    val.and_then(Value::as_object)
        .is_some_and(|obj| obj.contains_key("created_at") && obj.contains_key("id"))
}

fn collect_side_effect_ids(
    row: &RollbackPreviewRow,
    touched_card_ids: &mut BTreeSet<i64>,
    touched_cash_ids: &mut BTreeSet<i64>,
) {
    for snap in [row.before_state.as_ref(), row.live_state.as_ref()]
        .into_iter()
        .flatten()
    {
        if let Some(uc_id) = snap.get("user_card_id").and_then(Value::as_i64) {
            touched_card_ids.insert(uc_id);
        }
        if let Some(cid) = snap.get("cash_transaction_id").and_then(Value::as_i64) {
            touched_cash_ids.insert(cid);
        }
    }
}

async fn apply_compensation_plan_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    preview: &RollbackPreview,
    actor_id: i64,
    context_id: i64,
    rb_op_id: Uuid,
) -> Result<Result<(), String>, DbError> {
    let mut rows = preview.rows.clone();
    rows.sort_by_key(|r| match r.action {
        RollbackAction::Destroy => (0_u8, destroy_order(&r.record_type), r.item_id),
        RollbackAction::Recreate => (1_u8, recreate_order(&r.record_type), r.item_id),
        RollbackAction::Update => (2_u8, recreate_order(&r.record_type), r.item_id),
        RollbackAction::None => (3_u8, 0, r.item_id),
    });

    let mut touched_card_ids = BTreeSet::new();
    let mut touched_cash_ids = BTreeSet::new();

    for row in &rows {
        if row.action == RollbackAction::None {
            continue;
        }
        collect_side_effect_ids(row, &mut touched_card_ids, &mut touched_cash_ids);
        if let Err(code) = compensate_row_tx(tx, row, actor_id, context_id, rb_op_id).await? {
            return Ok(Err(code));
        }
    }

    for cash_id in touched_cash_ids {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE id = $1)")
                .bind(cash_id)
                .fetch_one(&mut **tx)
                .await?;
        if exists {
            let _ = sync_return_projection_tx(tx, cash_id, rb_op_id, actor_id, context_id).await?;
        }
    }
    for uc_id in touched_card_ids {
        sqlx::query(
            "UPDATE user_cards SET \
                card_transactions_count = (SELECT COUNT(*)::integer FROM card_transactions WHERE user_card_id = $1), \
                card_transactions_total = COALESCE((SELECT SUM(price)::integer FROM card_transactions WHERE user_card_id = $1), 0), \
                updated_at = NOW() \
             WHERE id = $1",
        )
        .bind(uc_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(Ok(()))
}

#[allow(clippy::too_many_lines)]
async fn compensate_row_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &RollbackPreviewRow,
    actor_id: i64,
    context_id: i64,
    rb_op_id: Uuid,
) -> Result<Result<(), String>, DbError> {
    match (row.record_type.as_str(), row.action) {
        ("Investment", RollbackAction::Destroy) => {
            let ret_id: Option<i64> = sqlx::query_scalar(
                "DELETE FROM investments WHERE id = $1 AND user_id = $2 RETURNING piggy_bank_return_cash_transaction_id",
            )
            .bind(row.item_id)
            .bind(actor_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();
            if let Some(rid) = ret_id {
                let _ = sync_return_projection_tx(tx, rid, rb_op_id, actor_id, context_id).await?;
            }
        }
        ("PiggyBank", RollbackAction::Destroy) => {
            let ret_id: Option<i64> = sqlx::query_scalar(
                "DELETE FROM piggy_banks WHERE id = $1 RETURNING return_cash_transaction_id",
            )
            .bind(row.item_id)
            .fetch_optional(&mut **tx)
            .await?
            .flatten();
            if let Some(rid) = ret_id {
                cleanup_return_after_pb_rollback_tx(tx, rid, rb_op_id, actor_id, context_id).await?;
            }
        }
        ("PiggyBank", RollbackAction::Update) => {
            if let Some(before) = &row.before_state {
                restore_piggy_bank_tx(tx, row.item_id, before, rb_op_id, actor_id, context_id).await?;
            }
        }
        ("EntityTransaction", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM exchanges WHERE entity_transaction_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM entity_transactions WHERE id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
        }
        ("CashTransaction", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM installments WHERE cash_transaction_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query(
                "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
            )
            .bind(row.item_id)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM cash_transactions WHERE id = $1 AND user_id = $2")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        ("CashTransaction", RollbackAction::Update) => {
            if let Some(before) = &row.before_state {
                if is_full_snapshot(Some(before)) {
                    restore_row_from_json_tx(tx, "cash_transactions", row.item_id, before).await?;
                } else {
                    restore_cash_tx(tx, row.item_id, before, actor_id).await?;
                }
            }
        }
        ("CardTransaction", RollbackAction::Destroy) => {
            let user_card_id: Option<i64> = sqlx::query_scalar(
                "SELECT user_card_id FROM card_transactions WHERE id = $1 AND user_id = $2",
            )
            .bind(row.item_id)
            .bind(actor_id)
            .fetch_optional(&mut **tx)
            .await?;

            let touched_cash_ids: Vec<i64> = sqlx::query_scalar(
                "SELECT DISTINCT cash_transaction_id FROM installments \
                 WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1 \
                   AND cash_transaction_id IS NOT NULL",
            )
            .bind(row.item_id)
            .fetch_all(&mut **tx)
            .await?;

            let line_item_ids: Vec<i64> = sqlx::query_scalar(
                "SELECT id FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1",
            )
            .bind(row.item_id)
            .fetch_all(&mut **tx)
            .await?;

            for li_id in line_item_ids {
                sqlx::query(
                    "DELETE FROM exchanges WHERE entity_transaction_id IN \
                     (SELECT id FROM entity_transactions WHERE transactable_type = 'LineItem' AND transactable_id = $1)",
                )
                .bind(li_id)
                .execute(&mut **tx)
                .await?;
                sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'LineItem' AND transactable_id = $1")
                    .bind(li_id)
                    .execute(&mut **tx)
                    .await?;
                sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'LineItem' AND transactable_id = $1")
                    .bind(li_id)
                    .execute(&mut **tx)
                    .await?;
            }
            sqlx::query("DELETE FROM line_items WHERE transactable_type = 'CardTransaction' AND transactable_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query(
                "DELETE FROM exchanges WHERE entity_transaction_id IN \
                 (SELECT id FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1)",
            )
            .bind(row.item_id)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM entity_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM category_transactions WHERE transactable_type = 'CardTransaction' AND transactable_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM installments WHERE installment_type = 'CardInstallment' AND card_transaction_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM card_transactions WHERE id = $1 AND user_id = $2")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;

            for cash_id in touched_cash_ids {
                let _ = sync_return_projection_tx(tx, cash_id, rb_op_id, actor_id, context_id).await?;
            }
            if let Some(uc_id) = user_card_id {
                sqlx::query(
                    "UPDATE user_cards SET \
                        card_transactions_count = (SELECT COUNT(*)::integer FROM card_transactions WHERE user_card_id = $1), \
                        card_transactions_total = COALESCE((SELECT SUM(price)::integer FROM card_transactions WHERE user_card_id = $1), 0), \
                        updated_at = NOW() \
                     WHERE id = $1",
                )
                .bind(uc_id)
                .execute(&mut **tx)
                .await?;
            }
            crate::repos::cash_transactions::recalculate_context_balances_tx(tx, context_id).await?;
        }
        ("Category", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM categories WHERE id = $1 AND user_id = $2 AND built_in = false")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        ("Category", RollbackAction::Update) => {
            if let Some(before) = &row.before_state {
                if is_full_snapshot(Some(before)) {
                    restore_row_from_json_tx(tx, "categories", row.item_id, before).await?;
                } else {
                    let name = before.get("category_name").and_then(Value::as_str);
                    let colour = before.get("colour").and_then(Value::as_str);
                    let active = before.get("active").and_then(Value::as_bool);
                    let parent_id = before.get("parent_category_id").and_then(Value::as_i64);
                    sqlx::query(
                        "UPDATE categories SET \
                            category_name = COALESCE($1, category_name), \
                            colour = COALESCE($2, colour), \
                            active = COALESCE($3, active), \
                            parent_category_id = $4, \
                            updated_at = NOW() \
                         WHERE id = $5 AND user_id = $6",
                    )
                    .bind(name)
                    .bind(colour)
                    .bind(active)
                    .bind(parent_id)
                    .bind(row.item_id)
                    .bind(actor_id)
                    .execute(&mut **tx)
                    .await?;
                }
            }
        }
        ("Entity", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM entities WHERE id = $1 AND user_id = $2 AND built_in = false")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        ("Entity", RollbackAction::Update) => {
            if let Some(before) = &row.before_state {
                if is_full_snapshot(Some(before)) {
                    restore_row_from_json_tx(tx, "entities", row.item_id, before).await?;
                } else {
                    let name = before.get("entity_name").and_then(Value::as_str);
                    let active = before.get("active").and_then(Value::as_bool);
                    let avatar = before.get("avatar_name").and_then(Value::as_str);
                    sqlx::query(
                        "UPDATE entities SET \
                            entity_name = COALESCE($1, entity_name), \
                            active = COALESCE($2, active), \
                            avatar_name = COALESCE($3, avatar_name), \
                            updated_at = NOW() \
                         WHERE id = $4 AND user_id = $5",
                    )
                    .bind(name)
                    .bind(active)
                    .bind(avatar)
                    .bind(row.item_id)
                    .bind(actor_id)
                    .execute(&mut **tx)
                    .await?;
                }
            }
        }
        ("UserBankAccount", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM user_bank_accounts WHERE id = $1 AND user_id = $2")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        ("UserCard", RollbackAction::Destroy) => {
            sqlx::query(r#"DELETE FROM "references" WHERE user_card_id = $1"#)
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM user_cards WHERE id = $1 AND user_id = $2")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        (
            "Installment"
            | "CardInstallment"
            | "CashInstallment"
            | "CategoryTransaction"
            | "LineItem"
            | "Exchange"
            | "Reference"
            | "BudgetCategory"
            | "BudgetEntity",
            RollbackAction::Destroy,
        ) => {
            let Some(table) = item_type_to_table(&row.record_type) else {
                return Ok(Err("unsupported_compensation".to_owned()));
            };
            let qt = quote_table(table);
            let del_sql = format!("DELETE FROM {qt} WHERE id = $1");
            sqlx::query(&del_sql)
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
        }
        ("Budget", RollbackAction::Destroy) => {
            sqlx::query("DELETE FROM budget_categories WHERE budget_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM budget_entities WHERE budget_id = $1")
                .bind(row.item_id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("DELETE FROM budgets WHERE id = $1 AND user_id = $2")
                .bind(row.item_id)
                .bind(actor_id)
                .execute(&mut **tx)
                .await?;
        }
        (_, RollbackAction::Recreate) => {
            let Some(table) = item_type_to_table(&row.record_type) else {
                return Ok(Err("unsupported_compensation".to_owned()));
            };
            let Some(before) = &row.before_state else {
                return Ok(Err("missing_before_snapshot".to_owned()));
            };
            if !is_full_snapshot(Some(before)) {
                return Ok(Err("missing_before_snapshot".to_owned()));
            }
            recreate_row_from_json_tx(tx, table, before).await?;
        }
        (rt, RollbackAction::Update) if item_type_to_table(rt).is_some() => {
            let Some(table) = item_type_to_table(rt) else {
                return Ok(Err("unsupported_compensation".to_owned()));
            };
            let Some(before) = &row.before_state else {
                return Ok(Err("missing_before_snapshot".to_owned()));
            };
            if is_full_snapshot(Some(before)) {
                restore_row_from_json_tx(tx, table, row.item_id, before).await?;
            } else {
                return Ok(Err("missing_before_snapshot".to_owned()));
            }
        }
        _ => return Ok(Err("unsupported_compensation".to_owned())),
    }

    record_audit_version_tx(
        tx,
        RecordAuditVersionInput {
            item_type: row.record_type.clone(),
            item_subtype: None,
            item_id: row.item_id,
            event: match row.action {
                RollbackAction::Destroy => AuditEventKind::Destroy,
                RollbackAction::Update | RollbackAction::None => AuditEventKind::Update,
                RollbackAction::Recreate => AuditEventKind::Create,
            },
            whodunnit: Some(actor_id.to_string()),
            object: row.live_state.clone(),
            object_changes: None,
            operation_id: rb_op_id,
            owner_id: actor_id,
            context_id: Some(context_id),
            mutation_source: MutationSource::Rollback,
            metadata: json!({ "rollback_action": format!("{:?}", row.action) }),
        },
    )
    .await?
    .map_err(|_| DbError::InvalidPoolSetting {
        detail: "audit snapshot overflow",
    })?;

    Ok(Ok(()))
}

async fn cleanup_return_after_pb_rollback_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    return_id: i64,
    rb_op_id: Uuid,
    actor_id: i64,
    context_id: i64,
) -> Result<(), DbError> {
    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM piggy_banks WHERE return_cash_transaction_id = $1",
    )
    .bind(return_id)
    .fetch_one(&mut **tx)
    .await?;
    if remaining > 0 {
        let _ = sync_return_projection_tx(tx, return_id, rb_op_id, actor_id, context_id).await?;
        return Ok(());
    }
    sqlx::query("DELETE FROM installments WHERE cash_transaction_id = $1")
        .bind(return_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "DELETE FROM category_transactions WHERE transactable_type = 'CashTransaction' AND transactable_id = $1",
    )
    .bind(return_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM cash_transactions WHERE id = $1")
        .bind(return_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn restore_piggy_bank_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pb_id: i64,
    before: &Value,
    rb_op_id: Uuid,
    actor_id: i64,
    context_id: i64,
) -> Result<(), DbError> {
    let return_price = before
        .get("return_price")
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok());
    let iof_exempt = before
        .get("iof_exempt_on")
        .and_then(Value::as_str)
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    if let Some(rp) = return_price {
        sqlx::query(
            "UPDATE piggy_banks SET return_price = $1, iof_exempt_on = COALESCE($2, iof_exempt_on), updated_at = NOW() WHERE id = $3",
        )
        .bind(rp)
        .bind(iof_exempt)
        .bind(pb_id)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(ret_id) = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT return_cash_transaction_id FROM piggy_banks WHERE id = $1 LIMIT 1",
    )
    .bind(pb_id)
    .fetch_optional(&mut **tx)
    .await?
    .flatten()
    {
        let _ = sync_return_projection_tx(tx, ret_id, rb_op_id, actor_id, context_id).await?;
    }
    Ok(())
}

async fn restore_cash_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    cash_id: i64,
    before: &Value,
    actor_id: i64,
) -> Result<(), DbError> {
    if let Some(desc) = before.get("description").and_then(Value::as_str) {
        sqlx::query("UPDATE cash_transactions SET description = $1, updated_at = NOW() WHERE id = $2 AND user_id = $3")
            .bind(desc)
            .bind(cash_id)
            .bind(actor_id)
            .execute(&mut **tx)
            .await?;
    }
    if let Some(price) = before
        .get("price")
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok())
    {
        sqlx::query(
            "UPDATE cash_transactions SET price = $1, starting_price = $1, updated_at = NOW() WHERE id = $2 AND user_id = $3",
        )
        .bind(price)
        .bind(cash_id)
        .bind(actor_id)
        .execute(&mut **tx)
        .await?;
    }
    if let Some(date_str) = before.get("date").and_then(Value::as_str)
        && let Ok(nd) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
    {
        let ts = nd.and_hms_opt(12, 0, 0).unwrap_or_default();
        sqlx::query(
            "UPDATE cash_transactions SET date = $1, month = $2, year = $3, updated_at = NOW() WHERE id = $4 AND user_id = $5",
        )
        .bind(ts)
        .bind(i32::try_from(nd.month()).unwrap_or(1))
        .bind(nd.year())
        .bind(cash_id)
        .bind(actor_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn build_preview_with_conn(
    conn: &mut PgConnection,
    op: &AuditOperationRecord,
    actor_id: i64,
) -> Result<RollbackPreview, DbError> {
    let versions = sqlx::query_as::<_, AuditVersionRecord>(
        "SELECT id, item_type, item_subtype, item_id, event, whodunnit, object, \
                object_changes, operation_id, owner_id, context_id, mutation_source, metadata, created_at \
         FROM audit_versions WHERE operation_id = $1 AND owner_id = $2 ORDER BY id ASC",
    )
    .bind(op.id)
    .bind(actor_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut grouped: BTreeMap<(String, i64), Vec<AuditVersionRecord>> = BTreeMap::new();
    for v in versions {
        if matches!(
            v.mutation_source.as_str(),
            "piggy_bank_sync" | "projection_sync" | "balance_recalculation"
        ) {
            continue;
        }
        grouped.entry((v.item_type.clone(), v.item_id)).or_default().push(v);
    }

    let mut rows = Vec::with_capacity(grouped.len());
    for ((rt, item_id), group) in grouped {
        // Skip CashTransaction projection updates emitted by sibling syncs if the source entity is already in group
        rows.push(inspect_transition_row(conn, rt, item_id, &group).await?);
    }

    let mut global_issues = Vec::new();
    if rows.is_empty() {
        global_issues.push("operation_has_no_versions".to_owned());
    } else if rows.iter().all(|r| r.action == RollbackAction::None) {
        global_issues.push("operation_has_no_compensation".to_owned());
    }
    if op.result != "committed" {
        global_issues.push("target_not_committed".to_owned());
    }
    if op.source == "rollback" || op.rollback_of_operation_id.is_some() {
        global_issues.push("rollback_target_not_supported".to_owned());
    }

    let state = if !global_issues.is_empty() || rows.iter().any(|r| !r.support_issues.is_empty()) {
        RollbackPreviewState::ReadOnly
    } else if rows.iter().any(|r| !r.prohibitions.is_empty()) {
        RollbackPreviewState::Prohibited
    } else if rows.iter().any(|r| !r.conflicts.is_empty()) {
        RollbackPreviewState::Conflicted
    } else {
        RollbackPreviewState::Previewable
    };

    let digest_input = json!({
        "operation_id": op.id.to_string(),
        "global_issues": global_issues,
        "rows": rows.iter().map(|r| json!({
            "key": r.key,
            "action": r.action,
            "before_state": r.before_state,
            "live_state": r.live_state,
            "conflicts": r.conflicts,
            "prohibitions": r.prohibitions,
            "support_issues": r.support_issues,
        })).collect::<Vec<Value>>(),
    });
    let preview_digest = hex::encode(Sha256::digest(digest_input.to_string().as_bytes()));

    Ok(RollbackPreview {
        operation_id: op.id,
        state,
        global_issues,
        rows,
        preview_digest,
    })
}

async fn inspect_transition_row(
    conn: &mut PgConnection,
    record_type: String,
    item_id: i64,
    group: &[AuditVersionRecord],
) -> Result<RollbackPreviewRow, DbError> {
    let first = &group[0];
    let last = &group[group.len() - 1];
    let max_version_id = last.id;

    let first_create_idx = group.iter().position(|v| v.event == "create");
    let first_destroy_idx = group.iter().position(|v| v.event == "destroy");
    let created_fresh = first_create_idx.is_some_and(|ci| first_destroy_idx.is_none_or(|di| ci < di));

    let action = if created_fresh && last.event == "destroy" {
        RollbackAction::None
    } else if created_fresh {
        RollbackAction::Destroy
    } else if last.event == "destroy" {
        RollbackAction::Recreate
    } else {
        RollbackAction::Update
    };

    let before_state = if created_fresh { None } else { first.object.clone() };
    let mut conflicts = Vec::new();
    let mut prohibitions = Vec::new();
    let mut support_issues = Vec::new();

    if action != RollbackAction::None {
        let has_newer: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM audit_versions WHERE item_id = $1 AND id > $2 AND (item_type = $3 OR item_subtype = $3))",
        )
        .bind(item_id)
        .bind(max_version_id)
        .bind(&record_type)
        .fetch_one(&mut *conn)
        .await?;
        if has_newer {
            conflicts.push("newer_version_exists".to_owned());
        }
    }

    let live_state = load_live_state_and_guards(
        conn,
        &record_type,
        item_id,
        action,
        before_state.as_ref(),
        &mut conflicts,
        &mut prohibitions,
        &mut support_issues,
    )
    .await?;

    Ok(RollbackPreviewRow {
        key: format!("{record_type}:{item_id}"),
        record_type,
        item_id,
        action,
        before_state,
        live_state,
        conflicts,
        prohibitions,
        support_issues,
        max_version_id,
    })
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn load_live_state_and_guards(
    conn: &mut PgConnection,
    record_type: &str,
    item_id: i64,
    action: RollbackAction,
    before_state: Option<&Value>,
    conflicts: &mut Vec<String>,
    prohibitions: &mut Vec<String>,
    support_issues: &mut Vec<String>,
) -> Result<Option<Value>, DbError> {
    match record_type {
        "CashTransaction" => {
            let live = sqlx::query_as::<_, LiveCashRow>(
                "SELECT id, description, price, paid, cash_transaction_type FROM cash_transactions WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            let is_investment_rollup = live
                .as_ref()
                .and_then(|r| r.cash_transaction_type.as_deref())
                == Some("Investment");
            if live.is_some()
                && !is_investment_rollup
                && cash_transaction_has_paid_history_tx_conn(conn, item_id).await?
            {
                prohibitions.push("paid_history_locked".to_owned());
            }
            Ok(live.map(|r| json!({ "id": r.id, "description": r.description, "price": r.price, "paid": r.paid })))
        }
        "PiggyBank" => {
            let live = sqlx::query_as::<_, LivePiggyBankRow>(
                "SELECT id, return_cash_transaction_id, return_price, iof_exempt_on FROM piggy_banks WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if let Some(ref pb) = live
                && let Some(ret_id) = pb.return_cash_transaction_id
                && cash_transaction_has_paid_history_tx_conn(conn, ret_id).await?
            {
                prohibitions.push("paid_history_locked".to_owned());
            }
            Ok(live.map(|r| json!({ "id": r.id, "return_price": r.return_price, "iof_exempt_on": r.iof_exempt_on.map(|d| d.to_string()) })))
        }
        "EntityTransaction" => {
            let live = sqlx::query_as::<_, LiveEntityTxRow>(
                "SELECT id, entity_id, price, status FROM entity_transactions WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            Ok(live.map(|r| json!({ "id": r.id, "entity_id": r.entity_id, "price": r.price, "status": r.status })))
        }
        "Investment" => {
            let live = sqlx::query_as::<_, LiveInvestmentRow>(
                "SELECT id, price, piggy_bank_return_cash_transaction_id FROM investments WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            Ok(live.map(|r| json!({ "id": r.id, "price": r.price, "return_id": r.piggy_bank_return_cash_transaction_id })))
        }
        "CardTransaction" => {
            let live = sqlx::query_as::<_, LiveCardTxRow>(
                "SELECT id, description, price, paid, user_card_id FROM card_transactions WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if action == RollbackAction::Update && !is_full_snapshot(before_state) {
                support_issues.push("missing_before_snapshot".to_owned());
            }
            if live.is_some() && action != RollbackAction::Recreate {
                let has_paid: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM installments WHERE card_transaction_id = $1 AND paid = true)",
                )
                .bind(item_id)
                .fetch_one(&mut *conn)
                .await?;
                if has_paid {
                    prohibitions.push("paid_history_locked".to_owned());
                }
            }
            Ok(live.map(|r| json!({ "id": r.id, "description": r.description, "price": r.price, "paid": r.paid, "user_card_id": r.user_card_id })))
        }
        "Category" => {
            let live = sqlx::query_as::<_, LiveCategoryRow>(
                "SELECT id, category_name, colour, active, parent_category_id FROM categories WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if action == RollbackAction::Destroy && live.is_some() {
                let has_deps: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM category_transactions WHERE category_id = $1) \
                         OR EXISTS(SELECT 1 FROM budget_categories WHERE category_id = $1) \
                         OR EXISTS(SELECT 1 FROM categories WHERE parent_category_id = $1)",
                )
                .bind(item_id)
                .fetch_one(&mut *conn)
                .await?;
                if has_deps {
                    prohibitions.push("category_in_use".to_owned());
                }
            }
            Ok(live.map(|r| json!({ "id": r.id, "category_name": r.category_name, "colour": r.colour, "active": r.active, "parent_category_id": r.parent_category_id })))
        }
        "Entity" => {
            let live = sqlx::query_as::<_, LiveEntityRow>(
                "SELECT id, entity_name, active, avatar_name FROM entities WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if action == RollbackAction::Destroy && live.is_some() {
                let has_deps: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM entity_transactions WHERE entity_id = $1) \
                         OR EXISTS(SELECT 1 FROM budget_entities WHERE entity_id = $1)",
                )
                .bind(item_id)
                .fetch_one(&mut *conn)
                .await?;
                if has_deps {
                    prohibitions.push("entity_in_use".to_owned());
                }
            }
            Ok(live.map(|r| json!({ "id": r.id, "entity_name": r.entity_name, "active": r.active, "avatar_name": r.avatar_name })))
        }
        "UserBankAccount" => {
            let live = sqlx::query_as::<_, LiveBankAccountRow>(
                "SELECT id, user_bank_account_name, active FROM user_bank_accounts WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if action == RollbackAction::Update && !is_full_snapshot(before_state) {
                support_issues.push("missing_before_snapshot".to_owned());
            }
            if action == RollbackAction::Destroy && live.is_some() {
                let in_use: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM cash_transactions WHERE user_bank_account_id = $1) \
                         OR EXISTS(SELECT 1 FROM user_cards WHERE user_bank_account_id = $1)",
                )
                .bind(item_id)
                .fetch_one(&mut *conn)
                .await?;
                if in_use {
                    prohibitions.push("bank_account_in_use".to_owned());
                }
            }
            Ok(live.map(|r| json!({ "id": r.id, "user_bank_account_name": r.user_bank_account_name, "active": r.active })))
        }
        "UserCard" => {
            let live = sqlx::query_as::<_, LiveUserCardRow>(
                "SELECT id, user_card_name, active FROM user_cards WHERE id = $1 LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *conn)
            .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if action == RollbackAction::Update && !is_full_snapshot(before_state) {
                support_issues.push("missing_before_snapshot".to_owned());
            }
            if action == RollbackAction::Destroy && live.is_some() {
                let in_use: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM card_transactions WHERE user_card_id = $1)",
                )
                .bind(item_id)
                .fetch_one(&mut *conn)
                .await?;
                if in_use {
                    prohibitions.push("user_card_in_use".to_owned());
                }
            }
            Ok(live.map(|r| json!({ "id": r.id, "user_card_name": r.user_card_name, "active": r.active })))
        }
        rt if item_type_to_table(rt).is_some() => {
            let table = item_type_to_table(rt).unwrap();
            let qt = quote_table(table);
            let sql = format!("SELECT to_jsonb(t) FROM {qt} t WHERE id = $1 LIMIT 1");
            let live: Option<Value> = sqlx::query_scalar(&sql)
                .bind(item_id)
                .fetch_optional(&mut *conn)
                .await?;
            check_presence_and_snapshot(action, live.is_some(), before_state, conflicts, support_issues);
            if matches!(action, RollbackAction::Update | RollbackAction::Recreate)
                && !is_full_snapshot(before_state)
            {
                support_issues.push("missing_before_snapshot".to_owned());
            }
            Ok(live)
        }
        _ => {
            if action != RollbackAction::None {
                support_issues.push("unsupported_record_type".to_owned());
            }
            Ok(None)
        }
    }
}

fn check_presence_and_snapshot(
    action: RollbackAction,
    exists: bool,
    before_state: Option<&Value>,
    conflicts: &mut Vec<String>,
    support_issues: &mut Vec<String>,
) {
    match action {
        RollbackAction::Destroy | RollbackAction::Update => {
            if !exists {
                conflicts.push("record_missing".to_owned());
            }
            if action == RollbackAction::Update && before_state.is_none() {
                support_issues.push("missing_before_snapshot".to_owned());
            }
        }
        RollbackAction::Recreate => {
            if exists {
                conflicts.push("record_already_exists".to_owned());
            }
            if !is_full_snapshot(before_state) {
                support_issues.push("missing_before_snapshot".to_owned());
            }
        }
        RollbackAction::None => {}
    }
}

async fn cash_transaction_has_paid_history_tx_conn(
    conn: &mut PgConnection,
    cash_id: i64,
) -> Result<bool, DbError> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM installments WHERE cash_transaction_id = $1 AND paid = true)",
    )
    .bind(cash_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(DbError::from)
}

async fn fetch_owned_operation(
    conn: &mut PgConnection,
    operation_id: Uuid,
    actor_id: i64,
    context_id: i64,
) -> Result<Option<AuditOperationRecord>, DbError> {
    sqlx::query_as::<_, AuditOperationRecord>(
        "SELECT id, actor_id, context_id, request_id, source, result, parent_operation_id, \
                rollback_of_operation_id, selected_version_id, metadata, created_at \
         FROM audit_operations WHERE id = $1 AND actor_id = $2 AND (context_id = $3 OR context_id IS NULL) LIMIT 1",
    )
    .bind(operation_id)
    .bind(actor_id)
    .bind(context_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(DbError::from)
}

async fn find_existing_rollback_op(
    pool: &PgPool,
    target_id: Uuid,
    actor_id: i64,
    digest: &str,
) -> Result<Option<Uuid>, DbError> {
    let mut conn = pool.acquire().await?;
    find_existing_rollback_op_conn(&mut conn, target_id, actor_id, digest).await
}

async fn find_existing_rollback_op_conn(
    conn: &mut PgConnection,
    target_id: Uuid,
    actor_id: i64,
    digest: &str,
) -> Result<Option<Uuid>, DbError> {
    if digest.is_empty() {
        return Ok(None);
    }
    sqlx::query_scalar(
        "SELECT id FROM audit_operations \
         WHERE rollback_of_operation_id = $1 AND actor_id = $2 \
           AND source = 'rollback' AND result = 'committed' \
           AND metadata ->> 'preview_digest' = $3 LIMIT 1",
    )
    .bind(target_id)
    .bind(actor_id)
    .bind(digest)
    .fetch_optional(&mut *conn)
    .await
    .map_err(DbError::from)
}
