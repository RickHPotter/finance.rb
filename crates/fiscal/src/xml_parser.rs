use chrono::{DateTime, NaiveDate, NaiveDateTime};
use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::BTreeMap;
use thiserror::Error;

use crate::access_key::AccessKey;
use crate::draft::{FiscalDetails, FiscalDraft, FiscalDraftItem, FiscalItemDetails};

pub const MAX_XML_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_FISCAL_ITEMS: usize = 500;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum XmlParseError {
    #[error("fiscal XML cannot be empty or exceed 10 MiB")]
    EmptyOrTooLarge,
    #[error("DOCTYPE and ENTITY declarations are not supported")]
    DoctypeUnsupported,
    #[error("fiscal XML syntax is unreadable")]
    Unreadable,
    #[error("authorized NF-e/NFC-e XML with protocol cStat 100 or 150 is required")]
    AuthorizedXmlRequired,
    #[error("invalid fiscal access key in infNFe")]
    AccessKeyInvalid,
    #[error("document model ide/mod does not match access key model")]
    DocumentModelMismatch,
    #[error("protocol key chNFe does not match access key")]
    ProtocolKeyMismatch,
    #[error("fiscal XML must contain between 1 and 500 det rows")]
    ItemRowsMissing,
    #[error("document total vNF must be greater than zero")]
    DocumentTotalInvalid,
    #[error("item data is missing prod element")]
    ItemDataMissing,
    #[error("item description is blank or amount is invalid")]
    ItemDataInvalid,
    #[error("adjustment mismatch between item totals and ICMSTot")]
    AdjustmentMismatch,
    #[error("invalid decimal currency amount")]
    AmountValueInvalid,
}

impl XmlParseError {
    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::EmptyOrTooLarge => "xml_empty_or_large",
            Self::DoctypeUnsupported => "xml_doctype_unsupported",
            Self::Unreadable => "xml_unreadable",
            Self::AuthorizedXmlRequired => "authorized_xml_required",
            Self::AccessKeyInvalid => "access_key_invalid",
            Self::DocumentModelMismatch => "document_model_mismatch",
            Self::ProtocolKeyMismatch => "protocol_key_mismatch",
            Self::ItemRowsMissing => "item_rows_missing",
            Self::DocumentTotalInvalid => "document_total_invalid",
            Self::ItemDataMissing => "item_data_missing",
            Self::ItemDataInvalid => "item_data_invalid",
            Self::AdjustmentMismatch => "adjustment_mismatch",
            Self::AmountValueInvalid => "amount_value_invalid",
        }
    }
}

#[derive(Default)]
struct RawProd {
    c_prod: Option<String>,
    x_prod: Option<String>,
    q_com: Option<String>,
    u_com: Option<String>,
    v_un_com: Option<String>,
    v_prod: Option<String>,
    v_desc: Option<String>,
    v_frete: Option<String>,
    v_seg: Option<String>,
    v_outro: Option<String>,
}

#[derive(Default)]
struct ParsedXmlTree {
    has_inf_nfe: bool,
    has_prot_nfe: bool,
    inf_nfe_id: Option<String>,
    ide_mod: Option<String>,
    dh_emi: Option<String>,
    d_emi: Option<String>,
    emit_x_nome: Option<String>,
    c_stat: Option<String>,
    ch_nfe: Option<String>,
    icms_tot: BTreeMap<String, String>,
    dets: Vec<Option<RawProd>>,
}

fn validate_payload(xml: &str) -> Result<(), XmlParseError> {
    if xml.trim().is_empty() || xml.len() > MAX_XML_BYTES {
        return Err(XmlParseError::EmptyOrTooLarge);
    }
    let upper = xml.to_ascii_uppercase();
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err(XmlParseError::DoctypeUnsupported);
    }
    Ok(())
}

fn parse_decimal_cents(raw: &str) -> Result<i64, XmlParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(XmlParseError::AmountValueInvalid);
    }
    let (whole, frac) = match trimmed.split_once('.') {
        Some((w, f)) => {
            if f.is_empty() || f.len() > 2 || !f.bytes().all(|b| b.is_ascii_digit()) {
                return Err(XmlParseError::AmountValueInvalid);
            }
            (w, f)
        }
        None => (trimmed, ""),
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return Err(XmlParseError::AmountValueInvalid);
    }
    let whole_val: i64 = whole
        .parse()
        .map_err(|_| XmlParseError::AmountValueInvalid)?;
    let frac_val: i64 = match frac.len() {
        0 => 0,
        1 => frac
            .parse::<i64>()
            .map_err(|_| XmlParseError::AmountValueInvalid)?
            * 10,
        2 => frac
            .parse::<i64>()
            .map_err(|_| XmlParseError::AmountValueInvalid)?,
        _ => return Err(XmlParseError::AmountValueInvalid),
    };
    whole_val
        .checked_mul(100)
        .and_then(|c| c.checked_add(frac_val))
        .ok_or(XmlParseError::AmountValueInvalid)
}

