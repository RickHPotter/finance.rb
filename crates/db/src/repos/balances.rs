use std::collections::BTreeMap;

use sqlx::{FromRow, PgPool};

use crate::pool::DbError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceTimelineInput {
    pub year: i32,
    pub month: i32,
    pub balance_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceTimelinePoint {
    pub x: usize,
    pub balance_cents: i64,
    pub label: String,
    pub raw_month_year: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceOverview {
    pub current_cents: i64,
    pub previous_cents: i64,
    pub current_month_year: Option<i32>,
    pub points: Vec<BalanceTimelinePoint>,
}

#[derive(Debug, FromRow)]
struct SqlPaidBalanceRow {
    year: i32,
    month: i32,
    balance: i32,
}

#[derive(Debug, FromRow)]
struct SqlTimelineRow {
    year: i32,
    month: i32,
    balance: Option<i32>,
}

const MONTH_ABBR: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

fn format_month_label(year: i32, month: i32) -> String {
    let idx = usize::try_from(month.saturating_sub(1)).unwrap_or(0);
    let abbr = MONTH_ABBR.get(idx).copied().unwrap_or("JAN");
    format!("{abbr} {year:04}")
}

/// Mirrors `Logic::Finder::CashBalanceJson`: emits chronological balance points across
/// `[min_ym..=max_ym]`, filling empty months with the preceding balance.
#[must_use]
pub fn build_balance_timeline(rows: &[BalanceTimelineInput]) -> Vec<BalanceTimelinePoint> {
    if rows.is_empty() {
        return Vec::new();
    }

    let mut grouped: BTreeMap<(i32, i32), Vec<i64>> = BTreeMap::new();
    for row in rows {
        if !(1..=12).contains(&row.month) {
            continue;
        }
        grouped
            .entry((row.year, row.month))
            .or_default()
            .push(row.balance_cents);
    }

    let Some((first_year, first_month)) = grouped.keys().next().copied() else {
        return Vec::new();
    };
    let Some((last_year, last_month)) = grouped.keys().next_back().copied() else {
        return Vec::new();
    };

    let mut result = Vec::new();
    let mut cur_year = first_year;
    let mut cur_month = first_month;
    let mut last_balance = 0_i64;
    let mut x = 0_usize;

    while (cur_year, cur_month) <= (last_year, last_month) {
        let label = format_month_label(cur_year, cur_month);
        let raw_month_year = cur_year * 100 + cur_month;

        if let Some(balances) = grouped.get(&(cur_year, cur_month)) {
            for &balance_cents in balances {
                result.push(BalanceTimelinePoint {
                    x,
                    balance_cents,
                    label: label.clone(),
                    raw_month_year,
                });
                last_balance = balance_cents;
                x += 1;
            }
        } else {
            result.push(BalanceTimelinePoint {
                x,
                balance_cents: last_balance,
                label,
                raw_month_year,
            });
            x += 1;
        }

        if cur_month == 12 {
            cur_year += 1;
            cur_month = 1;
        } else {
            cur_month += 1;
        }
    }

    result
}

pub async fn compute_balance_overview(
    pool: &PgPool,
    context_id: i64,
) -> Result<BalanceOverview, DbError> {
    let paid_rows = sqlx::query_as::<_, SqlPaidBalanceRow>(
        "SELECT i.year, i.month, COALESCE(i.balance, 0) AS balance \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 \
           AND COALESCE(i.paid, false) = true \
         ORDER BY i.date DESC, i.id DESC \
         LIMIT 2",
    )
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    let (current_cents, previous_cents, current_month_year) = match paid_rows.first() {
        Some(latest) => {
            let curr = i64::from(latest.balance);
            let prev = paid_rows.get(1).map_or(curr, |r| i64::from(r.balance));
            (curr, prev, Some(latest.year * 100 + latest.month))
        }
        None => (0, 0, None),
    };

    let timeline_rows = sqlx::query_as::<_, SqlTimelineRow>(
        "SELECT year, month, balance FROM ( \
           SELECT i.year, i.month, i.balance, i.order_id, i.id \
           FROM installments i \
           JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
           WHERE i.installment_type = 'CashInstallment' AND ct.context_id = $1 \
           UNION ALL \
           SELECT b.year, b.month, b.balance, b.order_id, b.id \
           FROM budgets b \
           WHERE b.context_id = $1 AND b.active = true \
         ) ledger \
         ORDER BY order_id ASC NULLS LAST, year ASC, month ASC, id ASC",
    )
    .bind(context_id)
    .fetch_all(pool)
    .await?;

    let inputs: Vec<BalanceTimelineInput> = timeline_rows
        .into_iter()
        .map(|row| BalanceTimelineInput {
            year: row.year,
            month: row.month,
            balance_cents: i64::from(row.balance.unwrap_or(0)),
        })
        .collect();

    Ok(BalanceOverview {
        current_cents,
        previous_cents,
        current_month_year,
        points: build_balance_timeline(&inputs),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_gap_months_with_previous_balance() {
        let points = build_balance_timeline(&[
            BalanceTimelineInput {
                year: 2027,
                month: 1,
                balance_cents: 150_000,
            },
            BalanceTimelineInput {
                year: 2027,
                month: 3,
                balance_cents: 95_000,
            },
        ]);

        assert_eq!(points.len(), 3);
        assert_eq!(points[0].raw_month_year, 202_701);
        assert_eq!(points[0].label, "JAN 2027");
        assert_eq!(points[0].balance_cents, 150_000);

        assert_eq!(points[1].raw_month_year, 202_702);
        assert_eq!(points[1].label, "FEB 2027");
        assert_eq!(points[1].balance_cents, 150_000);

        assert_eq!(points[2].raw_month_year, 202_703);
        assert_eq!(points[2].balance_cents, 95_000);
    }

    #[test]
    fn returns_empty_for_empty_ledger() {
        assert_eq!(build_balance_timeline(&[]), Vec::new());
    }
}
