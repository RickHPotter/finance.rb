use chrono::{NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const PIGGY_BANK_IOF_EXEMPT_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/types/generated/")]
pub enum IofStatus {
    NotRecorded,
    Waiting,
    Available,
}

impl IofStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotRecorded => "not_recorded",
            Self::Waiting => "waiting",
            Self::Available => "available",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/types/generated/")]
pub enum ReconciliationPlanStatus {
    Ready,
    Noop,
    Invalid,
}

impl ReconciliationPlanStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Noop => "noop",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../web/src/types/generated/")]
pub enum ReconciliationApplyStatus {
    Applied,
    Noop,
    Stale,
    Invalid,
}

impl ReconciliationApplyStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Noop => "noop",
            Self::Stale => "stale",
            Self::Invalid => "invalid",
        }
    }
}

#[must_use]
pub fn default_iof_exempt_on(source_date: NaiveDate) -> NaiveDate {
    source_date + TimeDelta::days(PIGGY_BANK_IOF_EXEMPT_DAYS)
}

#[must_use]
pub fn evaluate_iof_status(
    iof_exempt_on: Option<NaiveDate>,
    reference_date: NaiveDate,
) -> IofStatus {
    let Some(exempt_on) = iof_exempt_on else {
        return IofStatus::NotRecorded;
    };

    if reference_date < exempt_on {
        IofStatus::Waiting
    } else {
        IofStatus::Available
    }
}

#[must_use]
pub fn days_until_iof_exempt(
    iof_exempt_on: Option<NaiveDate>,
    reference_date: NaiveDate,
) -> Option<i64> {
    let exempt_on = iof_exempt_on?;
    let remaining = (exempt_on - reference_date).num_days();
    Some(remaining.max(0))
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::{
        IofStatus, days_until_iof_exempt, default_iof_exempt_on, evaluate_iof_status,
    };

    #[test]
    fn computes_default_iof_exempt_date_and_status_transitions() {
        let source = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();
        let exempt = default_iof_exempt_on(source);
        assert_eq!(exempt, NaiveDate::from_ymd_opt(2027, 2, 9).unwrap());

        assert_eq!(evaluate_iof_status(None, source), IofStatus::NotRecorded);
        assert_eq!(days_until_iof_exempt(None, source), None);

        let before = NaiveDate::from_ymd_opt(2027, 2, 8).unwrap();
        assert_eq!(evaluate_iof_status(Some(exempt), before), IofStatus::Waiting);
        assert_eq!(days_until_iof_exempt(Some(exempt), before), Some(1));

        assert_eq!(evaluate_iof_status(Some(exempt), exempt), IofStatus::Available);
        assert_eq!(days_until_iof_exempt(Some(exempt), exempt), Some(0));
    }
}
