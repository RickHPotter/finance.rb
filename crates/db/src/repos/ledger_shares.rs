use chrono::{Datelike, NaiveDateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::card_transactions::{TxCategoryChip, TxEntityChip, fetch_allocations_for_tx_ids};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerShareError {
    NotFound,
    InvalidExpiry,
    Unavailable,
}

#[derive(Debug, Clone, FromRow)]
pub struct LedgerShareDbRow {
    pub id: i64,
    pub public_id: Uuid,
    pub entity_id: i64,
    pub context_id: i64,
    pub expires_at: Option<NaiveDateTime>,
    pub revoked_at: Option<NaiveDateTime>,
    pub last_accessed_at: Option<NaiveDateTime>,
    pub access_count: i64,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct LedgerShareRecord {
    pub id: i64,
    pub public_id: Uuid,
    pub entity_id: i64,
    pub context_id: i64,
    pub expires_at: Option<NaiveDateTime>,
    pub revoked_at: Option<NaiveDateTime>,
    pub last_accessed_at: Option<NaiveDateTime>,
    pub access_count: i64,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub state: &'static str,
}

impl From<LedgerShareDbRow> for LedgerShareRecord {
    fn from(row: LedgerShareDbRow) -> Self {
        let now = Utc::now().naive_utc();
        let state = if row.revoked_at.is_some() {
            "revoked"
        } else if row.expires_at.is_some_and(|exp| exp <= now) {
            "expired"
        } else {
            "active"
        };
        Self {
            id: row.id,
            public_id: row.public_id,
            entity_id: row.entity_id,
            context_id: row.context_id,
            expires_at: row.expires_at,
            revoked_at: row.revoked_at,
            last_accessed_at: row.last_accessed_at,
            access_count: row.access_count,
            created_at: row.created_at,
            updated_at: row.updated_at,
            state,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LedgerAccess {
    pub user_id: i64,
    pub context_id: i64,
    pub entity_id: i64,
    pub entity_public_id: Uuid,
    pub entity_name: String,
    pub entity_avatar_name: String,
    pub is_external_share: bool,
    pub share_public_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default)]
pub struct SharedLedgerFilter {
    pub kind: SharedLedgerKind,
    pub month_year: Option<i32>,
    pub month_years: Vec<i32>,
    pub all_months: bool,
    pub search: Option<String>,
    pub paid: Option<bool>,
    pub pending: Option<bool>,
    pub user_bank_account_id: Option<i64>,
    pub user_card_id: Option<i64>,
    pub page: i64,
    pub per_page: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SharedLedgerKind {
    #[default]
    Cash,
    Card,
}

impl SharedLedgerKind {
    #[must_use]
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("card") => Self::Card,
            _ => Self::Cash,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Card => "card",
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct SharedLedgerMonthSummary {
    pub month_year: i32,
    pub count: i64,
    pub total_cents: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct SharedLedgerInstallmentRow {
    pub installment_id: i64,
    pub transaction_id: i64,
    pub date: NaiveDateTime,
    pub description: String,
    pub comment: Option<String>,
    pub number: i32,
    pub total_installments: i32,
    pub price_cents: i32,
    pub paid: bool,
    pub category_names: Vec<String>,
    pub owner_label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SharedLedgerBookResult {
    pub entity_name: String,
    pub entity_avatar_name: String,
    pub entity_public_id: Uuid,
    pub kind: SharedLedgerKind,
    pub is_external_share: bool,
    pub months: Vec<SharedLedgerMonthSummary>,
    pub selected_month_year: Option<i32>,
    pub total_count: i64,
    pub total_cents: i64,
    pub page: i64,
    pub per_page: i64,
    pub rows: Vec<SharedLedgerInstallmentRow>,
    pub categories_by_tx: HashMap<i64, Vec<TxCategoryChip>>,
    pub entities_by_tx: HashMap<i64, Vec<TxEntityChip>>,
}

#[must_use]
pub fn digest_share_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn generate_raw_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

async fn ensure_owned_entity(
    pool: &PgPool,
    user_id: i64,
    entity_id: i64,
) -> Result<(), LedgerShareError> {
    let exists: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM entities WHERE id = $1 AND user_id = $2 LIMIT 1")
            .bind(entity_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await
            .map_err(|_| LedgerShareError::NotFound)?;
    if exists.is_some() {
        Ok(())
    } else {
        Err(LedgerShareError::NotFound)
    }
}

pub async fn list_ledger_shares_for_entity(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_id: i64,
) -> Result<Vec<LedgerShareRecord>, LedgerShareError> {
    ensure_owned_entity(pool, user_id, entity_id).await?;
    let rows = sqlx::query_as::<_, LedgerShareDbRow>(
        "SELECT id, public_id, entity_id, context_id, expires_at, revoked_at, \
                last_accessed_at, access_count, created_at, updated_at \
         FROM ledger_shares \
         WHERE entity_id = $1 AND context_id = $2 \
         ORDER BY created_at DESC, id DESC",
    )
    .bind(entity_id)
    .bind(context_id)
    .fetch_all(pool)
    .await
    .map_err(|_| LedgerShareError::NotFound)?;

    Ok(rows.into_iter().map(LedgerShareRecord::from).collect())
}

pub async fn create_ledger_share(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_id: i64,
    expires_at: Option<NaiveDateTime>,
) -> Result<(LedgerShareRecord, String), LedgerShareError> {
    ensure_owned_entity(pool, user_id, entity_id).await?;
    let now = Utc::now().naive_utc();
    if expires_at.is_some_and(|exp| exp <= now) {
        return Err(LedgerShareError::InvalidExpiry);
    }

    let raw_token = generate_raw_token();
    let token_digest = digest_share_token(&raw_token);
    let public_id = Uuid::new_v4();

    let row = sqlx::query_as::<_, LedgerShareDbRow>(
        "INSERT INTO ledger_shares \
             (entity_id, context_id, public_id, token_digest, expires_at, access_count, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 0, $6, $6) \
         RETURNING id, public_id, entity_id, context_id, expires_at, revoked_at, \
                   last_accessed_at, access_count, created_at, updated_at",
    )
    .bind(entity_id)
    .bind(context_id)
    .bind(public_id)
    .bind(token_digest)
    .bind(expires_at)
    .bind(now)
    .fetch_one(pool)
    .await
    .map_err(|_| LedgerShareError::Unavailable)?;

    Ok((LedgerShareRecord::from(row), raw_token))
}

pub async fn revoke_ledger_share(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_id: i64,
    share_public_id: Uuid,
) -> Result<LedgerShareRecord, LedgerShareError> {
    ensure_owned_entity(pool, user_id, entity_id).await?;
    let now = Utc::now().naive_utc();

    let row = sqlx::query_as::<_, LedgerShareDbRow>(
        "UPDATE ledger_shares \
         SET revoked_at = COALESCE(revoked_at, $4), updated_at = $4 \
         WHERE entity_id = $1 AND context_id = $2 AND public_id = $3 \
         RETURNING id, public_id, entity_id, context_id, expires_at, revoked_at, \
                   last_accessed_at, access_count, created_at, updated_at",
    )
    .bind(entity_id)
    .bind(context_id)
    .bind(share_public_id)
    .bind(now)
    .fetch_optional(pool)
    .await
    .map_err(|_| LedgerShareError::NotFound)?
    .ok_or(LedgerShareError::NotFound)?;

    Ok(LedgerShareRecord::from(row))
}

pub async fn rotate_ledger_share(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_id: i64,
    share_public_id: Uuid,
) -> Result<(LedgerShareRecord, String), LedgerShareError> {
    ensure_owned_entity(pool, user_id, entity_id).await?;
    let now = Utc::now().naive_utc();

    let mut tx = pool.begin().await.map_err(|_| LedgerShareError::Unavailable)?;
    let existing = sqlx::query_as::<_, LedgerShareDbRow>(
        "SELECT id, public_id, entity_id, context_id, expires_at, revoked_at, \
                last_accessed_at, access_count, created_at, updated_at \
         FROM ledger_shares \
         WHERE entity_id = $1 AND context_id = $2 AND public_id = $3 \
         FOR UPDATE",
    )
    .bind(entity_id)
    .bind(context_id)
    .bind(share_public_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| LedgerShareError::Unavailable)?
    .ok_or(LedgerShareError::NotFound)?;

    if existing.revoked_at.is_some() || existing.expires_at.is_some_and(|exp| exp <= now) {
        return Err(LedgerShareError::Unavailable);
    }

    sqlx::query("UPDATE ledger_shares SET revoked_at = $2, updated_at = $2 WHERE id = $1")
        .bind(existing.id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|_| LedgerShareError::Unavailable)?;

    let raw_token = generate_raw_token();
    let token_digest = digest_share_token(&raw_token);
    let new_public_id = Uuid::new_v4();

    let created = sqlx::query_as::<_, LedgerShareDbRow>(
        "INSERT INTO ledger_shares \
             (entity_id, context_id, public_id, token_digest, expires_at, access_count, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 0, $6, $6) \
         RETURNING id, public_id, entity_id, context_id, expires_at, revoked_at, \
                   last_accessed_at, access_count, created_at, updated_at",
    )
    .bind(entity_id)
    .bind(context_id)
    .bind(new_public_id)
    .bind(token_digest)
    .bind(existing.expires_at)
    .bind(now)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| LedgerShareError::Unavailable)?;

    tx.commit().await.map_err(|_| LedgerShareError::Unavailable)?;
    Ok((LedgerShareRecord::from(created), raw_token))
}

#[derive(Debug, FromRow)]
struct AccessEntityRow {
    entity_id: i64,
    entity_public_id: Uuid,
    entity_name: String,
    entity_avatar_name: String,
    user_id: i64,
    context_id: i64,
    share_public_id: Option<Uuid>,
}

pub async fn resolve_public_alias_access(
    pool: &PgPool,
    alias: &str,
    env_entity_public_id: Option<&str>,
) -> Result<Option<LedgerAccess>, DbError> {
    let normalized_alias = alias.trim().to_ascii_lowercase();
    let row = if let Some(raw_uuid) = env_entity_public_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Ok(uuid) = Uuid::parse_str(raw_uuid) else {
            return Ok(None);
        };
        sqlx::query_as::<_, AccessEntityRow>(
            "SELECT e.id AS entity_id, e.public_id AS entity_public_id, e.entity_name, \
                    e.avatar_name AS entity_avatar_name, e.user_id, c.id AS context_id, \
                    NULL::uuid AS share_public_id \
             FROM entities e \
             INNER JOIN contexts c ON c.user_id = e.user_id AND c.main = true AND c.archived_at IS NULL \
             WHERE e.active = true AND e.public_id = $1 \
             LIMIT 1",
        )
        .bind(uuid)
        .fetch_optional(pool)
        .await?
    } else {
        let target_name = match normalized_alias.as_str() {
            "lalas" => "LALA",
            _ => return Ok(None),
        };
        let matches = sqlx::query_as::<_, AccessEntityRow>(
            "SELECT e.id AS entity_id, e.public_id AS entity_public_id, e.entity_name, \
                    e.avatar_name AS entity_avatar_name, e.user_id, c.id AS context_id, \
                    NULL::uuid AS share_public_id \
             FROM entities e \
             INNER JOIN contexts c ON c.user_id = e.user_id AND c.main = true AND c.archived_at IS NULL \
             WHERE e.active = true AND UPPER(e.entity_name) = $1 \
             LIMIT 2",
        )
        .bind(target_name)
        .fetch_all(pool)
        .await?;
        if matches.len() == 1 {
            matches.into_iter().next()
        } else {
            None
        }
    };

    Ok(row.map(|r| LedgerAccess {
        user_id: r.user_id,
        context_id: r.context_id,
        entity_id: r.entity_id,
        entity_public_id: r.entity_public_id,
        entity_name: r.entity_name,
        entity_avatar_name: r.entity_avatar_name,
        is_external_share: true,
        share_public_id: r.share_public_id,
    }))
}

pub async fn resolve_external_share_access(
    pool: &PgPool,
    raw_token: &str,
) -> Result<Option<LedgerAccess>, DbError> {
    let trimmed = raw_token.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let digest = digest_share_token(trimmed);
    let now = Utc::now().naive_utc();

    let row = sqlx::query_as::<_, AccessEntityRow>(
        "UPDATE ledger_shares ls \
         SET access_count = ls.access_count + 1, last_accessed_at = $2, updated_at = $2 \
         FROM entities e, contexts c \
         WHERE ls.token_digest = $1 \
           AND ls.revoked_at IS NULL \
           AND (ls.expires_at IS NULL OR ls.expires_at > $2) \
           AND e.id = ls.entity_id AND e.active = true \
           AND c.id = ls.context_id AND c.archived_at IS NULL \
         RETURNING e.id AS entity_id, e.public_id AS entity_public_id, e.entity_name, \
                   e.avatar_name AS entity_avatar_name, e.user_id, c.id AS context_id, \
                   ls.public_id AS share_public_id",
    )
    .bind(digest)
    .bind(now)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| LedgerAccess {
        user_id: r.user_id,
        context_id: r.context_id,
        entity_id: r.entity_id,
        entity_public_id: r.entity_public_id,
        entity_name: r.entity_name,
        entity_avatar_name: r.entity_avatar_name,
        is_external_share: true,
        share_public_id: r.share_public_id,
    }))
}

pub async fn resolve_internal_entity_access(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    entity_public_id: Uuid,
) -> Result<Option<LedgerAccess>, DbError> {
    let row = sqlx::query_as::<_, AccessEntityRow>(
        "SELECT e.id AS entity_id, e.public_id AS entity_public_id, e.entity_name, \
                e.avatar_name AS entity_avatar_name, e.user_id, $2::bigint AS context_id, \
                NULL::uuid AS share_public_id \
         FROM entities e \
         WHERE e.user_id = $1 AND e.public_id = $3 AND e.active = true \
         LIMIT 1",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(entity_public_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| LedgerAccess {
        user_id: r.user_id,
        context_id: r.context_id,
        entity_id: r.entity_id,
        entity_public_id: r.entity_public_id,
        entity_name: r.entity_name,
        entity_avatar_name: r.entity_avatar_name,
        is_external_share: false,
        share_public_id: None,
    }))
}

fn select_default_month(
    months: &[SharedLedgerMonthSummary],
    requested: Option<i32>,
) -> Option<i32> {
    if let Some(m) = requested {
        return Some(m);
    }
    let now = Utc::now().date_naive();
    let current = now.year() * 100 + i32::try_from(now.month()).unwrap_or(1);
    if months.iter().any(|m| m.month_year == current) {
        return Some(current);
    }
    months.last().map(|m| m.month_year)
}

fn resolve_period_selection(
    months: &[SharedLedgerMonthSummary],
    filter: &SharedLedgerFilter,
) -> (Option<i32>, Vec<i32>, i64, i64) {
    if filter.all_months {
        let total_count = months.iter().map(|m| m.count).sum();
        let total_cents = months.iter().map(|m| m.total_cents).sum();
        return (None, Vec::new(), total_count, total_cents);
    }
    if !filter.month_years.is_empty() {
        let mut selected = filter.month_years.clone();
        selected.sort_unstable();
        selected.dedup();
        let total_count = months
            .iter()
            .filter(|m| selected.contains(&m.month_year))
            .map(|m| m.count)
            .sum();
        let total_cents = months
            .iter()
            .filter(|m| selected.contains(&m.month_year))
            .map(|m| m.total_cents)
            .sum();
        let first = selected.first().copied();
        return (first, selected, total_count, total_cents);
    }
    let single = select_default_month(months, filter.month_year);
    let summary = single.and_then(|my| months.iter().find(|m| m.month_year == my));
    let total_count = summary.map_or(0, |m| m.count);
    let total_cents = summary.map_or(0, |m| m.total_cents);
    let list = single.into_iter().collect();
    (single, list, total_count, total_cents)
}

pub async fn query_shared_ledger_book(
    pool: &PgPool,
    access: &LedgerAccess,
    filter: &SharedLedgerFilter,
) -> Result<SharedLedgerBookResult, DbError> {
    let page = filter.page.max(1);
    let per_page = filter.per_page.clamp(1, 200);
    let offset = (page - 1) * per_page;
    let search_pattern = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let (months, selected_month_year, total_count, total_cents, rows) = match filter.kind {
        SharedLedgerKind::Cash => {
            query_shared_cash_book(
                pool,
                access,
                filter,
                search_pattern.as_deref(),
                per_page,
                offset,
            )
            .await?
        }
        SharedLedgerKind::Card => {
            query_shared_card_book(
                pool,
                access,
                filter,
                search_pattern.as_deref(),
                per_page,
                offset,
            )
            .await?
        }
    };

    let owner_type = match filter.kind {
        SharedLedgerKind::Cash => "CashTransaction",
        SharedLedgerKind::Card => "CardTransaction",
    };
    let tx_ids: Vec<i64> = rows.iter().map(|r| r.transaction_id).collect();
    let (categories_by_tx, entities_by_tx) =
        fetch_allocations_for_tx_ids(pool, owner_type, &tx_ids).await?;

    Ok(SharedLedgerBookResult {
        entity_name: access.entity_name.clone(),
        entity_avatar_name: access.entity_avatar_name.clone(),
        entity_public_id: access.entity_public_id,
        kind: filter.kind,
        is_external_share: access.is_external_share,
        months,
        selected_month_year,
        total_count,
        total_cents,
        page,
        per_page,
        rows,
        categories_by_tx,
        entities_by_tx,
    })
}

type SharedBookQueryOutput = (
    Vec<SharedLedgerMonthSummary>,
    Option<i32>,
    i64,
    i64,
    Vec<SharedLedgerInstallmentRow>,
);

#[allow(clippy::too_many_lines)]
async fn query_shared_cash_book(
    pool: &PgPool,
    access: &LedgerAccess,
    filter: &SharedLedgerFilter,
    search_pattern: Option<&str>,
    per_page: i64,
    offset: i64,
) -> Result<SharedBookQueryOutput, DbError> {
    let bank_filter = if access.is_external_share {
        None
    } else {
        filter.user_bank_account_id
    };
    let paid_filter = match (filter.paid, filter.pending) {
        (Some(true), Some(false) | None) => Some(true),
        (Some(false) | None, Some(true)) => Some(false),
        _ => None,
    };

    let months = sqlx::query_as::<_, SharedLedgerMonthSummary>(
        "SELECT (i.year * 100 + i.month)::int AS month_year, \
                COUNT(i.id)::bigint AS count, \
                COALESCE(SUM(i.price), 0)::bigint AS total_cents \
         FROM installments i \
         INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         WHERE ct.context_id = $1 \
           AND EXISTS ( \
               SELECT 1 FROM entity_transactions et \
               WHERE et.transactable_type = 'CashTransaction' \
                 AND et.transactable_id = ct.id \
                 AND et.entity_id = $2 \
           ) \
           AND EXISTS ( \
               SELECT 1 FROM category_transactions cat_t \
               INNER JOIN categories cat ON cat.id = cat_t.category_id \
               WHERE cat_t.transactable_type = 'CashTransaction' \
                 AND cat_t.transactable_id = ct.id \
                 AND cat.user_id = $3 \
                 AND UPPER(cat.category_name) IN ('EXCHANGE RETURN', 'BORROW RETURN') \
           ) \
           AND ($4::bigint IS NULL OR ct.user_bank_account_id = $4) \
           AND ($5::boolean IS NULL OR COALESCE(i.paid, false) = $5) \
           AND ($6::text IS NULL OR LOWER(ct.description) LIKE $6) \
         GROUP BY i.year, i.month \
         ORDER BY month_year ASC",
    )
    .bind(access.context_id)
    .bind(access.entity_id)
    .bind(access.user_id)
    .bind(bank_filter)
    .bind(paid_filter)
    .bind(search_pattern)
    .fetch_all(pool)
    .await?;

    let (selected, selected_list, total_count, total_cents) =
        resolve_period_selection(&months, filter);
    let month_filter: Option<Vec<i32>> = if filter.all_months {
        None
    } else {
        Some(selected_list)
    };
    let rows = if filter.all_months || month_filter.as_ref().is_some_and(|l| !l.is_empty()) {
        sqlx::query_as::<_, SharedLedgerInstallmentRow>(
            "SELECT i.id AS installment_id, \
                    ct.id AS transaction_id, \
                    i.date, \
                    ct.description, \
                    ct.comment, \
                    i.number, \
                    GREATEST(ct.cash_installments_count, 1) AS total_installments, \
                    i.price AS price_cents, \
                    COALESCE(i.paid, false) AS paid, \
                    COALESCE(( \
                        SELECT ARRAY_AGG(cat.category_name ORDER BY cat.category_name) \
                        FROM category_transactions cat_t \
                        INNER JOIN categories cat ON cat.id = cat_t.category_id \
                        WHERE cat_t.transactable_type = 'CashTransaction' \
                          AND cat_t.transactable_id = ct.id \
                    ), ARRAY[]::varchar[]) AS category_names, \
                    uba.user_bank_account_name AS owner_label \
             FROM installments i \
             INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
             LEFT JOIN user_bank_accounts uba ON uba.id = ct.user_bank_account_id \
             WHERE ct.context_id = $1 \
               AND ($7::int[] IS NULL OR (i.year * 100 + i.month) = ANY($7)) \
               AND EXISTS ( \
                   SELECT 1 FROM entity_transactions et \
                   WHERE et.transactable_type = 'CashTransaction' \
                     AND et.transactable_id = ct.id \
                     AND et.entity_id = $2 \
               ) \
               AND EXISTS ( \
                   SELECT 1 FROM category_transactions cat_t \
                   INNER JOIN categories cat ON cat.id = cat_t.category_id \
                   WHERE cat_t.transactable_type = 'CashTransaction' \
                     AND cat_t.transactable_id = ct.id \
                     AND cat.user_id = $3 \
                     AND UPPER(cat.category_name) IN ('EXCHANGE RETURN', 'BORROW RETURN') \
               ) \
               AND ($4::bigint IS NULL OR ct.user_bank_account_id = $4) \
               AND ($5::boolean IS NULL OR COALESCE(i.paid, false) = $5) \
               AND ($6::text IS NULL OR LOWER(ct.description) LIKE $6) \
             ORDER BY i.date ASC, i.id ASC \
             LIMIT $8 OFFSET $9",
        )
        .bind(access.context_id)
        .bind(access.entity_id)
        .bind(access.user_id)
        .bind(bank_filter)
        .bind(paid_filter)
        .bind(search_pattern)
        .bind(month_filter.as_deref())
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    } else {
        Vec::new()
    };

    Ok((months, selected, total_count, total_cents, rows))
}

async fn query_shared_card_book(
    pool: &PgPool,
    access: &LedgerAccess,
    filter: &SharedLedgerFilter,
    search_pattern: Option<&str>,
    per_page: i64,
    offset: i64,
) -> Result<SharedBookQueryOutput, DbError> {
    let months = sqlx::query_as::<_, SharedLedgerMonthSummary>(
        "SELECT (i.year * 100 + i.month)::int AS month_year, \
                COUNT(i.id)::bigint AS count, \
                COALESCE(SUM(i.price), 0)::bigint AS total_cents \
         FROM installments i \
         INNER JOIN card_transactions ct ON ct.id = i.card_transaction_id \
         WHERE ct.context_id = $1 \
           AND EXISTS ( \
               SELECT 1 FROM entity_transactions et \
               WHERE et.transactable_type = 'CardTransaction' \
                 AND et.transactable_id = ct.id \
                 AND et.entity_id = $2 \
           ) \
           AND EXISTS ( \
               SELECT 1 FROM category_transactions cat_t \
               INNER JOIN categories cat ON cat.id = cat_t.category_id \
               WHERE cat_t.transactable_type = 'CardTransaction' \
                 AND cat_t.transactable_id = ct.id \
                 AND cat.user_id = $3 \
                 AND UPPER(cat.category_name) = 'EXCHANGE' \
           ) \
           AND ($4::bigint IS NULL OR ct.user_card_id = $4) \
           AND ($5::text IS NULL OR LOWER(ct.description) LIKE $5) \
         GROUP BY i.year, i.month \
         ORDER BY month_year ASC",
    )
    .bind(access.context_id)
    .bind(access.entity_id)
    .bind(access.user_id)
    .bind(filter.user_card_id)
    .bind(search_pattern)
    .fetch_all(pool)
    .await?;

    let (selected, selected_list, total_count, total_cents) =
        resolve_period_selection(&months, filter);
    let month_filter: Option<Vec<i32>> = if filter.all_months {
        None
    } else {
        Some(selected_list)
    };
    let rows = if filter.all_months || month_filter.as_ref().is_some_and(|l| !l.is_empty()) {
        sqlx::query_as::<_, SharedLedgerInstallmentRow>(
            "SELECT i.id AS installment_id, \
                    ct.id AS transaction_id, \
                    i.date, \
                    ct.description, \
                    ct.comment, \
                    i.number, \
                    GREATEST(ct.card_installments_count, 1) AS total_installments, \
                    i.price AS price_cents, \
                    COALESCE(i.paid, false) AS paid, \
                    COALESCE(( \
                        SELECT ARRAY_AGG(cat.category_name ORDER BY cat.category_name) \
                        FROM category_transactions cat_t \
                        INNER JOIN categories cat ON cat.id = cat_t.category_id \
                        WHERE cat_t.transactable_type = 'CardTransaction' \
                          AND cat_t.transactable_id = ct.id \
                    ), ARRAY[]::varchar[]) AS category_names, \
                    uc.user_card_name AS owner_label \
             FROM installments i \
             INNER JOIN card_transactions ct ON ct.id = i.card_transaction_id \
             LEFT JOIN user_cards uc ON uc.id = ct.user_card_id \
             WHERE ct.context_id = $1 \
               AND ($6::int[] IS NULL OR (i.year * 100 + i.month) = ANY($6)) \
               AND EXISTS ( \
                   SELECT 1 FROM entity_transactions et \
                   WHERE et.transactable_type = 'CardTransaction' \
                     AND et.transactable_id = ct.id \
                     AND et.entity_id = $2 \
               ) \
               AND EXISTS ( \
                   SELECT 1 FROM category_transactions cat_t \
                   INNER JOIN categories cat ON cat.id = cat_t.category_id \
                   WHERE cat_t.transactable_type = 'CardTransaction' \
                     AND cat_t.transactable_id = ct.id \
                     AND cat.user_id = $3 \
                     AND UPPER(cat.category_name) = 'EXCHANGE' \
               ) \
               AND ($4::bigint IS NULL OR ct.user_card_id = $4) \
               AND ($5::text IS NULL OR LOWER(ct.description) LIKE $5) \
             ORDER BY i.date ASC, i.id ASC \
             LIMIT $7 OFFSET $8",
        )
        .bind(access.context_id)
        .bind(access.entity_id)
        .bind(access.user_id)
        .bind(filter.user_card_id)
        .bind(search_pattern)
        .bind(month_filter.as_deref())
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    } else {
        Vec::new()
    };

    Ok((months, selected, total_count, total_cents, rows))
}
