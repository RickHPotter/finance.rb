use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FiscalDraftItem {
    pub description: String,
    #[ts(type = "number")]
    pub price_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub confidence: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FiscalItemDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub product_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub quantity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit_price: Option<String>,
    #[ts(type = "Record<string, number>")]
    pub amounts: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FiscalDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    #[ts(type = "Record<string, number>")]
    pub document_totals: BTreeMap<String, i64>,
    pub items: Vec<FiscalItemDetails>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiscalDraft {
    pub access_key: Option<String>,
    pub issuer: Option<String>,
    pub issued_at: Option<String>,
    pub total_cents: i64,
    pub items: Vec<FiscalDraftItem>,
    pub source: String,
    pub fiscal_details: Option<FiscalDetails>,
    pub discount_cents: i64,
    pub freight_cents: i64,
}

impl FiscalDraft {
    #[must_use]
    pub fn difference_cents(&self) -> i64 {
        let items_sum: i64 = self.items.iter().map(|i| i.price_cents).sum();
        self.total_cents - items_sum + self.discount_cents - self.freight_cents
    }
}
