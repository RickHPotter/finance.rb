use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubscriptionStatus {
    #[default]
    Active,
    Paused,
    Finished,
}

impl SubscriptionStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Finished => "finished",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "finished" => Some(Self::Finished),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubscriptionKind {
    #[default]
    Expense,
    Income,
}

impl SubscriptionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Expense => "expense",
            Self::Income => "income",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "expense" => Some(Self::Expense),
            "income" => Some(Self::Income),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubscriptionLifecycleEvent {
    Pause,
    Resume,
    Finish,
    Reopen,
}

impl SubscriptionLifecycleEvent {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Finish => "finish",
            Self::Reopen => "reopen",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pause" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            "finish" => Some(Self::Finish),
            "reopen" => Some(Self::Reopen),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubscriptionBulkAction {
    Status,
    ReplaceCategory,
    ClearCategory,
    ReplaceEntity,
    ClearEntity,
}

#[must_use]
pub fn expected_kind_for_main_category_family(family_name: &str) -> Option<SubscriptionKind> {
    match family_name.trim().to_ascii_uppercase().as_str() {
        "SALARY" | "SALARIO" | "OTHER INCOME" => Some(SubscriptionKind::Income),
        "SUBSCRIPTION" | "OTHER" => Some(SubscriptionKind::Expense),
        _ => None,
    }
}

#[must_use]
pub const fn transition_subscription_status(
    current: SubscriptionStatus,
    event: SubscriptionLifecycleEvent,
) -> Option<SubscriptionStatus> {
    match (current, event) {
        (SubscriptionStatus::Active, SubscriptionLifecycleEvent::Pause) => {
            Some(SubscriptionStatus::Paused)
        }
        (SubscriptionStatus::Paused, SubscriptionLifecycleEvent::Resume)
        | (SubscriptionStatus::Finished, SubscriptionLifecycleEvent::Reopen) => {
            Some(SubscriptionStatus::Active)
        }
        (
            SubscriptionStatus::Active | SubscriptionStatus::Paused,
            SubscriptionLifecycleEvent::Finish,
        ) => Some(SubscriptionStatus::Finished),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_main_category_family_kinds_and_lifecycle_transitions() {
        assert_eq!(
            expected_kind_for_main_category_family("SALARY"),
            Some(SubscriptionKind::Income)
        );
        assert_eq!(
            expected_kind_for_main_category_family("SUBSCRIPTION"),
            Some(SubscriptionKind::Expense)
        );
        assert_eq!(expected_kind_for_main_category_family("Food"), None);

        assert_eq!(
            transition_subscription_status(SubscriptionStatus::Active, SubscriptionLifecycleEvent::Pause),
            Some(SubscriptionStatus::Paused)
        );
        assert_eq!(
            transition_subscription_status(SubscriptionStatus::Paused, SubscriptionLifecycleEvent::Resume),
            Some(SubscriptionStatus::Active)
        );
        assert_eq!(
            transition_subscription_status(SubscriptionStatus::Paused, SubscriptionLifecycleEvent::Finish),
            Some(SubscriptionStatus::Finished)
        );
        assert_eq!(
            transition_subscription_status(SubscriptionStatus::Finished, SubscriptionLifecycleEvent::Reopen),
            Some(SubscriptionStatus::Active)
        );
        assert_eq!(
            transition_subscription_status(SubscriptionStatus::Paused, SubscriptionLifecycleEvent::Pause),
            None
        );
    }
}
