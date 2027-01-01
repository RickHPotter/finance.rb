use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use crate::error::DomainError;

pub const AUDIT_METADATA_MAX_BYTES: usize = 16_384;
pub const AUDIT_OBJECT_MAX_BYTES: usize = 262_144;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuditSource {
    Web,
    Api,
    ActionableMessage,
    AdminRepair,
    Import,
    BackgroundJob,
    Rollback,
    Console,
    Unknown,
}

impl AuditSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Api => "api",
            Self::ActionableMessage => "actionable_message",
            Self::AdminRepair => "admin_repair",
            Self::Import => "import",
            Self::BackgroundJob => "background_job",
            Self::Rollback => "rollback",
            Self::Console => "console",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "web" => Some(Self::Web),
            "api" => Some(Self::Api),
            "actionable_message" => Some(Self::ActionableMessage),
            "admin_repair" => Some(Self::AdminRepair),
            "import" => Some(Self::Import),
            "background_job" => Some(Self::BackgroundJob),
            "rollback" => Some(Self::Rollback),
            "console" => Some(Self::Console),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuditResult {
    Committed,
    Rejected,
    Failed,
}

impl AuditResult {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Committed => "committed",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuditEventKind {
    Create,
    Update,
    Destroy,
}

impl AuditEventKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Destroy => "destroy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MutationSource {
    Web,
    Api,
    ActionableMessage,
    AdminRepair,
    Import,
    BackgroundJob,
    Rollback,
    Console,
    Unknown,
    SharedSync,
    ProjectionSync,
    ReferenceSync,
    PiggyBankSync,
    BalanceRecalculation,
}

impl MutationSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Api => "api",
            Self::ActionableMessage => "actionable_message",
            Self::AdminRepair => "admin_repair",
            Self::Import => "import",
            Self::BackgroundJob => "background_job",
            Self::Rollback => "rollback",
            Self::Console => "console",
            Self::Unknown => "unknown",
            Self::SharedSync => "shared_sync",
            Self::ProjectionSync => "projection_sync",
            Self::ReferenceSync => "reference_sync",
            Self::PiggyBankSync => "piggy_bank_sync",
            Self::BalanceRecalculation => "balance_recalculation",
        }
    }
}

pub fn validate_audit_metadata_size(metadata: &Value) -> Result<(), DomainError> {
    let len = serde_json::to_string(metadata)
        .map_err(|_| DomainError::Validation {
            code: "invalid_audit_metadata",
            detail: "failed to serialize audit metadata".to_owned(),
        })?
        .len();
    if len > AUDIT_METADATA_MAX_BYTES {
        return Err(DomainError::Validation {
            code: "audit_metadata_too_large",
            detail: format!("metadata exceeds {AUDIT_METADATA_MAX_BYTES} bytes"),
        });
    }
    Ok(())
}

pub fn validate_audit_snapshot_size(snapshot: &Value) -> Result<(), DomainError> {
    let len = serde_json::to_string(snapshot)
        .map_err(|_| DomainError::Validation {
            code: "invalid_audit_snapshot",
            detail: "failed to serialize audit snapshot".to_owned(),
        })?
        .len();
    if len > AUDIT_OBJECT_MAX_BYTES {
        return Err(DomainError::Validation {
            code: "audit_snapshot_too_large",
            detail: format!("snapshot exceeds {AUDIT_OBJECT_MAX_BYTES} bytes"),
        });
    }
    Ok(())
}

#[must_use]
pub fn compute_object_changes(before: Option<&Value>, after: Option<&Value>) -> Value {
    let before_map = before.and_then(Value::as_object);
    let after_map = after.and_then(Value::as_object);

    let mut diff = Map::new();
    match (before_map, after_map) {
        (None, Some(after_obj)) => {
            for (k, v) in after_obj {
                diff.insert(k.clone(), Value::Array(vec![Value::Null, v.clone()]));
            }
        }
        (Some(before_obj), None) => {
            for (k, v) in before_obj {
                diff.insert(k.clone(), Value::Array(vec![v.clone(), Value::Null]));
            }
        }
        (Some(before_obj), Some(after_obj)) => {
            for (k, before_v) in before_obj {
                let after_v = after_obj.get(k).unwrap_or(&Value::Null);
                if before_v != after_v {
                    diff.insert(k.clone(), Value::Array(vec![before_v.clone(), after_v.clone()]));
                }
            }
            for (k, after_v) in after_obj {
                if !before_obj.contains_key(k) && !after_v.is_null() {
                    diff.insert(k.clone(), Value::Array(vec![Value::Null, after_v.clone()]));
                }
            }
        }
        (None, None) => {}
    }

    Value::Object(diff)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RollbackPreviewState {
    Previewable,
    ReadOnly,
    Conflicted,
    Prohibited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RollbackAction {
    Destroy,
    Update,
    Recreate,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RollbackExecuteStatus {
    Applied,
    Duplicate,
    Rejected,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enforces_size_limits_and_computes_diff() {
        let ok_meta = json!({ "source": "api" });
        assert!(validate_audit_metadata_size(&ok_meta).is_ok());

        let huge = json!({ "blob": "x".repeat(AUDIT_METADATA_MAX_BYTES + 10) });
        assert!(validate_audit_metadata_size(&huge).is_err());

        let before = json!({ "price": -500, "description": "Old" });
        let after = json!({ "price": -700, "description": "Old", "paid": true });
        let changes = compute_object_changes(Some(&before), Some(&after));
        assert_eq!(changes["price"], json!([-500, -700]));
        assert_eq!(changes["paid"], json!([null, true]));
        assert!(changes.get("description").is_none());
    }
}
