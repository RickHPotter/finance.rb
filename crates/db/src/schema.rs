use sqlx::PgPool;
use std::collections::HashMap;
use std::fmt;

use crate::pool::DbError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnExpectation {
    pub table: &'static str,
    pub column: &'static str,
    pub data_type: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedColumn {
    pub table_name: String,
    pub column_name: String,
    pub data_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaViolation {
    MissingColumn {
        table: &'static str,
        column: &'static str,
        expected_type: &'static str,
    },
    TypeMismatch {
        table: &'static str,
        column: &'static str,
        expected_type: &'static str,
        actual_type: String,
    },
}

impl fmt::Display for SchemaViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingColumn {
                table,
                column,
                expected_type,
            } => write!(
                f,
                "missing column {table}.{column} (expected {expected_type})"
            ),
            Self::TypeMismatch {
                table,
                column,
                expected_type,
                actual_type,
            } => write!(
                f,
                "type mismatch on {table}.{column}: expected {expected_type}, got {actual_type}"
            ),
        }
    }
}

/// Core columns and PostgreSQL `information_schema.columns.data_type` values
/// derived from `db/structure.sql` (Sprint 5 baseline).
pub const REQUIRED_SCHEMA_CONTRACT: &[ColumnExpectation] = &[
    // users, profiles & preferences
    ColumnExpectation { table: "users", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "users", column: "email", data_type: "character varying" },
    ColumnExpectation { table: "users", column: "encrypted_password", data_type: "character varying" },
    ColumnExpectation { table: "users", column: "confirmed_at", data_type: "timestamp without time zone" },
    ColumnExpectation { table: "users", column: "admin", data_type: "boolean" },
    ColumnExpectation { table: "users", column: "public_id", data_type: "character varying" },
    ColumnExpectation { table: "user_profiles", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "user_profiles", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "user_profiles", column: "locale", data_type: "character varying" },
    ColumnExpectation { table: "user_profiles", column: "timezone", data_type: "character varying" },
    ColumnExpectation { table: "user_preferences", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "user_preferences", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "user_preferences", column: "active_context_id", data_type: "integer" },
    ColumnExpectation { table: "user_preferences", column: "theme", data_type: "character varying" },
    ColumnExpectation { table: "user_preferences", column: "landing_page", data_type: "character varying" },
    ColumnExpectation { table: "user_preferences", column: "time_format", data_type: "character varying" },
    ColumnExpectation { table: "user_preferences", column: "region", data_type: "character varying" },
    // contexts
    ColumnExpectation { table: "contexts", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "contexts", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "contexts", column: "name", data_type: "character varying" },
    ColumnExpectation { table: "contexts", column: "main", data_type: "boolean" },
    ColumnExpectation { table: "contexts", column: "archived_at", data_type: "timestamp without time zone" },
    // friendships & conversations
    ColumnExpectation { table: "friendships", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "friendships", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "friendships", column: "friend_id", data_type: "bigint" },
    ColumnExpectation { table: "friendships", column: "state", data_type: "character varying" },
    ColumnExpectation { table: "friendships", column: "policies", data_type: "jsonb" },
    ColumnExpectation { table: "conversations", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "conversations", column: "kind", data_type: "character varying" },
    ColumnExpectation { table: "conversations", column: "public_id", data_type: "uuid" },
    ColumnExpectation { table: "conversation_participants", column: "conversation_id", data_type: "bigint" },
    ColumnExpectation { table: "conversation_participants", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "conversation_participants", column: "last_read_message_id", data_type: "bigint" },
    ColumnExpectation { table: "messages", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "messages", column: "conversation_id", data_type: "bigint" },
    ColumnExpectation { table: "messages", column: "kind", data_type: "character varying" },
    ColumnExpectation { table: "messages", column: "action_state", data_type: "character varying" },
    ColumnExpectation { table: "message_actions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "message_actions", column: "outcome", data_type: "character varying" },
    // cash_transactions
    ColumnExpectation { table: "cash_transactions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "cash_transactions", column: "description", data_type: "character varying" },
    ColumnExpectation { table: "cash_transactions", column: "date", data_type: "timestamp without time zone" },
    ColumnExpectation { table: "cash_transactions", column: "starting_price", data_type: "integer" },
    ColumnExpectation { table: "cash_transactions", column: "price", data_type: "integer" },
    ColumnExpectation { table: "cash_transactions", column: "paid", data_type: "boolean" },
    ColumnExpectation { table: "cash_transactions", column: "user_id", data_type: "bigint" },
    // card_transactions
    ColumnExpectation { table: "card_transactions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "card_transactions", column: "description", data_type: "character varying" },
    ColumnExpectation { table: "card_transactions", column: "date", data_type: "timestamp without time zone" },
    ColumnExpectation { table: "card_transactions", column: "starting_price", data_type: "integer" },
    ColumnExpectation { table: "card_transactions", column: "price", data_type: "integer" },
    ColumnExpectation { table: "card_transactions", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "card_transactions", column: "user_card_id", data_type: "bigint" },
    // installments
    ColumnExpectation { table: "installments", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "installments", column: "price", data_type: "integer" },
    ColumnExpectation { table: "installments", column: "paid", data_type: "boolean" },
    ColumnExpectation { table: "installments", column: "installment_type", data_type: "character varying" },
    // banks, cards, accounts & references
    ColumnExpectation { table: "banks", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "banks", column: "bank_name", data_type: "character varying" },
    ColumnExpectation { table: "banks", column: "bank_code", data_type: "integer" },
    ColumnExpectation { table: "cards", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "cards", column: "card_name", data_type: "character varying" },
    ColumnExpectation { table: "cards", column: "bank_id", data_type: "bigint" },
    ColumnExpectation { table: "user_cards", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "user_cards", column: "credit_limit", data_type: "integer" },
    ColumnExpectation { table: "user_cards", column: "card_kind", data_type: "character varying" },
    ColumnExpectation { table: "user_cards", column: "user_bank_account_id", data_type: "bigint" },
    ColumnExpectation { table: "user_bank_accounts", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "user_bank_accounts", column: "balance", data_type: "integer" },
    ColumnExpectation { table: "references", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "references", column: "user_card_id", data_type: "bigint" },
    ColumnExpectation { table: "references", column: "context_id", data_type: "bigint" },
    ColumnExpectation { table: "references", column: "reference_date", data_type: "date" },
    ColumnExpectation { table: "references", column: "reference_closing_date", data_type: "date" },
    // categories & line_items
    ColumnExpectation { table: "categories", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "categories", column: "parent_category_id", data_type: "bigint" },
    ColumnExpectation { table: "line_items", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "line_items", column: "transactable_type", data_type: "character varying" },
    ColumnExpectation { table: "line_items", column: "transactable_id", data_type: "bigint" },
    ColumnExpectation { table: "line_items", column: "price", data_type: "integer" },
    ColumnExpectation { table: "line_items", column: "item_kind", data_type: "character varying" },
    // budgets & budget_categories
    ColumnExpectation { table: "budgets", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "budgets", column: "value", data_type: "integer" },
    ColumnExpectation { table: "budgets", column: "context_id", data_type: "bigint" },
    ColumnExpectation { table: "budget_categories", column: "budget_id", data_type: "bigint" },
    ColumnExpectation { table: "budget_categories", column: "category_id", data_type: "bigint" },
    // exchanges & piggy_banks & finance_subscriptions
    ColumnExpectation { table: "exchanges", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "exchanges", column: "price", data_type: "integer" },
    ColumnExpectation { table: "piggy_banks", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "piggy_banks", column: "return_price", data_type: "integer" },
    ColumnExpectation { table: "piggy_banks", column: "iof_exempt_on", data_type: "date" },
    ColumnExpectation { table: "finance_subscriptions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "finance_subscriptions", column: "subscription_kind", data_type: "character varying" },
    // audit_operations & audit_versions
    ColumnExpectation { table: "audit_operations", column: "id", data_type: "uuid" },
    ColumnExpectation { table: "audit_operations", column: "metadata", data_type: "jsonb" },
    ColumnExpectation { table: "audit_versions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "audit_versions", column: "operation_id", data_type: "uuid" },
    // fiscal & active_storage
    ColumnExpectation { table: "fiscal_document_links", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_document_links", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_document_links", column: "context_id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_document_links", column: "access_key", data_type: "character varying" },
    ColumnExpectation { table: "fiscal_document_links", column: "transactable_type", data_type: "character varying" },
    ColumnExpectation { table: "fiscal_document_links", column: "transactable_id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_receipt_drafts", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_receipt_drafts", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "fiscal_receipt_drafts", column: "payload", data_type: "jsonb" },
    ColumnExpectation { table: "fiscal_receipt_drafts", column: "status", data_type: "character varying" },
    ColumnExpectation { table: "fiscal_receipt_drafts", column: "ocr_error", data_type: "text" },
    ColumnExpectation { table: "active_storage_blobs", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "active_storage_blobs", column: "key", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_blobs", column: "filename", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_blobs", column: "content_type", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_blobs", column: "metadata", data_type: "text" },
    ColumnExpectation { table: "active_storage_blobs", column: "service_name", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_blobs", column: "byte_size", data_type: "bigint" },
    ColumnExpectation { table: "active_storage_blobs", column: "checksum", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_attachments", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "active_storage_attachments", column: "name", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_attachments", column: "record_type", data_type: "character varying" },
    ColumnExpectation { table: "active_storage_attachments", column: "record_id", data_type: "bigint" },
    ColumnExpectation { table: "active_storage_attachments", column: "blob_id", data_type: "bigint" },
    // web push subscriptions
    ColumnExpectation { table: "subscriptions", column: "id", data_type: "bigint" },
    ColumnExpectation { table: "subscriptions", column: "user_id", data_type: "bigint" },
    ColumnExpectation { table: "subscriptions", column: "endpoint", data_type: "text" },
    ColumnExpectation { table: "subscriptions", column: "p256dh", data_type: "text" },
    ColumnExpectation { table: "subscriptions", column: "auth", data_type: "text" },
];

#[must_use]
pub fn diff_schema_contract(
    expected: &[ColumnExpectation],
    observed: &[ObservedColumn],
) -> Vec<SchemaViolation> {
    let lookup: HashMap<(&str, &str), &str> = observed
        .iter()
        .map(|col| {
            (
                (col.table_name.as_str(), col.column_name.as_str()),
                col.data_type.as_str(),
            )
        })
        .collect();

    let mut violations = Vec::new();
    for exp in expected {
        match lookup.get(&(exp.table, exp.column)) {
            None => violations.push(SchemaViolation::MissingColumn {
                table: exp.table,
                column: exp.column,
                expected_type: exp.data_type,
            }),
            Some(&actual) if actual != exp.data_type => {
                violations.push(SchemaViolation::TypeMismatch {
                    table: exp.table,
                    column: exp.column,
                    expected_type: exp.data_type,
                    actual_type: actual.to_owned(),
                });
            }
            Some(_) => {}
        }
    }
    violations
}

pub async fn verify_schema_contract(pool: &PgPool) -> Result<(), DbError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT table_name, column_name, data_type \
         FROM information_schema.columns \
         WHERE table_schema = 'public'",
    )
    .fetch_all(pool)
    .await?;

    let observed: Vec<ObservedColumn> = rows
        .into_iter()
        .map(|(table_name, column_name, data_type)| ObservedColumn {
            table_name,
            column_name,
            data_type,
        })
        .collect();

    let violations = diff_schema_contract(REQUIRED_SCHEMA_CONTRACT, &observed);
    if violations.is_empty() {
        Ok(())
    } else {
        Err(DbError::SchemaContract { violations })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_passes_when_all_expected_columns_match() {
        let expected = [
            ColumnExpectation {
                table: "users",
                column: "id",
                data_type: "bigint",
            },
            ColumnExpectation {
                table: "cash_transactions",
                column: "price",
                data_type: "integer",
            },
        ];
        let observed = [
            ObservedColumn {
                table_name: "users".to_owned(),
                column_name: "id".to_owned(),
                data_type: "bigint".to_owned(),
            },
            ObservedColumn {
                table_name: "cash_transactions".to_owned(),
                column_name: "price".to_owned(),
                data_type: "integer".to_owned(),
            },
            ObservedColumn {
                table_name: "extra_table".to_owned(),
                column_name: "ignored".to_owned(),
                data_type: "text".to_owned(),
            },
        ];

        assert_eq!(diff_schema_contract(&expected, &observed), Vec::new());
    }

    #[test]
    fn diff_reports_missing_columns_and_type_mismatches() {
        let expected = [
            ColumnExpectation {
                table: "users",
                column: "id",
                data_type: "bigint",
            },
            ColumnExpectation {
                table: "cash_transactions",
                column: "price",
                data_type: "integer",
            },
        ];
        let observed = [ObservedColumn {
            table_name: "cash_transactions".to_owned(),
            column_name: "price".to_owned(),
            data_type: "numeric".to_owned(),
        }];

        let violations = diff_schema_contract(&expected, &observed);
        assert_eq!(
            violations,
            vec![
                SchemaViolation::MissingColumn {
                    table: "users",
                    column: "id",
                    expected_type: "bigint",
                },
                SchemaViolation::TypeMismatch {
                    table: "cash_transactions",
                    column: "price",
                    expected_type: "integer",
                    actual_type: "numeric".to_owned(),
                },
            ]
        );
    }
}
