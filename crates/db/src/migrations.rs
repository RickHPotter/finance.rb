use sqlx::PgPool;
use sqlx::migrate::Migrator;

use crate::pool::DbError;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Runs pending `SQLx` migrations against `pool`.
///
/// On an existing database that already contains core tables (`public.users` and
/// `public.installments`) from a Rails dump or prior deployment, stamps the baseline
/// migration into `_sqlx_migrations` before running subsequent migrations.
/// On an empty database, executes the baseline schema and all subsequent migrations.
pub async fn run_migrations(pool: &PgPool) -> Result<(), DbError> {
    let (users_reg, installments_reg): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT to_regclass('public.users')::text, to_regclass('public.installments')::text",
    )
    .fetch_one(pool)
    .await?;

    if users_reg.is_some() && installments_reg.is_some() {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _sqlx_migrations ( \
                 version BIGINT PRIMARY KEY, \
                 description TEXT NOT NULL, \
                 installed_on TIMESTAMPTZ NOT NULL DEFAULT now(), \
                 success BOOLEAN NOT NULL, \
                 checksum BYTEA NOT NULL, \
                 execution_time BIGINT NOT NULL \
             )",
        )
        .execute(pool)
        .await?;

        if let Some(baseline) = MIGRATOR.iter().next() {
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                 VALUES ($1, $2, true, $3, 0) \
                 ON CONFLICT (version) DO NOTHING",
            )
            .bind(baseline.version)
            .bind(baseline.description.as_ref())
            .bind(baseline.checksum.as_ref())
            .execute(pool)
            .await?;
        }
    }

    MIGRATOR.run(pool).await?;
    Ok(())
}
