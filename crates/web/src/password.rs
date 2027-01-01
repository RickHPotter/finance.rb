use tokio::task;

/// Verifies a plaintext password against a Rails Devise `bcrypt` digest (`$2a$`, `$2b$`, `$2y$`).
///
/// Returns `false` for malformed or empty hashes instead of surfacing internal bcrypt errors.
#[must_use]
pub fn verify_devise_bcrypt(password: &str, encrypted_password: &str) -> bool {
    if password.is_empty() || encrypted_password.is_empty() {
        return false;
    }
    bcrypt::verify(password, encrypted_password).unwrap_or(false)
}

pub async fn verify_devise_bcrypt_async(
    password: String,
    encrypted_password: String,
) -> Result<bool, task::JoinError> {
    task::spawn_blocking(move || verify_devise_bcrypt(&password, &encrypted_password)).await
}

pub fn hash_password(password: &str, cost: u32) -> Result<String, bcrypt::BcryptError> {
    bcrypt::hash(password, cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_devise_2a_and_2b_bcrypt_hashes() {
        // Standard Rails Devise $2a$ hash (cost 4 for fast test execution)
        let modern_hash = hash_password("hunter2!", 4).unwrap();
        let devise_hash = modern_hash.replacen("$2b$", "$2a$", 1);

        assert!(verify_devise_bcrypt("hunter2!", &modern_hash));
        assert!(verify_devise_bcrypt("hunter2!", &devise_hash));
        assert!(!verify_devise_bcrypt("wrong-password", &devise_hash));
    }

    #[test]
    fn rejects_empty_or_malformed_hashes_cleanly() {
        assert!(!verify_devise_bcrypt("", "$2a$04$invalid"));
        assert!(!verify_devise_bcrypt("secret", ""));
        assert!(!verify_devise_bcrypt("secret", "not-a-bcrypt-hash"));
    }
}
