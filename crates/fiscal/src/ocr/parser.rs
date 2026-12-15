use chrono::NaiveDateTime;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use ts_rs::TS;

use crate::access_key::AccessKey;
use crate::draft::{FiscalDraft, FiscalDraftItem};
use crate::ocr::extractor::OcrOutput;

pub const CONFIDENCE_HIGH_THRESHOLD: f64 = 85.0;
pub const CONFIDENCE_MEDIUM_THRESHOLD: f64 = 60.0;
const ISSUER_STOP_WORDS: &[&str] = &["CNPJ", "CPF", "CUPOM", "FISCAL", "DATA", "TOTAL", "CHAVE"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConfidenceLevel {
    High,
    Medium,
    Low,
}

impl ConfidenceLevel {
    #[must_use]
    pub fn from_score(score: f64) -> Self {
        if score >= CONFIDENCE_HIGH_THRESHOLD {
            Self::High
        } else if score >= CONFIDENCE_MEDIUM_THRESHOLD {
            Self::Medium
        } else {
            Self::Low
        }
    }

    #[must_use]
    pub const fn weight(self) -> i64 {
        match self {
            Self::High => 95,
            Self::Medium => 75,
            Self::Low => 40,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OcrItemSnapshot {
    pub description: String,
    #[ts(type = "number")]
    pub price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrParsedItem {
    pub description: String,
    pub price_cents: i64,
    pub confidence: ConfidenceLevel,
    pub ocr_original: OcrItemSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OcrFieldConfidences {
    pub items: ConfidenceLevel,
    pub total: ConfidenceLevel,
    pub issuer: ConfidenceLevel,
    pub issued_at: ConfidenceLevel,
    pub access_key: ConfidenceLevel,
    pub items_missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrReceiptDraft {
    pub issuer: Option<String>,
    pub issued_at: Option<String>,
    pub total_cents: Option<i64>,
    pub items: Vec<OcrParsedItem>,
    pub access_key: Option<String>,
    pub field_confidences: OcrFieldConfidences,
    pub source_engine: String,
    pub processing_ms: u64,
}

impl OcrReceiptDraft {
    #[must_use]
    pub fn items_total_cents(&self) -> i64 {
        self.items.iter().map(|i| i.price_cents).sum()
    }

    #[must_use]
    pub fn to_fiscal_draft(&self) -> FiscalDraft {
        FiscalDraft {
            access_key: self.access_key.clone(),
            issuer: self.issuer.clone(),
            issued_at: self.issued_at.clone(),
            total_cents: self.total_cents.unwrap_or_else(|| self.items_total_cents()),
            items: self
                .items
                .iter()
                .map(|i| FiscalDraftItem {
                    description: i.description.clone(),
                    price_cents: i.price_cents,
                    confidence: Some(match i.confidence {
                        ConfidenceLevel::High => "high".to_owned(),
                        ConfidenceLevel::Medium => "medium".to_owned(),
                        ConfidenceLevel::Low => "low".to_owned(),
                    }),
                })
                .collect(),
            source: "ocr".to_owned(),
            fiscal_details: None,
            discount_cents: 0,
            freight_cents: 0,
        }
    }
}

fn item_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^\s*(?:\d+\s+)?(.+?)\s+(\d+)\s+(\d{1,3}(?:[.,]\d{2})?)\s+(\d{1,6}(?:[.,]\d{2})?)\s*$",
        )
        .expect("valid item regex")
    })
}

fn simple_item_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*(?:\d+\s+)?(.+?)\s+(\d{1,6}[.,]\d{2})\s*$").expect("valid simple regex")
    })
}

fn total_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:TOTAL|VALOR\s*TOTAL)\b.*?(\d{1,3}(?:\.\d{3})*,\d{2}|\d+[.,]\d{2})")
            .expect("valid total regex")
    })
}

fn date_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(\d{2}/\d{2}/\d{4})\s+(\d{2}:\d{2}(?::\d{2})?)").expect("valid date regex")
    })
}

fn access_key_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:\d\s*){44}").expect("valid key regex"))
}

fn header_zone_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\bDESCRI[CÇ][AÃ]O\b|\bQTD\b.*\bVL").expect("valid zone header regex")
    })
}

fn stop_section_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:VALOR\s+)?TOTAL\b|^\s*(?:DINHEIRO|CARTAO|CREDITO|DEBITO|PIX)\b")
            .expect("valid stop section regex")
    })
}

#[must_use]
pub fn parse_brazilian_price_cents(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = if trimmed.contains(',') {
        trimmed.replace('.', "").replace(',', ".")
    } else {
        trimmed.to_owned()
    };
    let (whole, frac) = match normalized.split_once('.') {
        Some((w, f)) if f.len() == 2 => (w, f),
        Some((w, f)) if f.len() == 1 => (w, f),
        None => (normalized.as_str(), ""),
        _ => return None,
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let whole_val: i64 = whole.parse().ok()?;
    let frac_val: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        2 => frac.parse::<i64>().ok()?,
        _ => return None,
    };
    whole_val.checked_mul(100)?.checked_add(frac_val)
}

