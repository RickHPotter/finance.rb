use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;
use thiserror::Error;

use crate::config::{AppConfig, ConfigError};
use crate::schema::SchemaViolation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub test_before_acquire: bool,
}

impl Default for PoolSettings {
    fn default() -> Self {
        Self {
            max_connections: 10,
            min_connections: 1,
            acquire_timeout_secs: 5,
            idle_timeout_secs: 300,
            test_before_acquire: true,
        }
    }
}

impl PoolSettings {
    pub fn validate(self) -> Result<Self, DbError> {
        if self.max_connections == 0 {
            return Err(DbError::InvalidPoolSetting {
                detail: "max_connections must be at least 1",
            });
        }
        if self.min_connections > self.max_connections {
            return Err(DbError::InvalidPoolSetting {
                detail: "min_connections cannot exceed max_connections",
            });
        }
        if self.acquire_timeout_secs == 0 {
            return Err(DbError::InvalidPoolSetting {
                detail: "acquire_timeout_secs must be at least 1",
            });
        }
        Ok(self)
    }
}

#[derive(Debug, Error)]
pub enum DbError {
    #[error(transparent)]
    Config(#[from] ConfigError),

    #[error("invalid pool setting: {detail}")]
    InvalidPoolSetting { detail: &'static str },

    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),

    #[error("schema contract verification failed ({} violation(s))", .violations.len())]
    SchemaContract { violations: Vec<SchemaViolation> },
}

pub async fn connect_pool(config: &AppConfig, settings: PoolSettings) -> Result<PgPool, DbError> {
    let settings = settings.validate()?;

    let pool = PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .min_connections(settings.min_connections)
        .acquire_timeout(Duration::from_secs(settings.acquire_timeout_secs))
        .idle_timeout(Duration::from_secs(settings.idle_timeout_secs))
        .test_before_acquire(settings.test_before_acquire)
        .connect(&config.database_url)
        .await?;

    Ok(pool)
}

pub async fn health_check(pool: &PgPool) -> Result<(), DbError> {
    let ok: i32 = sqlx::query_scalar("SELECT 1").fetch_one(pool).await?;
    if ok != 1 {
        return Err(DbError::Sqlx(sqlx::Error::Protocol(format!(
            "unexpected health check scalar result: {ok}"
        ))));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pool_settings_are_valid() {
        let defaults = PoolSettings::default();
        assert_eq!(defaults.validate().unwrap(), defaults);
    }

    #[test]
    fn invalid_pool_settings_are_rejected() {
        let zero_max = PoolSettings {
            max_connections: 0,
            ..PoolSettings::default()
        };
        assert!(matches!(
            zero_max.validate(),
            Err(DbError::InvalidPoolSetting {
                detail: "max_connections must be at least 1"
            })
        ));

        let min_gt_max = PoolSettings {
            max_connections: 2,
            min_connections: 4,
            ..PoolSettings::default()
        };
        assert!(matches!(
            min_gt_max.validate(),
            Err(DbError::InvalidPoolSetting {
                detail: "min_connections cannot exceed max_connections"
            })
        ));

        let zero_timeout = PoolSettings {
            acquire_timeout_secs: 0,
            ..PoolSettings::default()
        };
        assert!(matches!(
            zero_timeout.validate(),
            Err(DbError::InvalidPoolSetting {
                detail: "acquire_timeout_secs must be at least 1"
            })
        ));
    }
}
