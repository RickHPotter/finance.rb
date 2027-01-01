use chrono::NaiveDateTime;
use regex::Regex;
use serde_json::json;
use std::sync::OnceLock;
use thiserror::Error;

use crate::access_key::AccessKey;
use crate::draft::{FiscalDraft, FiscalDraftItem};
use crate::ocr::parse_brazilian_price_cents;

pub const MAX_SEFAZ_ITEMS: usize = 500;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SefazParseError {
    #[error("Parana NFC-e lookup requires a valid model 65 key")]
    ParanaKeyInvalid,
    #[error("Parana lookup supports only state code 41")]
    ParanaStateOnly,
    #[error("SEFAZ response is unreadable or lacks receipt details")]
    Unreadable,
    #[error("SEFAZ response returned a different access key")]
    DifferentReceipt,
    #[error("receipt contains more than 500 items")]
    TooManyItems,
}

impl SefazParseError {
    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::ParanaKeyInvalid => "pr_key_invalid",
            Self::ParanaStateOnly => "pr_only",
            Self::Unreadable => "receipt_unreadable",
            Self::DifferentReceipt => "different_receipt",
            Self::TooManyItems => "too_many_items",
        }
    }
}

fn tag_strip_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[^>]+>").expect("tag strip regex"))
}

fn tr_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").expect("tr regex"))
}

fn tab_result_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<table\b[^>]*id=["']tabResult["'][^>]*>(.*?)</table>"#)
            .expect("tabResult regex")
    })
}

fn linha_total_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?is)<div\b[^>]*id=["']linhaTotal["'][^>]*>.*?<label\b[^>]*>(.*?)</label>.*?class=["'][^"']*totalNumb[^"']*["'][^>]*>(.*?)</span>"#,
        )
        .expect("linhaTotal regex")
    })
}

fn emission_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)Emiss[aã]o:\s*(\d{2}/\d{2}/\d{4}\s+\d{2}:\d{2}:\d{2})")
            .expect("emission regex")
    })
}

fn collapse_ws(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];
        let Some(semi_idx) = after_amp.find(';') else {
            out.push('&');
            rest = after_amp;
            continue;
        };
        let entity = &after_amp[..semi_idx];
        let replacement = match entity {
            "amp" => Some("&"),
            "lt" => Some("<"),
            "gt" => Some(">"),
            "quot" => Some("\""),
            "apos" | "#39" => Some("'"),
            "nbsp" => Some(" "),
            "atilde" => Some("ã"),
            "Atilde" => Some("Ã"),
            "otilde" => Some("õ"),
            "Otilde" => Some("Õ"),
            "ccedil" => Some("ç"),
            "Ccedil" => Some("Ç"),
            "aacute" => Some("á"),
            "Aacute" => Some("Á"),
            "eacute" => Some("é"),
            "Eacute" => Some("É"),
            "iacute" => Some("í"),
            "Iacute" => Some("Í"),
            "oacute" => Some("ó"),
            "Oacute" => Some("Ó"),
            "uacute" => Some("ú"),
            "Uacute" => Some("Ú"),
            "acirc" => Some("â"),
            "Acirc" => Some("Â"),
            "ecirc" => Some("ê"),
            "Ecirc" => Some("Ê"),
            "ocirc" => Some("ô"),
            "Ocirc" => Some("Ô"),
            "agrave" => Some("à"),
            "Agrave" => Some("À"),
            _ => None,
        };
        if let Some(decoded) = replacement {
            out.push_str(decoded);
            rest = &after_amp[semi_idx + 1..];
        } else {
            out.push('&');
            rest = after_amp;
        }
    }
    out.push_str(rest);
    out
}

#[must_use]
pub fn decode_sefaz_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

#[must_use]
pub fn is_valid_goias_landing(raw_html: &str, access_key: &AccessKey) -> bool {
    let expected = format!(
        "/nfeweb/sites/nfce/render/danfeNFCe?chNFe={}",
        access_key.as_str()
    );
    raw_html.contains(&expected)
}

fn strip_tags(html: &str) -> String {
    let stripped = tag_strip_regex().replace_all(html, " ");
    collapse_ws(&decode_html_entities(&stripped))
}

