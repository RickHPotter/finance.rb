pub mod config;
pub mod pool;
pub mod repos;
pub mod schema;
pub mod types;

pub use config::{AppConfig, AppEnv, ConfigError};
pub use pool::{DbError, PoolSettings, connect_pool, health_check};
pub use repos::identity::{
    ContextRecord, UserPreferenceRecord, UserProfileRecord, UserRecord,
    find_active_context_by_id, find_main_context_by_user_id, find_preference_by_user_id,
    find_profile_by_user_id, find_user_by_email, find_user_by_id, normalize_email,
    resolve_login_context,
};
pub use schema::{
    ColumnExpectation, ObservedColumn, REQUIRED_SCHEMA_CONTRACT, SchemaViolation,
    diff_schema_contract, verify_schema_contract,
};
pub use types::{cents_from_pg, cents_to_pg, timestamp_from_pg, timestamp_to_pg};