fn parse_issued_at(datetime_raw: Option<&str>, date_raw: Option<&str>) -> Option<String> {
    let raw = datetime_raw.or(date_raw)?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.to_rfc3339());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S") {
        return Some(ndt.format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    if let Ok(d) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return Some(format!("{d}T00:00:00Z"));
    }
    Some(raw.to_owned())
}

fn assign_text(stack: &[String], text: &str, tree: &mut ParsedXmlTree) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let path: Vec<&str> = stack.iter().map(String::as_str).collect();
    match path.as_slice() {
        ["nfeProc", "NFe", "infNFe", "ide", "mod"] => tree.ide_mod = Some(trimmed.to_owned()),
        ["nfeProc", "NFe", "infNFe", "ide", "dhEmi"] => tree.dh_emi = Some(trimmed.to_owned()),
        ["nfeProc", "NFe", "infNFe", "ide", "dEmi"] => tree.d_emi = Some(trimmed.to_owned()),
        ["nfeProc", "NFe", "infNFe", "emit", "xNome"] => {
            tree.emit_x_nome = Some(trimmed.to_owned());
        }
        ["nfeProc", "protNFe", "infProt", "cStat"] => tree.c_stat = Some(trimmed.to_owned()),
        ["nfeProc", "protNFe", "infProt", "chNFe"] => tree.ch_nfe = Some(trimmed.to_owned()),
        ["nfeProc", "NFe", "infNFe", "total", "ICMSTot", field]
            if matches!(
                *field,
                "vProd" | "vDesc" | "vFrete" | "vSeg" | "vOutro" | "vNF"
            ) =>
        {
            tree.icms_tot.insert((*field).to_owned(), trimmed.to_owned());
        }
        ["nfeProc", "NFe", "infNFe", "det", "prod", field] => {
            if let Some(Some(prod)) = tree.dets.last_mut() {
                match *field {
                    "cProd" => prod.c_prod = Some(trimmed.to_owned()),
                    "xProd" => prod.x_prod = Some(trimmed.to_owned()),
                    "qCom" => prod.q_com = Some(trimmed.to_owned()),
                    "uCom" => prod.u_com = Some(trimmed.to_owned()),
                    "vUnCom" => prod.v_un_com = Some(trimmed.to_owned()),
                    "vProd" => prod.v_prod = Some(trimmed.to_owned()),
                    "vDesc" => prod.v_desc = Some(trimmed.to_owned()),
                    "vFrete" => prod.v_frete = Some(trimmed.to_owned()),
                    "vSeg" => prod.v_seg = Some(trimmed.to_owned()),
                    "vOutro" => prod.v_outro = Some(trimmed.to_owned()),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn read_xml_tree(xml: &str) -> Result<ParsedXmlTree, XmlParseError> {
    let mut reader = Reader::from_str(xml);
    let mut tree = ParsedXmlTree::default();
    let mut stack: Vec<String> = Vec::new();
    let mut current_text = String::new();

    loop {
        match reader.read_event().map_err(|_| XmlParseError::Unreadable)? {
            Event::Start(ev) => {
                let local = String::from_utf8_lossy(ev.local_name().as_ref()).into_owned();
                stack.push(local);
                current_text.clear();

                let path: Vec<&str> = stack.iter().map(String::as_str).collect();
                if path == ["nfeProc", "NFe", "infNFe"] {
                    tree.has_inf_nfe = true;
                    for attr in ev.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"Id" {
                            let val = String::from_utf8_lossy(&attr.value).into_owned();
                            tree.inf_nfe_id = Some(val);
                        }
                    }
                } else if path == ["nfeProc", "protNFe", "infProt"] {
                    tree.has_prot_nfe = true;
                } else if path == ["nfeProc", "NFe", "infNFe", "det"] {
                    tree.dets.push(None);
                } else if path == ["nfeProc", "NFe", "infNFe", "det", "prod"]
                    && let Some(slot) = tree.dets.last_mut()
                {
                    *slot = Some(RawProd::default());
                }
            }
            Event::Text(ev) => {
                let txt = ev
                    .unescape()
                    .map_err(|_| XmlParseError::Unreadable)?
                    .into_owned();
                current_text.push_str(&txt);
            }
            Event::CData(ev) => {
                current_text.push_str(&String::from_utf8_lossy(&ev));
            }
            Event::End(_) => {
                assign_text(&stack, &current_text, &mut tree);
                current_text.clear();
                stack.pop();
            }
            Event::Empty(ev) => {
                let local = String::from_utf8_lossy(ev.local_name().as_ref()).into_owned();
                stack.push(local);
                if stack.iter().map(String::as_str).collect::<Vec<_>>()
                    == ["nfeProc", "NFe", "infNFe", "det"]
                {
                    tree.dets.push(None);
                }
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(tree)
}

fn validate_authorized_key(tree: &ParsedXmlTree) -> Result<AccessKey, XmlParseError> {
    if !tree.has_inf_nfe || !tree.has_prot_nfe {
        return Err(XmlParseError::AuthorizedXmlRequired);
    }
    let c_stat = tree.c_stat.as_deref().unwrap_or("");
    if !matches!(c_stat, "100" | "150") {
        return Err(XmlParseError::AuthorizedXmlRequired);
    }

    let raw_id = tree.inf_nfe_id.as_deref().unwrap_or("");
    let stripped = raw_id.strip_prefix("NFe").unwrap_or(raw_id);
    let key = AccessKey::parse(stripped).map_err(|_| XmlParseError::AccessKeyInvalid)?;

    if tree.ide_mod.as_deref().unwrap_or("") != key.model() {
        return Err(XmlParseError::DocumentModelMismatch);
    }

    let protocol_key = tree.ch_nfe.as_deref().unwrap_or("").trim();
    if (key.model() == "55" && protocol_key.is_empty())
        || (!protocol_key.is_empty() && protocol_key != key.as_str())
    {
        return Err(XmlParseError::ProtocolKeyMismatch);
    }

    Ok(key)
}

fn convert_amounts<'a, I>(entries: I) -> Result<BTreeMap<String, i64>, XmlParseError>
where
    I: IntoIterator<Item = (&'static str, Option<&'a str>)>,
{
    let mut out = BTreeMap::new();
    for (name, val) in entries {
        if let Some(raw) = val {
            out.insert(name.to_owned(), parse_decimal_cents(raw)?);
        }
    }
    Ok(out)
}

fn resolve_adjustment(details: &FiscalDetails, field: &str) -> Result<i64, XmlParseError> {
    let mut item_sum = 0_i64;
    let mut any_item_amount = false;
    for item in &details.items {
        if let Some(amt) = item.amounts.get(field) {
            item_sum += *amt;
            any_item_amount = true;
        }
    }

    match (details.document_totals.get(field).copied(), any_item_amount) {
        (Some(doc_amt), true) if doc_amt != item_sum => Err(XmlParseError::AdjustmentMismatch),
        (Some(doc_amt), _) => Ok(doc_amt),
        (None, true) => Ok(item_sum),
        (None, false) => Ok(0),
    }
}

pub fn parse_fiscal_xml(xml: &str) -> Result<FiscalDraft, XmlParseError> {
    validate_payload(xml)?;
    let tree = read_xml_tree(xml)?;
    let key = validate_authorized_key(&tree)?;

    if tree.dets.is_empty() || tree.dets.len() > MAX_FISCAL_ITEMS {
        return Err(XmlParseError::ItemRowsMissing);
    }

    let total_raw = tree.icms_tot.get("vNF").map_or("", String::as_str);
    let total_cents = parse_decimal_cents(total_raw)?;
    if total_cents <= 0 {
        return Err(XmlParseError::DocumentTotalInvalid);
    }

    let document_totals = convert_amounts(
        ["vProd", "vDesc", "vFrete", "vSeg", "vOutro", "vNF"]
            .into_iter()
            .map(|f| (f, tree.icms_tot.get(f).map(String::as_str))),
    )?;

    let mut items = Vec::with_capacity(tree.dets.len());
    let mut item_details = Vec::with_capacity(tree.dets.len());

    for det in &tree.dets {
        let prod = det.as_ref().ok_or(XmlParseError::ItemDataMissing)?;
        let raw_desc = prod
            .x_prod
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(XmlParseError::ItemDataInvalid)?;
        let price_cents = parse_decimal_cents(prod.v_prod.as_deref().unwrap_or(""))?;
        if price_cents < 0 {
            return Err(XmlParseError::ItemDataInvalid);
        }

        let description: String = raw_desc.chars().take(255).collect();
        items.push(FiscalDraftItem {
            description,
            price_cents,
            confidence: None,
        });

        let amounts = convert_amounts([
            ("vProd", prod.v_prod.as_deref()),
            ("vDesc", prod.v_desc.as_deref()),
            ("vFrete", prod.v_frete.as_deref()),
            ("vSeg", prod.v_seg.as_deref()),
            ("vOutro", prod.v_outro.as_deref()),
        ])?;
        item_details.push(FiscalItemDetails {
            product_code: prod.c_prod.clone(),
            quantity: prod.q_com.clone(),
            unit: prod.u_com.clone(),
            unit_price: prod.v_un_com.clone(),
            amounts,
        });
    }

    let details = FiscalDetails {
        model: tree.ide_mod.clone(),
        document_totals,
        items: item_details,
    };
    let discount_cents = resolve_adjustment(&details, "vDesc")?;
    let freight_cents = resolve_adjustment(&details, "vFrete")?;

    Ok(FiscalDraft {
        access_key: Some(key.as_str().to_owned()),
        issuer: tree.emit_x_nome,
        issued_at: parse_issued_at(tree.dh_emi.as_deref(), tree.d_emi.as_deref()),
        total_cents,
        items,
        source: "xml".to_owned(),
        fiscal_details: Some(details),
        discount_cents,
        freight_cents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/files/fiscal_naruto_07")
            .join(name);
        std::fs::read_to_string(&path).expect("read fixture xml")
    }

    #[test]
    fn parses_naruto_07_xml_fixtures_with_exact_difference_and_adjustments() {
        let ordinary = parse_fiscal_xml(&fixture("ordinary_55.xml")).expect("ordinary");
        assert_eq!(ordinary.total_cents, 10_000);
        assert_eq!(ordinary.difference_cents(), 0);
        assert_eq!(ordinary.issuer.as_deref(), Some("EXEMPLO FICTICIO"));

        let discount_55 = parse_fiscal_xml(&fixture("discount_55.xml")).expect("discount 55");
        assert_eq!(discount_55.total_cents, 10_995);
        assert_eq!(discount_55.discount_cents, 1_000);
        assert_eq!(discount_55.difference_cents(), 0);

        let discount_65 = parse_fiscal_xml(&fixture("discount_65.xml")).expect("discount 65");
        assert_eq!(
            discount_65
                .fiscal_details
                .as_ref()
                .and_then(|d| d.model.as_deref()),
            Some("65")
        );
        assert_eq!(discount_65.difference_cents(), 0);

        let freight = parse_fiscal_xml(&fixture("freight_55.xml")).expect("freight");
        assert_eq!(freight.total_cents, 10_800);
        assert_eq!(freight.freight_cents, 800);
        assert_eq!(freight.difference_cents(), 0);

        let unresolved = parse_fiscal_xml(&fixture("unresolved_55.xml")).expect("unresolved");
        assert_eq!(unresolved.total_cents, 10_300);
        assert_eq!(unresolved.difference_cents(), 300);
    }

    #[test]
    fn rejects_doctype_and_unauthorized_or_mismatched_xml() {
        let dtd = "<!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><nfeProc/>";
        assert_eq!(parse_fiscal_xml(dtd), Err(XmlParseError::DoctypeUnsupported));

        let unauth = fixture("ordinary_55.xml").replace("<cStat>100</cStat>", "<cStat>101</cStat>");
        assert_eq!(
            parse_fiscal_xml(&unauth),
            Err(XmlParseError::AuthorizedXmlRequired)
        );

        let mismatch_adj = fixture("discount_55.xml")
            .replace("<ICMSTot><vProd>119.95</vProd><vDesc>10.00</vDesc>", "<ICMSTot><vProd>119.95</vProd><vDesc>5.00</vDesc>");
        assert_eq!(
            parse_fiscal_xml(&mismatch_adj),
            Err(XmlParseError::AdjustmentMismatch)
        );
    }
}
