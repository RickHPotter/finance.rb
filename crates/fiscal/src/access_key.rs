use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const ACCESS_KEY_LENGTH: usize = 44;
pub const SUPPORTED_FISCAL_MODELS: &[&str] = &["55", "65"];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AccessKeyError {
    #[error("fiscal access key must be 44 digits with supported model 55/65 and valid check digit")]
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessKey(String);

impl AccessKey {
    #[must_use]
    pub fn normalize(raw: &str) -> String {
        raw.chars().filter(|c| !c.is_whitespace()).collect()
    }

    pub fn parse(raw: &str) -> Result<Self, AccessKeyError> {
        let normalized = Self::normalize(raw);
        let candidate = Self(normalized);
        if candidate.is_valid() {
            Ok(candidate)
        } else {
            Err(AccessKeyError::Invalid)
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self.0.len() != ACCESS_KEY_LENGTH || !self.0.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if !SUPPORTED_FISCAL_MODELS.contains(&self.model()) {
            return false;
        }
        let expected = compute_mod11_check_digit(&self.0[..ACCESS_KEY_LENGTH - 1]);
        let actual = u32::from(self.0.as_bytes()[ACCESS_KEY_LENGTH - 1] - b'0');
        expected == actual
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn state_code(&self) -> &str {
        &self.0[0..2]
    }

    #[must_use]
    pub fn model(&self) -> &str {
        &self.0[20..22]
    }
}

#[must_use]
pub fn compute_mod11_check_digit(first_43: &str) -> u32 {
    let weighted_sum: u32 = first_43
        .bytes()
        .rev()
        .enumerate()
        .map(|(idx, byte)| {
            let digit = u32::from(byte - b'0');
            let weight = u32::try_from((idx % 8) + 2).unwrap_or(2);
            digit * weight
        })
        .sum();
    let remainder = weighted_sum % 11;
    if remainder < 2 { 0 } else { 11 - remainder }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_44_digit_keys_with_whitespace_and_models_55_65() {
        let key_55 = "52010100000000000000550010000000011000000014";
        let spaced = "5201 0100 0000 0000 0000 5500 1000 0000 0110 0000 0014";
        let parsed = AccessKey::parse(spaced).expect("valid model 55");
        assert_eq!(parsed.as_str(), key_55);
        assert_eq!(parsed.state_code(), "52");
        assert_eq!(parsed.model(), "55");

        let key_65 = "52010100000000000000650010000000011000000017";
        let parsed_65 = AccessKey::parse(key_65).expect("valid model 65");
        assert_eq!(parsed_65.model(), "65");

        // Bad check digit
        assert!(AccessKey::parse("52010100000000000000550010000000011000000019").is_err());
        // Unsupported model 57 (CT-e) with valid check digit
        let base_57 = "5201010000000000000057001000000001100000001";
        let cd = compute_mod11_check_digit(base_57);
        assert!(AccessKey::parse(&format!("{base_57}{cd}")).is_err());
    }
}
