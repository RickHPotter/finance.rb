use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;

use crate::access_key::AccessKey;

type HmacSha256 = Hmac<Sha256>;

const TOKEN_DOMAIN_SEPARATOR: &str = "fiscal-receipt-identity:";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdentityTokenError {
    #[error("invalid fiscal access key")]
    InvalidAccessKey,
    #[error("invalid fiscal identity token")]
    InvalidToken,
}

#[derive(Debug, Serialize, Deserialize)]
struct IdentityClaims {
    user_id: i64,
    access_key: String,
}

fn derive_mac(secret: &str) -> Result<HmacSha256, IdentityTokenError> {
    let key_material = format!("{TOKEN_DOMAIN_SEPARATOR}{secret}");
    HmacSha256::new_from_slice(key_material.as_bytes())
        .map_err(|_| IdentityTokenError::InvalidToken)
}

pub fn issue_identity_token(
    secret: &str,
    user_id: i64,
    access_key: &str,
) -> Result<String, IdentityTokenError> {
    let key = AccessKey::parse(access_key).map_err(|_| IdentityTokenError::InvalidAccessKey)?;
    let payload_bytes = serde_json::to_vec(&IdentityClaims {
        user_id,
        access_key: key.as_str().to_owned(),
    })
    .map_err(|_| IdentityTokenError::InvalidToken)?;

    let mut mac = derive_mac(secret)?;
    mac.update(&payload_bytes);
    let sig = mac.finalize().into_bytes();

    Ok(format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload_bytes),
        URL_SAFE_NO_PAD.encode(sig)
    ))
}

pub fn verify_identity_token(
    secret: &str,
    token: &str,
    expected_user_id: i64,
) -> Result<AccessKey, IdentityTokenError> {
    let (payload_b64, sig_b64) = token
        .trim()
        .split_once('.')
        .ok_or(IdentityTokenError::InvalidToken)?;
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| IdentityTokenError::InvalidToken)?;
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(sig_b64)
        .map_err(|_| IdentityTokenError::InvalidToken)?;

    let mut mac = derive_mac(secret)?;
    mac.update(&payload_bytes);
    mac.verify_slice(&sig_bytes)
        .map_err(|_| IdentityTokenError::InvalidToken)?;

    let claims: IdentityClaims =
        serde_json::from_slice(&payload_bytes).map_err(|_| IdentityTokenError::InvalidToken)?;
    if claims.user_id != expected_user_id {
        return Err(IdentityTokenError::InvalidToken);
    }
    AccessKey::parse(&claims.access_key).map_err(|_| IdentityTokenError::InvalidToken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_and_verifies_user_scoped_fiscal_identity_tokens() {
        let key = "52010100000000000000550010000000011000000014";
        let token = issue_identity_token("super-secret", 42, key).expect("issue token");

        let verified = verify_identity_token("super-secret", &token, 42).expect("verify");
        assert_eq!(verified.as_str(), key);

        assert_eq!(
            verify_identity_token("super-secret", &token, 99),
            Err(IdentityTokenError::InvalidToken)
        );
        assert_eq!(
            verify_identity_token("wrong-secret", &token, 42),
            Err(IdentityTokenError::InvalidToken)
        );
    }
}