fn capture_class_text(fragment: &str, class_name: &str) -> Option<String> {
    let pattern = format!(
        r#"(?is)<[a-z0-9]+\b[^>]*class=["'][^"']*\b{}\b[^"']*["'][^>]*>(.*?)</[a-z0-9]+>"#,
        regex::escape(class_name)
    );
    let re = Regex::new(&pattern).ok()?;
    let inner = re.captures(fragment)?.get(1)?.as_str();
    let txt = strip_tags(inner);
    if txt.is_empty() { None } else { Some(txt) }
}

fn capture_id_text(fragment: &str, elem_id: &str) -> Option<String> {
    let pattern = format!(
        r#"(?is)<[a-z0-9]+\b[^>]*id=["']{}["'][^>]*>(.*?)</[a-z0-9]+>"#,
        regex::escape(elem_id)
    );
    let re = Regex::new(&pattern).ok()?;
    let inner = re.captures(fragment)?.get(1)?.as_str();
    let txt = strip_tags(inner);
    if txt.is_empty() { None } else { Some(txt) }
}

fn parse_emission_timestamp(html_text: &str) -> Option<String> {
    let caps = emission_regex().captures(html_text)?;
    let raw = caps.get(1)?.as_str();
    let dt = NaiveDateTime::parse_from_str(raw, "%d/%m/%Y %H:%M:%S").ok()?;
    Some(dt.format("%Y-%m-%dT%H:%M:%S").to_string())
}

#[must_use]
pub fn extract_goias_embedded_html(raw_html: &str, ctor_name: &str) -> Option<String> {
    let pattern = format!(
        r"(?s)new\s+{}\(\s*'[^']*'\s*,\s*'[^']*'\s*,\s*'((?:\\.|[^'\\])*)'\s*\)",
        regex::escape(ctor_name)
    );
    let re = Regex::new(&pattern).ok()?;
    let raw_literal = re.captures(raw_html)?.get(1)?.as_str();
    let unescaped_single = raw_literal.replace("\\'", "'");
    serde_json::from_str::<String>(&format!("\"{unescaped_single}\"")).ok()
}

pub fn parse_parana_html(access_key: &AccessKey, html: &str) -> Result<FiscalDraft, SefazParseError> {
    if !access_key.is_valid() || access_key.model() != "65" {
        return Err(SefazParseError::ParanaKeyInvalid);
    }
    if access_key.state_code() != "41" {
        return Err(SefazParseError::ParanaStateOnly);
    }

    let table_html = tab_result_regex()
        .captures(html)
        .and_then(|c| c.get(1))
        .map_or("", |m| m.as_str());
    let row_matches: Vec<&str> = tr_regex()
        .captures_iter(table_html)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
        .collect();
    if row_matches.len() > MAX_SEFAZ_ITEMS {
        return Err(SefazParseError::TooManyItems);
    }

    let total_cents = linha_total_regex()
        .captures_iter(html)
        .find(|c| {
            c.get(1)
                .is_some_and(|m| strip_tags(m.as_str()).contains("Valor a pagar"))
        })
        .and_then(|c| c.get(2))
        .and_then(|m| parse_brazilian_price_cents(&strip_tags(m.as_str())))
        .ok_or(SefazParseError::Unreadable)?;

    if row_matches.is_empty() {
        return Err(SefazParseError::Unreadable);
    }

    let amount_re = Regex::new(r"\d[\d.]*,\d{2}").map_err(|_| SefazParseError::Unreadable)?;
    let mut items = Vec::with_capacity(row_matches.len());
    for row in row_matches {
        let description = capture_class_text(row, "txtTit2").ok_or(SefazParseError::Unreadable)?;
        let cell_text = capture_class_text(row, "txtTit3").ok_or(SefazParseError::Unreadable)?;
        let amount_str = amount_re
            .find(&cell_text)
            .map(|m| m.as_str())
            .ok_or(SefazParseError::Unreadable)?;
        let price_cents =
            parse_brazilian_price_cents(amount_str).ok_or(SefazParseError::Unreadable)?;
        items.push(FiscalDraftItem {
            description: description.chars().take(255).collect(),
            price_cents,
            confidence: None,
        });
    }

    let plain = strip_tags(html);
    Ok(FiscalDraft {
        access_key: Some(access_key.as_str().to_owned()),
        issuer: capture_id_text(html, "u20"),
        issued_at: parse_emission_timestamp(&plain),
        total_cents,
        items,
        source: "sefaz_pr".to_owned(),
        fiscal_details: None,
        discount_cents: 0,
        freight_cents: 0,
    })
}

