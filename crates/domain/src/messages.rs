use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageKind {
    Human,
    TransactionNotification,
    TransactionDestroyNotification,
    PaidStateSync,
}

impl MessageKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::TransactionNotification => "transaction_notification",
            Self::TransactionDestroyNotification => "transaction_destroy_notification",
            Self::PaidStateSync => "paid_state_sync",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageActionState {
    Pending,
    Accepted,
    Rejected,
    Expired,
    Failed,
    Unavailable,
    Reverted,
}

impl MessageActionState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
            Self::Reverted => "reverted",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "pending" => Some(Self::Pending),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "expired" => Some(Self::Expired),
            "failed" => Some(Self::Failed),
            "unavailable" => Some(Self::Unavailable),
            "reverted" => Some(Self::Reverted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MessageActionKind {
    Apply,
    Acknowledge,
    Reject,
    Revert,
}

impl MessageActionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Apply => "apply",
            Self::Acknowledge => "acknowledge",
            Self::Reject => "reject",
            Self::Revert => "revert",
        }
    }
}

/// Ports `Logic::Messages::Transition::TRANSITIONS`.
#[must_use]
pub fn validate_action_transition(
    current: MessageActionState,
    action: MessageActionKind,
) -> Option<MessageActionState> {
    match (action, current) {
        (MessageActionKind::Apply, MessageActionState::Pending | MessageActionState::Failed)
        | (
            MessageActionKind::Acknowledge,
            MessageActionState::Pending | MessageActionState::Accepted,
        ) => Some(MessageActionState::Accepted),
        (MessageActionKind::Reject, MessageActionState::Pending) => {
            Some(MessageActionState::Rejected)
        }
        (MessageActionKind::Revert, MessageActionState::Accepted) => {
            Some(MessageActionState::Reverted)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedNotificationHeader {
    pub version: String,
    pub action: String,
    pub payload: Value,
}

pub fn parse_actionable_headers(raw: &str) -> Option<ParsedNotificationHeader> {
    let parsed: Value = serde_json::from_str(raw).ok()?;
    let obj = parsed.as_object()?;
    let version = obj.get("version")?.as_str()?.to_owned();
    let event_action = obj
        .get("event")
        .and_then(Value::as_object)
        .and_then(|e| e.get("action"))
        .and_then(Value::as_str)?
        .to_owned();

    match version.as_str() {
        "message_notification_v2" => {
            if !matches!(event_action.as_str(), "create" | "update" | "destroy") {
                return None;
            }
            if matches!(event_action.as_str(), "create" | "update")
                && !obj.get("replay").is_some_and(Value::is_object)
            {
                return None;
            }
            Some(ParsedNotificationHeader {
                version,
                action: event_action,
                payload: parsed,
            })
        }
        "message_paid_state_v1" => {
            if !matches!(event_action.as_str(), "paid" | "unpaid") {
                return None;
            }
            Some(ParsedNotificationHeader {
                version,
                action: event_action,
                payload: parsed,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enforces_message_action_state_machine_and_header_validation() {
        assert_eq!(
            validate_action_transition(MessageActionState::Pending, MessageActionKind::Apply),
            Some(MessageActionState::Accepted)
        );
        assert_eq!(
            validate_action_transition(MessageActionState::Failed, MessageActionKind::Apply),
            Some(MessageActionState::Accepted)
        );
        assert_eq!(
            validate_action_transition(MessageActionState::Accepted, MessageActionKind::Reject),
            None
        );
        assert_eq!(
            validate_action_transition(MessageActionState::Accepted, MessageActionKind::Revert),
            Some(MessageActionState::Reverted)
        );

        let valid = json!({
            "version": "message_notification_v2",
            "event": { "action": "create" },
            "replay": { "description": "Dinner", "price": 500 }
        })
        .to_string();
        assert!(parse_actionable_headers(&valid).is_some());

        let missing_replay = json!({
            "version": "message_notification_v2",
            "event": { "action": "create" }
        })
        .to_string();
        assert!(parse_actionable_headers(&missing_replay).is_none());
    }
}
