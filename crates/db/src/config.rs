use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};

const URL_COMPONENT_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'/')
    .add(b':')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'@')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}')
    .add(b'&')
    .add(b'=');
use std::env;
use std::fmt;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Test,
    Homolog,
    Production,
}

impl AppEnv {
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "development" | "dev" => Ok(Self::Development),
            "test" => Ok(Self::Test),
            "homolog" | "hmg" => Ok(Self::Homolog),
            "production" | "prod" => Ok(Self::Production),
            other => Err(ConfigError::InvalidEnvValue {
                key: "APP_ENV",
                value: other.to_owned(),
            }),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Homolog => "homolog",
            Self::Production => "production",
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {key}")]
    MissingVar { key: &'static str },

    #[error("invalid value for {key}: {value}")]
    InvalidEnvValue { key: &'static str, value: String },
}

#[derive(Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

impl fmt::Debug for SmtpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SmtpConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("from", &self.from)
            .finish()
    }
}

#[derive(Clone)]
pub struct AppConfig {
    pub env: AppEnv,
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub rust_log: String,
    pub storage_root: PathBuf,
    pub app_host: Option<String>,
    pub cors_allowed_origins: Vec<String>,
    pub smtp: Option<SmtpConfig>,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("env", &self.env)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database_url", &"[REDACTED]")
            .field("jwt_secret", &"[REDACTED]")
            .field("rust_log", &self.rust_log)
            .field("storage_root", &self.storage_root)
            .field("app_host", &self.app_host)
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("smtp", &self.smtp)
            .finish()
    }
}

impl AppConfig {
    /// Loads `.env` (and `.env.<env>` if present) from the current working directory,
    /// then parses configuration using `std::env::var`.
    pub fn from_env() -> Result<Self, ConfigError> {
        let _ = dotenvy::dotenv();
        let env_name = env::var("APP_ENV")
            .or_else(|_| env::var("RAILS_ENV"))
            .unwrap_or_else(|_| "development".to_owned());
        let app_env = AppEnv::parse(&env_name)?;

        let env_file = format!(".env.{}", app_env.as_str());
        let _ = dotenvy::from_filename(&env_file);

        Self::from_lookup(|key| env::var(key).ok())
    }

    /// Pure constructor for deterministic testing without mutating process environment.
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let env_raw = lookup("APP_ENV")
            .or_else(|| lookup("RAILS_ENV"))
            .unwrap_or_else(|| "development".to_owned());
        let env = AppEnv::parse(&env_raw)?;

        let host = lookup("BIND_HOST").unwrap_or_else(|| "127.0.0.1".to_owned());
        let port = match lookup("PORT") {
            Some(raw) if !raw.trim().is_empty() => {
                raw.trim()
                    .parse::<u16>()
                    .map_err(|_| ConfigError::InvalidEnvValue {
                        key: "PORT",
                        value: raw,
                    })?
            }
            _ => 3016,
        };

        let database_url = match lookup("DATABASE_URL") {
            Some(url) if !url.trim().is_empty() => url,
            _ => build_postgres_url(env, &lookup)?,
        };

        let jwt_secret = lookup("JWT_SECRET")
            .or_else(|| lookup("SECRET_KEY_BASE"))
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| match env {
                AppEnv::Development | AppEnv::Test => "dev-insecure-jwt-secret-change-me".to_owned(),
                AppEnv::Homolog | AppEnv::Production => String::new(),
            });

        if jwt_secret.is_empty() {
            return Err(ConfigError::MissingVar { key: "JWT_SECRET" });
        }

        let rust_log = lookup("RUST_LOG")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "info,finance_web=debug,sqlx=warn".to_owned());

        let storage_root = lookup("STORAGE_ROOT")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .map_or_else(
                || match env {
                    AppEnv::Test => PathBuf::from("tmp/storage"),
                    _ => PathBuf::from("storage"),
                },
                PathBuf::from,
            );

        let app_host = lookup("APP_HOST")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());

        let cors_allowed_origins = lookup("CORS_ALLOWED_ORIGINS").map_or_default(|raw| {
            raw.split(',')
                .map(|origin| origin.trim().to_owned())
                .filter(|origin| !origin.is_empty())
                .collect()
        });

        let smtp = build_smtp_config(env, &lookup)?;

        Ok(Self {
            env,
            host,
            port,
            database_url,
            jwt_secret,
            rust_log,
            storage_root,
            app_host,
            cors_allowed_origins,
            smtp,
        })
    }
}

fn build_smtp_config<F>(env: AppEnv, lookup: &F) -> Result<Option<SmtpConfig>, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let port = match lookup("SMTP_PORT") {
        Some(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u16>()
                .map_err(|_| ConfigError::InvalidEnvValue {
                    key: "SMTP_PORT",
                    value: raw,
                })?
        }
        _ => 587,
    };

    if env == AppEnv::Test {
        return Ok(None);
    }

    let Some(username) = lookup("SMTP_USERNAME")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };
    let Some(password) = lookup("SMTP_PASSWORD")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };

    let host = lookup("SMTP_HOST")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "smtp.gmail.com".to_owned());

    let from = lookup("SMTP_FROM")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| username.clone());

    Ok(Some(SmtpConfig {
        host,
        port,
        username,
        password,
        from,
    }))
}