pub fn parse_goias_danfe_html(
    access_key: &AccessKey,
    raw_html: &str,
) -> Result<FiscalDraft, SefazParseError> {
    let html_owned = extract_goias_embedded_html(raw_html, "DanfeNFCe")
        .unwrap_or_else(|| raw_html.to_owned());

    if let Some(displayed) = capture_class_text(&html_owned, "chave") {
        let digits: String = displayed.chars().filter(char::is_ascii_digit).collect();
        if digits != access_key.as_str() {
            return Err(SefazParseError::DifferentReceipt);
        }
    }

    let table_html = tab_result_regex()
        .captures(&html_owned)
        .and_then(|c| c.get(1))
        .map_or("", |m| m.as_str());
    let row_matches: Vec<&str> = tr_regex()
        .captures_iter(table_html)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
        .collect();
    if row_matches.len() > MAX_SEFAZ_ITEMS {
        return Err(SefazParseError::TooManyItems);
    }
    if row_matches.is_empty() {
        return Err(SefazParseError::Unreadable);
    }

    let mut total_cents = None;
    let mut discount_cents = 0_i64;
    let mut freight_cents = 0_i64;

    for cap in linha_total_regex().captures_iter(&html_owned) {
        let label = cap.get(1).map_or_default(|m| strip_tags(m.as_str()));
        let amount_raw = cap.get(2).map_or_default(|m| strip_tags(m.as_str()));
        let Some(cents) = parse_brazilian_price_cents(&amount_raw) else {
            continue;
        };
        if label.contains("Valor a pagar") {
            total_cents = Some(cents);
        } else if label.to_ascii_lowercase().contains("descont") {
            discount_cents = cents;
        } else if label.to_ascii_lowercase().contains("frete") {
            freight_cents = cents;
        }
    }

    let payable = total_cents.ok_or(SefazParseError::Unreadable)?;
    let mut items = Vec::with_capacity(row_matches.len());
    for row in row_matches {
        let description = capture_class_text(row, "txtTit").ok_or(SefazParseError::Unreadable)?;
        let val_str = capture_class_text(row, "valor").ok_or(SefazParseError::Unreadable)?;
        let price_cents =
            parse_brazilian_price_cents(&val_str).ok_or(SefazParseError::Unreadable)?;
        items.push(FiscalDraftItem {
            description: description.chars().take(255).collect(),
            price_cents,
            confidence: None,
        });
    }

    let plain = strip_tags(&html_owned);
    Ok(FiscalDraft {
        access_key: Some(access_key.as_str().to_owned()),
        issuer: capture_id_text(&html_owned, "u20"),
        issued_at: parse_emission_timestamp(&plain),
        total_cents: payable,
        items,
        source: "sefaz_go".to_owned(),
        fiscal_details: None,
        discount_cents,
        freight_cents,
    })
}

