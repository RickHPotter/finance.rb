use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::draft::FiscalDraft;
use crate::ocr::parser::OcrReceiptDraft;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ComparisonStatus {
    Match,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldComparison {
    pub field: String,
    pub structured: String,
    pub ocr: String,
    pub status: ComparisonStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceComparisonReport {
    pub comparisons: Vec<FieldComparison>,
    pub review_required: bool,
    #[ts(type = "number | null")]
    pub ocr_total_cents: Option<i64>,
    pub ocr_issuer: Option<String>,
    #[ts(type = "number")]
    pub ocr_item_count: usize,
}

fn normalize_alpha(raw: &str) -> String {
    raw.to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

#[must_use]
pub fn compare_structured_and_ocr(
    structured: &FiscalDraft,
    ocr_draft: &OcrReceiptDraft,
) -> (FiscalDraft, SourceComparisonReport) {
    let ocr_fiscal = ocr_draft.to_fiscal_draft();
    let mut comparisons = Vec::new();

    if let Some(ocr_total) = ocr_draft.total_cents {
        let status = if structured.total_cents == ocr_total {
            ComparisonStatus::Match
        } else {
            ComparisonStatus::Conflict
        };
        comparisons.push(FieldComparison {
            field: "total_cents".to_owned(),
            structured: structured.total_cents.to_string(),
            ocr: ocr_total.to_string(),
            status,
        });
    }

    if let (Some(sk), Some(ok)) = (&structured.access_key, &ocr_draft.access_key) {
        let status = if sk == ok {
            ComparisonStatus::Match
        } else {
            ComparisonStatus::Conflict
        };
        comparisons.push(FieldComparison {
            field: "access_key".to_owned(),
            structured: sk.clone(),
            ocr: ok.clone(),
            status,
        });
    }

    if let (Some(si), Some(oi)) = (&structured.issuer, &ocr_draft.issuer) {
        let left = normalize_alpha(si);
        let right = normalize_alpha(oi);
        let matches = !left.is_empty()
            && !right.is_empty()
            && (left == right || left.contains(&right) || right.contains(&left));
        comparisons.push(FieldComparison {
            field: "issuer".to_owned(),
            structured: si.clone(),
            ocr: oi.clone(),
            status: if matches {
                ComparisonStatus::Match
            } else {
                ComparisonStatus::Conflict
            },
        });
    }

    let struct_items = structured.items.len();
    let ocr_items = ocr_draft.items.len();
    comparisons.push(FieldComparison {
        field: "item_count".to_owned(),
        structured: struct_items.to_string(),
        ocr: ocr_items.to_string(),
        status: if struct_items == ocr_items {
            ComparisonStatus::Match
        } else {
            ComparisonStatus::Conflict
        },
    });

    let review_required = comparisons
        .iter()
        .any(|c| c.status == ComparisonStatus::Conflict);

    let merged = FiscalDraft {
        access_key: structured
            .access_key
            .clone()
            .or_else(|| ocr_fiscal.access_key.clone()),
        issuer: structured.issuer.clone().or_else(|| ocr_fiscal.issuer.clone()),
        issued_at: structured
            .issued_at
            .clone()
            .or_else(|| ocr_fiscal.issued_at.clone()),
        total_cents: structured.total_cents,
        items: if structured.items.is_empty() {
            ocr_fiscal.items
        } else {
            structured.items.clone()
        },
        source: structured.source.clone(),
        fiscal_details: structured.fiscal_details.clone(),
        discount_cents: structured.discount_cents,
        freight_cents: structured.freight_cents,
    };

    let report = SourceComparisonReport {
        comparisons,
        review_required,
        ocr_total_cents: ocr_draft.total_cents,
        ocr_issuer: ocr_draft.issuer.clone(),
        ocr_item_count: ocr_items,
    };
    (merged, report)
}
