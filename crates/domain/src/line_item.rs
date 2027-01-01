use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LineItemKind {
    #[default]
    Product,
    Discount,
}

impl LineItemKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Discount => "discount",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "product" => Some(Self::Product),
            "discount" => Some(Self::Discount),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FriendNotificationIntent {
    Loan,
    Reimbursement,
}

impl FriendNotificationIntent {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Loan => "loan",
            Self::Reimbursement => "reimbursement",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "loan" => Some(Self::Loan),
            "reimbursement" => Some(Self::Reimbursement),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LineItemPlanRule<'a> {
    pub description: &'a str,
    pub item_kind: LineItemKind,
    pub price_cents: i64,
    pub has_entity: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineItemRuleError {
    EmptyDescription,
    OnlyOneDiscount,
    DiscountExpenseOnly,
    DiscountPriceMustBeNonNegative,
    DiscountEntityForbidden,
    ProductPriceSignMismatch,
    LineItemsSumMismatch,
}

pub fn validate_line_item_set(
    parent_price_cents: i64,
    items: &[LineItemPlanRule<'_>],
) -> Result<(), LineItemRuleError> {
    if items.is_empty() {
        return Ok(());
    }

    let mut discount_count = 0_usize;
    let mut sum = 0_i64;

    for item in items {
        if item.description.trim().is_empty() {
            return Err(LineItemRuleError::EmptyDescription);
        }
        match item.item_kind {
            LineItemKind::Discount => {
                discount_count += 1;
                if discount_count > 1 {
                    return Err(LineItemRuleError::OnlyOneDiscount);
                }
                if parent_price_cents > 0 {
                    return Err(LineItemRuleError::DiscountExpenseOnly);
                }
                if item.price_cents < 0 {
                    return Err(LineItemRuleError::DiscountPriceMustBeNonNegative);
                }
                if item.has_entity {
                    return Err(LineItemRuleError::DiscountEntityForbidden);
                }
            }
            LineItemKind::Product => {
                if (parent_price_cents > 0 && item.price_cents < 0)
                    || (parent_price_cents < 0 && item.price_cents > 0)
                {
                    return Err(LineItemRuleError::ProductPriceSignMismatch);
                }
            }
        }
        sum = sum.saturating_add(item.price_cents);
    }

    if sum != parent_price_cents {
        return Err(LineItemRuleError::LineItemsSumMismatch);
    }

    Ok(())
}

#[must_use]
pub fn allocate_installment_proportionally(
    installment_price: i64,
    parent_price: i64,
    item_prices: &[i64],
) -> Vec<i64> {
    if item_prices.is_empty() || parent_price == 0 {
        return vec![0; item_prices.len()];
    }

    let parent_128 = i128::from(parent_price);
    let inst_128 = i128::from(installment_price);
    let abs_parent = parent_128.abs();
    let abs_half = abs_parent / 2;
    let mut out = Vec::with_capacity(item_prices.len());
    let mut running = 0_i64;

    for (idx, &item_price) in item_prices.iter().enumerate() {
        if idx + 1 == item_prices.len() {
            out.push(installment_price - running);
        } else {
            let num = inst_128 * i128::from(item_price);
            let mag = (num.abs() + abs_half) / abs_parent;
            let quot = if (num == 0) || ((num > 0) == (parent_128 > 0)) {
                mag
            } else {
                -mag
            };
            let val = i64::try_from(quot).unwrap_or(0);
            running += val;
            out.push(val);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_product_and_discount_rules_and_sum_parity() {
        let valid = vec![
            LineItemPlanRule {
                description: "Item A",
                item_kind: LineItemKind::Product,
                price_cents: -7000,
                has_entity: false,
            },
            LineItemPlanRule {
                description: "Item B",
                item_kind: LineItemKind::Product,
                price_cents: -5000,
                has_entity: false,
            },
            LineItemPlanRule {
                description: "Promo",
                item_kind: LineItemKind::Discount,
                price_cents: 2000,
                has_entity: false,
            },
        ];
        assert!(validate_line_item_set(-10_000, &valid).is_ok());

        assert_eq!(
            validate_line_item_set(-9_000, &valid),
            Err(LineItemRuleError::LineItemsSumMismatch)
        );

        let two_discounts = vec![
            LineItemPlanRule {
                description: "A",
                item_kind: LineItemKind::Discount,
                price_cents: 500,
                has_entity: false,
            },
            LineItemPlanRule {
                description: "B",
                item_kind: LineItemKind::Discount,
                price_cents: 500,
                has_entity: false,
            },
        ];
        assert_eq!(
            validate_line_item_set(-1000, &two_discounts),
            Err(LineItemRuleError::OnlyOneDiscount)
        );
    }

    #[test]
    fn allocates_installment_proportionally_with_exact_sum() {
        let parts = allocate_installment_proportionally(-3333, -10_000, &[-7000, -5000, 2000]);
        assert_eq!(parts.iter().sum::<i64>(), -3333);
        assert_eq!(parts, vec![-2333, -1667, 667]);
    }
}
