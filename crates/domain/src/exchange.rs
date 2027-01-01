use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::money::Cents;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExchangeType {
    NonMonetary,
    Monetary,
}

impl ExchangeType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NonMonetary => "non_monetary",
            Self::Monetary => "monetary",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "non_monetary" => Some(Self::NonMonetary),
            "monetary" => Some(Self::Monetary),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExchangeBoundType {
    Standalone,
    CardBound,
}

impl ExchangeBoundType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standalone => "standalone",
            Self::CardBound => "card_bound",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "standalone" => Some(Self::Standalone),
            "card_bound" => Some(Self::CardBound),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EntityTxStatus {
    Pending,
    Finished,
}

impl EntityTxStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Finished => "finished",
        }
    }
}

/// Computes `EntityTransaction#calculated_loan_return_percentage` scaled to 4 decimal places.
#[must_use]
pub fn compute_loan_return_percentage(price_to_be_returned: Cents, parent_price: Cents) -> f64 {
    let denom = parent_price.as_i64().abs();
    if denom == 0 {
        return 0.0;
    }
    let numer = price_to_be_returned.as_i64().abs();
    // Scaled by 10_000 in integer arithmetic to round cleanly to 4 decimal places.
    let basis_points = (i128::from(numer) * 1_000_000 + i128::from(denom) / 2) / i128::from(denom);
    let clamped = i64::try_from(basis_points).unwrap_or(1_000_000);
    #[allow(clippy::cast_precision_loss)]
    let pct = (clamped as f64) / 10_000.0;
    pct
}

/// Formats `ExchangeCashTransactable#projection_description` for `card_bound` projections.
#[must_use]
pub fn format_card_bound_projection_description(
    month: i32,
    year: i32,
    entity_name: &str,
    card_name: &str,
) -> String {
    format!("[ {month:02}/{year} ] {entity_name} - {card_name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_loan_percentage_and_card_bound_description() {
        let pct = compute_loan_return_percentage(Cents::new(500), Cents::new(-2000));
        assert!((pct - 25.0).abs() < 1e-6);
        assert!((compute_loan_return_percentage(Cents::new(100), Cents::ZERO) - 0.0).abs() < 1e-9);

        assert_eq!(
            format_card_bound_projection_description(3, 2027, "Alice", "Nubank"),
            "[ 03/2027 ] Alice - Nubank"
        );
    }
}
