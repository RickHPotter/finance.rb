use thiserror::Error;
use url::Url;

use crate::access_key::AccessKey;

pub const PARANA_HOST: &str = "www.fazenda.pr.gov.br";
pub const PARANA_PATH: &str = "/nfce/qrcode";
pub const GOIAS_HOST: &str = "nfeweb.sefaz.go.gov.br";
pub const GOIAS_PATH: &str = "/nfeweb/sites/nfce/danfeNFCe";
pub const GOIAS_CONSULTATION_PREFIX: &str = "/nfeweb/sites/nfce/render/xml-consulta-completa";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedSource {
    AccessKey(AccessKey),
    GoiasUrl { url: String, access_key: AccessKey },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SourceKeyError {
    #[error("goias consultation link is not directly importable")]
    GoiasConsultationLink,
    #[error("source URL or key is invalid")]
    InvalidSource,
}

impl SourceKeyError {
    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::GoiasConsultationLink => "goias_consultation_link",
            Self::InvalidSource => "source_url_invalid",
        }
    }
}

fn is_goias_consultation_path(path: &str) -> bool {
    if path == GOIAS_CONSULTATION_PREFIX {
        return true;
    }
    let Some(suffix) = path.strip_prefix(GOIAS_CONSULTATION_PREFIX) else {
        return false;
    };
    let Some(jsess) = suffix.strip_prefix(";jsessionid=") else {
        return false;
    };
    !jsess.is_empty()
        && jsess
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

pub fn parse_fiscal_source(raw: &str) -> Result<ParsedSource, SourceKeyError> {
    let trimmed = raw.trim();
    if !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b' ')
    {
        let key = AccessKey::parse(trimmed).map_err(|_| SourceKeyError::InvalidSource)?;
        return Ok(ParsedSource::AccessKey(key));
    }

    let uri = Url::parse(trimmed).map_err(|_| SourceKeyError::InvalidSource)?;
    let scheme = uri.scheme();
    let host = uri.host_str().unwrap_or("");
    let path = uri.path();

    if scheme == "https"
        && host == GOIAS_HOST
        && uri.port_or_known_default() == Some(443)
        && uri.username().is_empty()
        && uri.password().is_none()
        && is_goias_consultation_path(path)
    {
        return Err(SourceKeyError::GoiasConsultationLink);
    }

    if (scheme == "http" || scheme == "https") && host == PARANA_HOST && path == PARANA_PATH {
        let p_val = uri
            .query_pairs()
            .find(|(k, _)| k == "p")
            .map(|(_, v)| v.into_owned())
            .ok_or(SourceKeyError::InvalidSource)?;
        let raw_key = p_val.split('|').next().unwrap_or("");
        let key = AccessKey::parse(raw_key).map_err(|_| SourceKeyError::InvalidSource)?;
        return Ok(ParsedSource::AccessKey(key));
    }

    if scheme == "https" && host == GOIAS_HOST && path == GOIAS_PATH {
        let p_val = uri
            .query_pairs()
            .find(|(k, _)| k == "p")
            .map(|(_, v)| v.into_owned())
            .ok_or(SourceKeyError::InvalidSource)?;
        let raw_key = p_val.split('|').next().unwrap_or("");
        let key = AccessKey::parse(raw_key).map_err(|_| SourceKeyError::InvalidSource)?;
        return Ok(ParsedSource::GoiasUrl {
            url: trimmed.to_owned(),
            access_key: key,
        });
    }

    Err(SourceKeyError::InvalidSource)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_keys_from_raw_digits_pr_and_go_urls_and_rejects_consultation_links() {
        let key_65 = "52010100000000000000650010000000011000000017";
        assert_eq!(
            parse_fiscal_source("5201 0100 0000 0000 0000 6500 1000 0000 0110 0000 0017")
                .expect("digits"),
            ParsedSource::AccessKey(AccessKey::parse(key_65).expect("key"))
        );

        let pr_url = format!("https://www.fazenda.pr.gov.br/nfce/qrcode?p={key_65}|3|1");
        assert_eq!(
            parse_fiscal_source(&pr_url).expect("pr url"),
            ParsedSource::AccessKey(AccessKey::parse(key_65).expect("key"))
        );

        let go_url = format!("https://nfeweb.sefaz.go.gov.br/nfeweb/sites/nfce/danfeNFCe?p={key_65}|3|1");
        assert!(matches!(
            parse_fiscal_source(&go_url).expect("go url"),
            ParsedSource::GoiasUrl { .. }
        ));

        let consultation =
            "https://nfeweb.sefaz.go.gov.br/nfeweb/sites/nfce/render/xml-consulta-completa;jsessionid=ABC_123?chNFe=1";
        assert_eq!(
            parse_fiscal_source(consultation),
            Err(SourceKeyError::GoiasConsultationLink)
        );
    }
}