pub fn build_goias_detail_snapshot(
    access_key: &AccessKey,
    raw_html: &str,
) -> Result<serde_json::Value, SefazParseError> {
    let markup = extract_goias_embedded_html(raw_html, "XmlNFE")
        .ok_or(SefazParseError::Unreadable)?;
    if !markup.contains(access_key.as_str()) {
        return Err(SefazParseError::Unreadable);
    }
    let plain = strip_tags(&markup);
    if plain.is_empty() {
        return Err(SefazParseError::Unreadable);
    }

    Ok(json!({
        "format": "goias-nfce-detailed-page-v1",
        "access_key": access_key.as_str(),
        "source": "sefaz_go_public_consultation",
        "note": "Derived from the public detailed HTML page; not the signed fiscal XML.",
        "text": plain,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_naruto_07_goias_discount_html_fixture() {
        let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/files/fiscal_naruto_07/goias_discount.html");
        let html = std::fs::read_to_string(fixture_path).expect("read goias_discount.html");
        let key = AccessKey::parse("52010100000000000000650010000000011000000017").expect("key");

        let draft = parse_goias_danfe_html(&key, &html).expect("parse goias discount");
        assert_eq!(draft.total_cents, 10_995);
        assert_eq!(draft.discount_cents, 1_000);
        assert_eq!(draft.items.len(), 1);
        assert_eq!(draft.items[0].description, "Produto ficticio");
        assert_eq!(draft.items[0].price_cents, 11_995);
        assert_eq!(draft.difference_cents(), 0);
    }

    #[test]
    fn parses_parana_html_and_goias_embedded_detail_snapshot() {
        let key_pr =
            AccessKey::parse("41010100000000000000650010000000011000000013").expect("pr key");
        let pr_html = r#"
            <div id="u20">MERCADO PARANA LTDA</div>
            <div>Emissão: 01/12/2026 10:15:30</div>
            <table id="tabResult">
              <tr><td class="txtTit2">Cafe Torrado</td><td class="txtTit3">Vl. Total 18,90</td></tr>
            </table>
            <div id="linhaTotal"><label>Valor a pagar R$:</label><span class="totalNumb">18,90</span></div>
        "#;
        let pr_draft = parse_parana_html(&key_pr, pr_html).expect("parse pr");
        assert_eq!(pr_draft.issuer.as_deref(), Some("MERCADO PARANA LTDA"));
        assert_eq!(pr_draft.total_cents, 1_890);
        assert_eq!(pr_draft.issued_at.as_deref(), Some("2026-12-01T10:15:30"));
        assert_eq!(pr_draft.difference_cents(), 0);

        let key_go =
            AccessKey::parse("52010100000000000000650010000000011000000017").expect("go key");
        let wrapper = format!(
            "<script>new XmlNFE('a','b','<table><tr><td>Chave {}</td></tr></table>')</script>",
            key_go.as_str()
        );
        let snap = build_goias_detail_snapshot(&key_go, &wrapper).expect("detail snapshot");
        assert_eq!(snap["format"], "goias-nfce-detailed-page-v1");
        assert_eq!(snap["access_key"], key_go.as_str());
    }

    #[test]
    fn parses_super_raio_goias_danfe_html_with_entities() {
        let key_str = "52261243017973000146650070004347911208707182";
        let key = AccessKey::parse(key_str).expect("valid key");
        let landing = format!(
            r#"<iframe class="iframe-danfe-nfce" src="/nfeweb/sites/nfce/render/danfeNFCe?chNFe={key_str}"></iframe>"#
        );
        assert!(is_valid_goias_landing(&landing, &key));
        assert!(!is_valid_goias_landing("<html>error</html>", &key));

        let inner = r#"<div id="u20">SUPER RAIO SUPERMERCADO LTDA</div>
               <table id="tabResult">
                 <tr><td><span class="txtTit">LEITE COMPLEITE 1LT INTEGRAL</span></td><td class="txtTit noWrap"><span class="valor">4,38</span></td></tr>
                 <tr><td><span class="txtTit">BATATA INGLESA KG</span></td><td class="txtTit noWrap"><span class="valor">2,96</span></td></tr>
                 <tr><td><span class="txtTit">MILHO PIPOCA KICALDO 500G</span></td><td class="txtTit noWrap"><span class="valor">2,98</span></td></tr>
               </table>
               <div id="linhaTotal"><label>Valor a pagar R$:</label><span class="totalNumb txtMax">10,32</span></div>
               <div><strong>Emiss&atilde;o: </strong>27/12/2026 17:48:12</div>
               <span class="chave">5226 1243 0179 7300 0146 6500 7000 4347 9112 0870 7182</span>"#;
        let json_escaped = serde_json::to_string(inner).expect("json escape");
        let trimmed = &json_escaped[1..json_escaped.len() - 1];
        let wrapper = format!("<script>new DanfeNFCe('a','b','{trimmed}')</script>");

        let draft = parse_goias_danfe_html(&key, &wrapper).expect("parse super raio");
        assert_eq!(draft.issuer.as_deref(), Some("SUPER RAIO SUPERMERCADO LTDA"));
        assert_eq!(draft.issued_at.as_deref(), Some("2026-12-27T17:48:12"));
        assert_eq!(draft.total_cents, 1_032);
        assert_eq!(draft.items.len(), 3);
        assert_eq!(draft.items[0].description, "LEITE COMPLEITE 1LT INTEGRAL");
        assert_eq!(draft.items[0].price_cents, 438);
        assert_eq!(draft.items[1].price_cents, 296);
        assert_eq!(draft.items[2].price_cents, 298);
        assert_eq!(draft.difference_cents(), 0);
        assert_eq!(
            decode_sefaz_bytes(&[b'C', b'a', b'f', 0xE9]),
            "Café"
        );
    }
}