fn build_postgres_url<F>(env: AppEnv, lookup: &F) -> Result<String, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let pg_host = lookup("POSTGRES_HOST")
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_owned());
    let pg_port = match lookup("POSTGRES_PORT") {
        Some(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u16>()
                .map_err(|_| ConfigError::InvalidEnvValue {
                    key: "POSTGRES_PORT",
                    value: raw,
                })?
        }
        _ => 5432,
    };

    let base_db = lookup("POSTGRES_DATABASE")
        .filter(|v| !v.trim().is_empty())
        .ok_or(ConfigError::MissingVar {
            key: "POSTGRES_DATABASE",
        })?;

    // Mirror config/database.yml naming:
    // development -> <db>_development, test -> <db>_test, homolog/production -> <db>
    let db_name = match env {
        AppEnv::Development if !base_db.ends_with("_development") => format!("{base_db}_development"),
        AppEnv::Test if !base_db.ends_with("_test") => format!("{base_db}_test"),
        _ => base_db,
    };

    let username = lookup("POSTGRES_USERNAME")
        .filter(|v| !v.trim().is_empty())
        .ok_or(ConfigError::MissingVar {
            key: "POSTGRES_USERNAME",
        })?;
    let password = lookup("POSTGRES_PASSWORD").unwrap_or_default();

    let encoded_user = utf8_percent_encode(&username, URL_COMPONENT_ENCODE_SET);
    let encoded_pass = utf8_percent_encode(&password, URL_COMPONENT_ENCODE_SET);
    let encoded_db = utf8_percent_encode(&db_name, URL_COMPONENT_ENCODE_SET);

    if password.is_empty() {
        Ok(format!(
            "postgres://{encoded_user}@{pg_host}:{pg_port}/{encoded_db}"
        ))
    } else {
        Ok(format!(
            "postgres://{encoded_user}:{encoded_pass}@{pg_host}:{pg_port}/{encoded_db}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup_from<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<String> + 'a {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        move |key: &str| map.get(key).map(|v| (*v).to_owned())
    }

    #[test]
    fn builds_database_url_matching_rails_database_yml() {
        let dev = AppConfig::from_lookup(lookup_from(&[
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("POSTGRES_PASSWORD", "p@ss:word"),
            ("PORT", "3016"),
        ]))
        .unwrap();

        assert_eq!(dev.env, AppEnv::Development);
        assert_eq!(dev.port, 3016);
        assert_eq!(
            dev.database_url,
            "postgres://postgres:p%40ss%3Aword@127.0.0.1:5432/finance_development"
        );

        let test = AppConfig::from_lookup(lookup_from(&[
            ("RAILS_ENV", "test"),
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
        ]))
        .unwrap();
        assert_eq!(test.env, AppEnv::Test);
        assert_eq!(test.database_url, "postgres://postgres@127.0.0.1:5432/finance_test");

        let hmg = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "homolog"),
            ("POSTGRES_DATABASE", "finance_homolog"),
            ("POSTGRES_USERNAME", "postgres"),
            ("POSTGRES_HOST", "financerb-homolog-db"),
            ("SECRET_KEY_BASE", "super-secret"),
        ]))
        .unwrap();
        assert_eq!(hmg.env, AppEnv::Homolog);
        assert_eq!(
            hmg.database_url,
            "postgres://postgres@financerb-homolog-db:5432/finance_homolog"
        );
    }

    #[test]
    fn requires_jwt_secret_in_homolog_and_production() {
        let err = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "homolog"),
            ("POSTGRES_DATABASE", "finance_homolog"),
            ("POSTGRES_USERNAME", "postgres"),
        ]))
        .unwrap_err();

        assert!(matches!(err, ConfigError::MissingVar { key: "JWT_SECRET" }));
    }

    #[test]
    fn redacts_secrets_in_debug_output() {
        let cfg = AppConfig::from_lookup(lookup_from(&[
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("POSTGRES_PASSWORD", "secret-pw"),
            ("JWT_SECRET", "top-secret-jwt"),
        ]))
        .unwrap();

        let debug = format!("{cfg:?}");
        assert!(!debug.contains("secret-pw"));
        assert!(!debug.contains("top-secret-jwt"));
        assert!(debug.contains("[REDACTED]"));
    }

    #[test]
    fn parses_kamal_homolog_container_environment_verbatim() {
        let cfg = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "homolog"),
            ("RAILS_ENV", "homolog"),
            ("BIND_HOST", "0.0.0.0"),
            ("PORT", "3000"),
            ("STORAGE_ROOT", "/rails/storage"),
            ("POSTGRES_DATABASE", "finance_homolog"),
            ("POSTGRES_USERNAME", "postgres"),
            ("POSTGRES_PASSWORD", "hmg-pw"),
            ("POSTGRES_HOST", "financerb-homolog-db"),
            ("POSTGRES_PORT", "5432"),
            ("SECRET_KEY_BASE", "kamal-rails-secret-key-base"),
        ]))
        .unwrap();

        assert_eq!(cfg.env, AppEnv::Homolog);
        assert_eq!(cfg.host, "0.0.0.0");
        assert_eq!(cfg.port, 3000);
        assert_eq!(cfg.storage_root, PathBuf::from("/rails/storage"));
        assert_eq!(cfg.jwt_secret, "kamal-rails-secret-key-base");
        assert_eq!(
            cfg.database_url,
            "postgres://postgres:hmg-pw@financerb-homolog-db:5432/finance_homolog"
        );
    }

    #[test]
    fn parses_kamal_rust_production_container_environment_verbatim() {
        let cfg = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "production"),
            ("RAILS_ENV", "production"),
            ("BIND_HOST", "0.0.0.0"),
            ("PORT", "3000"),
            ("STORAGE_ROOT", "/rails/storage"),
            ("APP_HOST", "rust.30fev.com"),
            ("POSTGRES_DATABASE", "finance_homolog"),
            ("POSTGRES_USERNAME", "postgres"),
            ("POSTGRES_PASSWORD", "prod-pw"),
            ("POSTGRES_HOST", "financerb-homolog-db"),
            ("POSTGRES_PORT", "5432"),
            ("SECRET_KEY_BASE", "kamal-prod-secret-key-base"),
        ]))
        .unwrap();

        assert_eq!(cfg.env, AppEnv::Production);
        assert_eq!(cfg.host, "0.0.0.0");
        assert_eq!(cfg.port, 3000);
        assert_eq!(cfg.storage_root, PathBuf::from("/rails/storage"));
        assert_eq!(cfg.app_host.as_deref(), Some("rust.30fev.com"));
        assert_eq!(cfg.cors_allowed_origins, Vec::<String>::new());
        assert_eq!(cfg.jwt_secret, "kamal-prod-secret-key-base");
        assert_eq!(
            cfg.database_url,
            "postgres://postgres:prod-pw@financerb-homolog-db:5432/finance_homolog"
        );
    }

    #[test]
    fn parses_app_host_and_cors_allowed_origins() {
        let cfg = AppConfig::from_lookup(lookup_from(&[
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("APP_HOST", "  rust.30fev.com  "),
            (
                "CORS_ALLOWED_ORIGINS",
                " https://a.example.com, ,https://b.example.com ,",
            ),
        ]))
        .unwrap();

        assert_eq!(cfg.app_host.as_deref(), Some("rust.30fev.com"));
        assert_eq!(
            cfg.cors_allowed_origins,
            vec!["https://a.example.com", "https://b.example.com"]
        );
    }

    #[test]
    fn smtp_config_defaults_overrides_test_suppression_and_redaction() {
        let missing = AppConfig::from_lookup(lookup_from(&[
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
        ]))
        .unwrap();
        assert!(missing.smtp.is_none());

        let suppressed_in_test = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "test"),
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("SMTP_USERNAME", "sender@gmail.com"),
            ("SMTP_PASSWORD", "super-secret-app-pw"),
        ]))
        .unwrap();
        assert!(suppressed_in_test.smtp.is_none());

        let defaults = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "development"),
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("SMTP_USERNAME", "sender@gmail.com"),
            ("SMTP_PASSWORD", "super-secret-app-pw"),
        ]))
        .unwrap();
        let smtp = defaults.smtp.as_ref().expect("expected smtp config");
        assert_eq!(smtp.host, "smtp.gmail.com");
        assert_eq!(smtp.port, 587);
        assert_eq!(smtp.username, "sender@gmail.com");
        assert_eq!(smtp.from, "sender@gmail.com");
        let debug_str = format!("{defaults:?}");
        assert!(!debug_str.contains("super-secret-app-pw"));
        assert!(debug_str.contains("[REDACTED]"));

        let custom = AppConfig::from_lookup(lookup_from(&[
            ("APP_ENV", "production"),
            ("SECRET_KEY_BASE", "prod-secret"),
            ("POSTGRES_DATABASE", "finance"),
            ("POSTGRES_USERNAME", "postgres"),
            ("SMTP_HOST", "smtp.example.com"),
            ("SMTP_PORT", "2525"),
            ("SMTP_USERNAME", "mailer-user"),
            ("SMTP_PASSWORD", "mailer-pass"),
            ("SMTP_FROM", "30 Fev <no-reply@30fev.com>"),
        ]))
        .unwrap();
        let custom_smtp = custom.smtp.as_ref().expect("expected custom smtp config");
        assert_eq!(custom_smtp.host, "smtp.example.com");
        assert_eq!(custom_smtp.port, 2525);
        assert_eq!(custom_smtp.from, "30 Fev <no-reply@30fev.com>");
    }
}
