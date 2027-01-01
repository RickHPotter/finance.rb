use std::collections::BTreeMap;

use finance_domain::allocate_installment_proportionally;
use sqlx::{FromRow, PgPool};

use crate::pool::DbError;

const EXCLUDED_CATEGORY_NAMES: &[&str] = &[
    "FAILED LEND/BORROW RETURN",
    "EXCHANGE",
    "EXCHANGE RETURN",
    "BORROW RETURN",
    "PIGGY BANK",
    "PIGGY BANK RETURN",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakdownBucket {
    pub key: String,
    pub label: String,
    pub amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectionBreakdown {
    pub total_cents: i64,
    pub categories: Vec<BreakdownBucket>,
    pub entities: Vec<BreakdownBucket>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlyAnalysisReport {
    pub year: i32,
    pub month: i32,
    pub income: DirectionBreakdown,
    pub outcome: DirectionBreakdown,
    pub net_cents: i64,
}

#[derive(Debug, Clone)]
pub struct OrdinaryMovementRow {
    pub price_cents: i64,
    pub categories: Vec<(i64, String)>,
    pub entities: Vec<(i64, String)>,
}

#[derive(Debug, FromRow)]
struct SqlInstallmentRow {
    tx_type: String,
    tx_id: i64,
    cash_transaction_type: Option<String>,
    price: i32,
    parent_price: i32,
}

#[derive(Debug, FromRow)]
struct LineItemAnalysisRow {
    id: i64,
    price: i32,
    item_kind: String,
}

#[must_use]
pub fn aggregate_ordinary_movements(
    year: i32,
    month: i32,
    rows: &[OrdinaryMovementRow],
) -> MonthlyAnalysisReport {
    let mut income_total = 0_i64;
    let mut outcome_total = 0_i64;
    let mut income_cats: BTreeMap<String, BreakdownBucket> = BTreeMap::new();
    let mut income_ents: BTreeMap<String, BreakdownBucket> = BTreeMap::new();
    let mut outcome_cats: BTreeMap<String, BreakdownBucket> = BTreeMap::new();
    let mut outcome_ents: BTreeMap<String, BreakdownBucket> = BTreeMap::new();

    for row in rows {
        if row.price_cents == 0 {
            continue;
        }
        let is_discount_adjustment = row.categories.iter().any(|(_, n)| n == "DISCOUNT");
        let magnitude = row.price_cents.abs();
        let (cat_key, cat_label) = build_bundle("categories", &row.categories);
        let (ent_key, ent_label) = build_bundle("entities", &row.entities);

        if row.price_cents > 0 && is_discount_adjustment {
            outcome_total -= magnitude;
            add_bucket(&mut outcome_cats, cat_key, cat_label, -magnitude);
            add_bucket(&mut outcome_ents, ent_key, ent_label, -magnitude);
        } else if row.price_cents > 0 {
            income_total += magnitude;
            add_bucket(&mut income_cats, cat_key, cat_label, magnitude);
            add_bucket(&mut income_ents, ent_key, ent_label, magnitude);
        } else {
            outcome_total += magnitude;
            add_bucket(&mut outcome_cats, cat_key, cat_label, magnitude);
            add_bucket(&mut outcome_ents, ent_key, ent_label, magnitude);
        }
    }

    MonthlyAnalysisReport {
        year,
        month,
        income: DirectionBreakdown {
            total_cents: income_total,
            categories: sort_buckets(income_cats),
            entities: sort_buckets(income_ents),
        },
        outcome: DirectionBreakdown {
            total_cents: outcome_total,
            categories: sort_buckets(outcome_cats),
            entities: sort_buckets(outcome_ents),
        },
        net_cents: income_total - outcome_total,
    }
}

fn build_bundle(dimension: &str, items: &[(i64, String)]) -> (String, String) {
    if items.is_empty() {
        return (format!("{dimension}:unassigned"), "Unassigned".to_owned());
    }
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    let key_ids: Vec<String> = sorted.iter().map(|(id, _)| id.to_string()).collect();
    let labels: Vec<&str> = sorted.iter().map(|(_, name)| name.as_str()).collect();
    (
        format!("{dimension}:{}", key_ids.join("+")),
        labels.join(" + "),
    )
}

fn add_bucket(
    map: &mut BTreeMap<String, BreakdownBucket>,
    key: String,
    label: String,
    magnitude: i64,
) {
    let entry = map.entry(key.clone()).or_insert(BreakdownBucket {
        key,
        label,
        amount_cents: 0,
    });
    entry.amount_cents += magnitude;
}

fn sort_buckets(map: BTreeMap<String, BreakdownBucket>) -> Vec<BreakdownBucket> {
    let mut list: Vec<BreakdownBucket> = map.into_values().collect();
    list.sort_by(|a, b| {
        b.amount_cents
            .cmp(&a.amount_cents)
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.key.cmp(&b.key))
    });
    list
}

pub async fn compute_monthly_analysis(
    pool: &PgPool,
    context_id: i64,
    year: i32,
    month: i32,
) -> Result<MonthlyAnalysisReport, DbError> {
    let cash_rows = sqlx::query_as::<_, SqlInstallmentRow>(
        "SELECT 'CashTransaction'::text AS tx_type, ct.id AS tx_id, ct.cash_transaction_type, i.price, ct.price AS parent_price \
         FROM installments i \
         JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE i.installment_type = 'CashInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3",
    )
    .bind(context_id)
    .bind(year)
    .bind(month)
    .fetch_all(pool)
    .await?;

    let card_rows = sqlx::query_as::<_, SqlInstallmentRow>(
        "SELECT 'CardTransaction'::text AS tx_type, ct.id AS tx_id, NULL::text AS cash_transaction_type, i.price, ct.price AS parent_price \
         FROM installments i \
         JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         WHERE i.installment_type = 'CardInstallment' \
           AND ct.context_id = $1 AND i.year = $2 AND i.month = $3",
    )
    .bind(context_id)
    .bind(year)
    .bind(month)
    .fetch_all(pool)
    .await?;

    let mut movement_rows = Vec::new();
    for row in cash_rows.into_iter().chain(card_rows) {
        append_installment_movements(pool, &row, &mut movement_rows).await?;
    }

    Ok(aggregate_ordinary_movements(year, month, &movement_rows))
}

async fn append_installment_movements(
    pool: &PgPool,
    row: &SqlInstallmentRow,
    movement_rows: &mut Vec<OrdinaryMovementRow>,
) -> Result<(), DbError> {
    if row.tx_type == "CashTransaction"
        && matches!(
            row.cash_transaction_type.as_deref(),
            Some("CardInstallment" | "PiggyBank" | "Investment")
        )
    {
        return Ok(());
    }

    let line_items = sqlx::query_as::<_, LineItemAnalysisRow>(
        "SELECT id, price, item_kind FROM line_items \
         WHERE transactable_type = $1 AND transactable_id = $2 ORDER BY id ASC",
    )
    .bind(&row.tx_type)
    .bind(row.tx_id)
    .fetch_all(pool)
    .await?;

    if !line_items.is_empty() {
        let item_prices: Vec<i64> = line_items.iter().map(|li| i64::from(li.price)).collect();
        let allocated = allocate_installment_proportionally(
            i64::from(row.price),
            i64::from(row.parent_price),
            &item_prices,
        );
        for (li, alloc_price) in line_items.into_iter().zip(allocated) {
            let mut cats = fetch_alloc_categories(pool, "LineItem", li.id).await?;
            if li.item_kind == "discount" && cats.is_empty() {
                cats.push((0, "DISCOUNT".to_owned()));
            }
            if cats
                .iter()
                .any(|(_, name)| EXCLUDED_CATEGORY_NAMES.contains(&name.as_str()))
            {
                continue;
            }
            let ents = fetch_alloc_entities(pool, "LineItem", li.id).await?;
            movement_rows.push(OrdinaryMovementRow {
                price_cents: alloc_price,
                categories: cats,
                entities: ents,
            });
        }
        return Ok(());
    }

    let categories = fetch_alloc_categories(pool, &row.tx_type, row.tx_id).await?;
    if categories
        .iter()
        .any(|(_, name)| EXCLUDED_CATEGORY_NAMES.contains(&name.as_str()))
    {
        return Ok(());
    }
    let entities = fetch_alloc_entities(pool, &row.tx_type, row.tx_id).await?;
    movement_rows.push(OrdinaryMovementRow {
        price_cents: i64::from(row.price),
        categories,
        entities,
    });
    Ok(())
}

async fn fetch_alloc_categories(
    pool: &PgPool,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Vec<(i64, String)>, DbError> {
    sqlx::query_as(
        "SELECT c.id, c.category_name FROM category_transactions ct \
         JOIN categories c ON c.id = ct.category_id \
         WHERE ct.transactable_type = $1 AND ct.transactable_id = $2",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(pool)
    .await
    .map_err(DbError::from)
}

async fn fetch_alloc_entities(
    pool: &PgPool,
    transactable_type: &str,
    transactable_id: i64,
) -> Result<Vec<(i64, String)>, DbError> {
    sqlx::query_as(
        "SELECT e.id, e.entity_name FROM entity_transactions et \
         JOIN entities e ON e.id = et.entity_id \
         WHERE et.transactable_type = $1 AND et.transactable_id = $2",
    )
    .bind(transactable_type)
    .bind(transactable_id)
    .fetch_all(pool)
    .await
    .map_err(DbError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_income_outcome_and_net_signed_buckets() {
        let rows = vec![
            OrdinaryMovementRow {
                price_cents: 500_000,
                categories: vec![(1, "Salary".to_owned())],
                entities: vec![(10, "Employer".to_owned())],
            },
            OrdinaryMovementRow {
                price_cents: -120_000,
                categories: vec![(2, "Rent".to_owned())],
                entities: vec![],
            },
            OrdinaryMovementRow {
                price_cents: -30_000,
                categories: vec![(3, "Food".to_owned())],
                entities: vec![(11, "Supermarket".to_owned())],
            },
        ];

        let report = aggregate_ordinary_movements(2026, 12, &rows);
        assert_eq!(report.income.total_cents, 500_000);
        assert_eq!(report.outcome.total_cents, 150_000);
        assert_eq!(report.net_cents, 350_000);
        assert_eq!(report.outcome.categories[0].label, "Rent");
        assert_eq!(report.outcome.categories[0].amount_cents, 120_000);
        assert_eq!(report.outcome.entities[0].key, "entities:unassigned");
        assert_eq!(report.outcome.entities[1].key, "entities:11");
    }
}
