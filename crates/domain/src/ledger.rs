use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::DomainError;
use crate::money::Cents;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CardKind {
    Credit,
    Prepaid,
    Debit,
}

impl CardKind {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "credit" => Some(Self::Credit),
            "prepaid" => Some(Self::Prepaid),
            "debit" => Some(Self::Debit),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Credit => "credit",
            Self::Prepaid => "prepaid",
            Self::Debit => "debit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReferenceMergeMode {
    CombineIntoTarget,
    ReallocateInstallments,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillingReferenceDates {
    pub month: u32,
    pub year: i32,
    pub closing_date: NaiveDate,
    pub due_date: NaiveDate,
}

#[must_use]
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        2 => {
            let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if is_leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

fn clamped_date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    let clamped_day = day.min(days_in_month(year, month)).max(1);
    NaiveDate::from_ymd_opt(year, month, clamped_day)
}

#[must_use]
pub fn add_months_clamped(date: NaiveDate, months: u32, target_day: u32) -> Option<NaiveDate> {
    let total_months = date.month0() + months;
    let year_offset = i32::try_from(total_months / 12).ok()?;
    let target_year = date.year().checked_add(year_offset)?;
    let target_month = (total_months % 12) + 1;
    clamped_date(target_year, target_month, target_day)
}

/// Ports `UserCard#calculate_reference_date` and closing-date calculation.
pub fn calculate_reference_dates(
    transaction_date: NaiveDate,
    due_date_day: u32,
    days_until_due_date: i64,
) -> Result<BillingReferenceDates, DomainError> {
    if !(1..=31).contains(&due_date_day) {
        return Err(DomainError::Validation {
            code: "invalid_due_date_day",
            detail: "due_date_day must be between 1 and 31".to_owned(),
        });
    }
    if days_until_due_date < 0 {
        return Err(DomainError::Validation {
            code: "invalid_days_until_due_date",
            detail: "days_until_due_date must be non-negative".to_owned(),
        });
    }

    let mut due_date =
        clamped_date(transaction_date.year(), transaction_date.month(), due_date_day).ok_or(
            DomainError::Validation {
                code: "invalid_due_date_day",
                detail: "failed to construct due date".to_owned(),
            },
        )?;

    if transaction_date >= due_date {
        due_date = add_months_clamped(due_date, 1, due_date_day).ok_or(
            DomainError::ArithmeticOverflow {
                operation: "advance_due_date",
            },
        )?;
    }

    let closing_date = due_date - Duration::days(days_until_due_date);
    let final_due_date = if closing_date > transaction_date {
        due_date
    } else {
        add_months_clamped(due_date, 1, due_date_day).ok_or(
            DomainError::ArithmeticOverflow {
                operation: "advance_due_date",
            },
        )?
    };
    let final_closing_date = final_due_date - Duration::days(days_until_due_date);

    Ok(BillingReferenceDates {
        month: final_due_date.month(),
        year: final_due_date.year(),
        closing_date: final_closing_date,
        due_date: final_due_date,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallmentPlanItem {
    pub number: u32,
    pub price: Cents,
    pub date: NaiveDate,
}

/// Splits `total` cents across `count` monthly installments without rounding loss.
pub fn split_installments(
    total: Cents,
    count: u32,
    first_date: NaiveDate,
) -> Result<Vec<InstallmentPlanItem>, DomainError> {
    if count == 0 {
        return Err(DomainError::Validation {
            code: "invalid_installment_count",
            detail: "installment count must be at least 1".to_owned(),
        });
    }

    let count_i64 = i64::from(count);
    let raw = total.as_i64();
    let base = raw / count_i64;
    let rem = raw % count_i64; // carries the sign of `raw`
    let extra_step: i64 = if rem >= 0 { 1 } else { -1 };
    let extra_count = rem.unsigned_abs();

    let anchor_day = first_date.day();
    let mut items = Vec::with_capacity(usize::try_from(count).unwrap_or(1));

    for idx in 0..count {
        let cents_val = if u64::from(idx) < extra_count {
            base.checked_add(extra_step)
                .ok_or(DomainError::ArithmeticOverflow {
                    operation: "split_installments",
                })?
        } else {
            base
        };

        let date = add_months_clamped(first_date, idx, anchor_day).ok_or(
            DomainError::ArithmeticOverflow {
                operation: "installment_date",
            },
        )?;

        items.push(InstallmentPlanItem {
            number: idx + 1,
            price: Cents::new(cents_val),
            date,
        });
    }

    Ok(items)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallmentSnapshot {
    pub date: NaiveDate,
    pub paid: bool,
}

#[must_use]
pub fn has_paid_history(installments: &[InstallmentSnapshot]) -> bool {
    installments.iter().any(|inst| inst.paid)
}

#[must_use]
pub fn is_partially_paid(installments: &[InstallmentSnapshot]) -> bool {
    has_paid_history(installments) && installments.iter().any(|inst| !inst.paid)
}

#[must_use]
pub fn latest_paid_installment_date(installments: &[InstallmentSnapshot]) -> Option<NaiveDate> {
    installments
        .iter()
        .filter(|inst| inst.paid)
        .map(|inst| inst.date)
        .max()
}

/// Ports `HasFinancialSafetyRules#can_edit_unpaid_future_installments?`.
#[must_use]
pub fn can_edit_unpaid_future_installments(
    installments: &[InstallmentSnapshot],
    proposed_dates: &[NaiveDate],
) -> bool {
    let Some(latest_paid) = latest_paid_installment_date(installments) else {
        return true;
    };
    proposed_dates.iter().all(|date| *date > latest_paid)
}

/// Ports `HasFinancialSafetyRules#can_destroy_with_history?`.
#[must_use]
pub fn can_destroy_with_history(
    installments: &[InstallmentSnapshot],
    is_cash_subscription_bypass: bool,
) -> bool {
    if is_cash_subscription_bypass {
        return true;
    }
    !has_paid_history(installments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_billing_reference_before_on_and_after_closing_date() {
        // Due day 10, closes 7 days before due (Dec 3)
        let before_closing = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let ref_before = calculate_reference_dates(before_closing, 10, 7).unwrap();
        assert_eq!((ref_before.year, ref_before.month), (2026, 12));
        assert_eq!(
            ref_before.closing_date,
            NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()
        );

        let on_closing = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let ref_on = calculate_reference_dates(on_closing, 10, 7).unwrap();
        assert_eq!((ref_on.year, ref_on.month), (2027, 1));
        assert_eq!(
            ref_on.due_date,
            NaiveDate::from_ymd_opt(2027, 1, 10).unwrap()
        );

        let on_due_day = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let ref_due = calculate_reference_dates(on_due_day, 10, 7).unwrap();
        assert_eq!((ref_due.year, ref_due.month), (2027, 1));
    }

    #[test]
    fn splits_positive_and_negative_installments_with_exact_sum() {
        let start = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let neg = split_installments(Cents::new(-1000), 3, start).unwrap();
        assert_eq!(neg.len(), 3);
        assert_eq!(neg[0].price, Cents::new(-334));
        assert_eq!(neg[1].price, Cents::new(-333));
        assert_eq!(neg[2].price, Cents::new(-333));
        assert_eq!(neg[1].date, NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
        assert_eq!(neg[2].date, NaiveDate::from_ymd_opt(2026, 3, 31).unwrap());

        let sum: i64 = neg.iter().map(|i| i.price.as_i64()).sum();
        assert_eq!(sum, -1000);
    }

    #[test]
    fn enforces_jiraiya_04_safety_rules() {
        let paid_jan = InstallmentSnapshot {
            date: NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            paid: true,
        };
        let unpaid_feb = InstallmentSnapshot {
            date: NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
            paid: false,
        };

        let items = [paid_jan, unpaid_feb];
        assert!(has_paid_history(&items));
        assert!(is_partially_paid(&items));
        assert_eq!(
            latest_paid_installment_date(&items),
            Some(NaiveDate::from_ymd_opt(2026, 1, 15).unwrap())
        );

        // Future unpaid edit allowed; on/before latest paid date rejected
        assert!(can_edit_unpaid_future_installments(
            &items,
            &[NaiveDate::from_ymd_opt(2026, 2, 15).unwrap()]
        ));
        assert!(!can_edit_unpaid_future_installments(
            &items,
            &[NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()]
        ));

        assert!(!can_destroy_with_history(&items, false));
        assert!(can_destroy_with_history(&items, true));
        assert!(can_destroy_with_history(&[unpaid_feb], false));
    }
}