fn build_parsed_item(raw_desc: &str, price_cents: i64, score: f64) -> Option<OcrParsedItem> {
    let desc: String = raw_desc.trim().chars().take(255).collect();
    if desc.is_empty() {
        return None;
    }
    Some(OcrParsedItem {
        description: desc.clone(),
        price_cents,
        confidence: ConfidenceLevel::from_score(score),
        ocr_original: OcrItemSnapshot {
            description: desc,
            price_cents,
        },
    })
}

fn parse_item_line(text: &str, score: f64, in_item_zone: bool) -> Option<OcrParsedItem> {
    if let Some(caps) = item_pattern().captures(text)
        && let (Some(desc), Some(price_str)) = (caps.get(1), caps.get(4))
        && let Some(cents) = parse_brazilian_price_cents(price_str.as_str())
    {
        return build_parsed_item(desc.as_str(), cents, score);
    }

    if let Some(caps) = simple_item_pattern().captures(text)
        && let (Some(desc), Some(price_str)) = (caps.get(1), caps.get(2))
        && let Some(cents) = parse_brazilian_price_cents(price_str.as_str())
    {
        return build_parsed_item(desc.as_str(), cents, score);
    }

    if in_item_zone && text.len() > 5 {
        let trail = Regex::new(r"(\d{1,6}[.,]\d{2})\s*$").ok()?;
        if let Some(caps) = trail.captures(text)
            && let Some(price_m) = caps.get(1)
            && let Some(cents) = parse_brazilian_price_cents(price_m.as_str())
        {
            let without_price = text[..caps.get(0)?.start()].trim();
            return build_parsed_item(without_price, cents, score);
        }
    }
    None
}

fn extract_issuer(output: &OcrOutput) -> Option<String> {
    for line in output.lines.iter().take(5) {
        let trimmed = line.text.trim();
        if trimmed.len() < 3 {
            continue;
        }
        if trimmed
            .chars()
            .all(|c| matches!(c, '=' | '-' | '*' | '#') || c.is_whitespace())
        {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if ISSUER_STOP_WORDS.iter().any(|w| upper.starts_with(w)) {
            continue;
        }
        if trimmed.starts_with(|c: char| c.is_ascii_digit() || c == '#' || c == '*') {
            continue;
        }
        return Some(trimmed.chars().take(255).collect());
    }
    None
}

fn extract_issued_at(output: &OcrOutput) -> Option<String> {
    for line in &output.lines {
        if let Some(caps) = date_pattern().captures(&line.text) {
            let joined = format!("{} {}", &caps[1], &caps[2]);
            if let Ok(dt) = NaiveDateTime::parse_from_str(&joined, "%d/%m/%Y %H:%M:%S") {
                return Some(dt.format("%Y-%m-%dT%H:%M:%S").to_string());
            }
            if let Ok(dt) = NaiveDateTime::parse_from_str(&joined, "%d/%m/%Y %H:%M") {
                return Some(dt.format("%Y-%m-%dT%H:%M:%S").to_string());
            }
        }
    }
    None
}

#[must_use]
pub fn parse_ocr_receipt(output: &OcrOutput) -> OcrReceiptDraft {
    let mut items = Vec::new();
    let mut item_zone = false;

    for line in &output.lines {
        let trimmed = line.text.trim();
        if header_zone_regex().is_match(trimmed) {
            item_zone = true;
            continue;
        }
        if stop_section_regex().is_match(trimmed) {
            break;
        }
        if let Some(item) = parse_item_line(trimmed, line.confidence, item_zone) {
            items.push(item);
        }
    }

    let total_cents = output
        .lines
        .iter()
        .find_map(|line| {
            total_pattern()
                .captures(&line.text)
                .and_then(|c| c.get(1))
                .and_then(|m| parse_brazilian_price_cents(m.as_str()))
        });
    let issuer = extract_issuer(output);
    let issued_at = extract_issued_at(output);
    let access_key = access_key_pattern().find_iter(&output.raw_text).find_map(|m| {
        let digits: String = m.as_str().chars().filter(char::is_ascii_digit).collect();
        AccessKey::parse(&digits).ok().map(|k| k.as_str().to_owned())
    });

    let items_missing = items.is_empty();
    let items_conf = if items_missing {
        ConfidenceLevel::Low
    } else {
        let total_w: i64 = items.iter().map(|i| i.confidence.weight()).sum();
        let count = i64::try_from(items.len()).unwrap_or(1);
        ConfidenceLevel::from_score(f64::from(i32::try_from(total_w / count).unwrap_or(40)))
    };

    let field_confidences = OcrFieldConfidences {
        items: items_conf,
        total: if total_cents.is_some() {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Low
        },
        issuer: if issuer.is_some() {
            ConfidenceLevel::Medium
        } else {
            ConfidenceLevel::Low
        },
        issued_at: if issued_at.is_some() {
            ConfidenceLevel::High
        } else {
            ConfidenceLevel::Low
        },
        access_key: if access_key.is_some() {
            ConfidenceLevel::Medium
        } else {
            ConfidenceLevel::Low
        },
        items_missing,
    };

    OcrReceiptDraft {
        issuer,
        issued_at,
        total_cents,
        items,
        access_key,
        field_confidences,
        source_engine: output.engine.clone(),
        processing_ms: output.processing_ms,
    }
}
