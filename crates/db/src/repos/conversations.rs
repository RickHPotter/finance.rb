use chrono::NaiveDateTime;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationKind {
    Human,
    Assistant,
}

impl ConversationKind {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "human" => Some(Self::Human),
            "assistant" => Some(Self::Assistant),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationFilter {
    Active,
    Unread,
    Human,
    Assistant,
    Archived,
    Muted,
}

impl ConversationFilter {
    #[must_use]
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("unread") => Self::Unread,
            Some("human") => Self::Human,
            Some("assistant") => Self::Assistant,
            Some("archived") => Self::Archived,
            Some("muted") => Self::Muted,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationMutationError {
    FriendshipUnavailable,
    InvalidKind,
    EmptyMessageBody,
    AssistantReadOnly,
}

#[derive(Debug, Clone, FromRow)]
pub struct ConversationSummaryRow {
    pub id: i64,
    pub public_id: Uuid,
    pub kind: String,
    pub scenario_key: Option<String>,
    pub friendship_id: Option<i64>,
    pub friendship_public_id: Option<String>,
    pub last_message_at: NaiveDateTime,
    pub archived_at: Option<NaiveDateTime>,
    pub muted_at: Option<NaiveDateTime>,
    pub last_read_message_id: Option<i64>,
    pub counterpart_id: i64,
    pub counterpart_email: String,
    pub counterpart_display_name: Option<String>,
    pub counterpart_avatar_name: Option<String>,
    pub counterpart_avatar_attachment_id: Option<i64>,
    pub unread_count: i64,
    pub last_message_body: Option<String>,
    pub last_message_kind: Option<String>,
    pub last_message_headers: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct MessageRow {
    pub id: i64,
    pub conversation_id: i64,
    pub user_id: i64,
    pub author_email: String,
    pub author_display_name: Option<String>,
    pub body: Option<String>,
    pub headers: Option<String>,
    pub kind: String,
    pub action_state: Option<String>,
    pub auto_applied: bool,
    pub acknowledged: bool,
    pub applied_at: Option<NaiveDateTime>,
    pub reverted_at: Option<NaiveDateTime>,
    pub superseded_by_id: Option<i64>,
    pub reference_transactable_type: Option<String>,
    pub reference_transactable_id: Option<i64>,
    pub read_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
}

#[must_use]
pub fn validate_message_body(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

const CONVERSATION_SUMMARY_SELECT: &str = "\
    SELECT c.id, c.public_id, c.kind, c.scenario_key, c.friendship_id, \
           f.public_id AS friendship_public_id, c.last_message_at, \
           cp.archived_at, cp.muted_at, cp.last_read_message_id, \
           other_u.id AS counterpart_id, other_u.email AS counterpart_email, \
           other_up.display_name AS counterpart_display_name, \
           (SELECT e.avatar_name FROM entities e \
            WHERE e.user_id = $1 AND e.friendship_id = c.friendship_id \
            ORDER BY e.id ASC LIMIT 1) AS counterpart_avatar_name, \
           COALESCE( \
             (SELECT asa.id FROM entities e \
              INNER JOIN active_storage_attachments asa \
                ON asa.record_type = 'Entity' AND asa.record_id = e.id AND asa.name = 'avatar' \
              WHERE e.user_id = $1 AND e.friendship_id = c.friendship_id \
              ORDER BY asa.id DESC LIMIT 1), \
             (SELECT asa.id FROM active_storage_attachments asa \
              WHERE asa.record_type = 'UserProfile' AND asa.record_id = other_up.id AND asa.name = 'avatar' \
                AND ( \
                  NOT EXISTS (SELECT 1 FROM entities e2 WHERE e2.user_id = $1 AND e2.friendship_id = c.friendship_id) \
                  OR EXISTS (SELECT 1 FROM entities e2 WHERE e2.user_id = $1 AND e2.friendship_id = c.friendship_id AND e2.avatar_name = 'default') \
                ) \
              ORDER BY asa.id DESC LIMIT 1) \
           ) AS counterpart_avatar_attachment_id, \
           (SELECT COUNT(*) FROM messages m \
            WHERE m.conversation_id = c.id \
              AND m.superseded_by_id IS NULL \
              AND m.user_id <> $1 \
              AND m.id > COALESCE(cp.last_read_message_id, 0)) AS unread_count, \
           (SELECT m2.body FROM messages m2 \
            WHERE m2.conversation_id = c.id AND m2.superseded_by_id IS NULL \
            ORDER BY m2.id DESC LIMIT 1) AS last_message_body, \
           (SELECT m2.kind FROM messages m2 \
            WHERE m2.conversation_id = c.id AND m2.superseded_by_id IS NULL \
            ORDER BY m2.id DESC LIMIT 1) AS last_message_kind, \
           (SELECT m2.headers FROM messages m2 \
            WHERE m2.conversation_id = c.id AND m2.superseded_by_id IS NULL \
            ORDER BY m2.id DESC LIMIT 1) AS last_message_headers \
    FROM conversations c \
    JOIN friendships f ON f.id = c.friendship_id AND f.state = 'accepted' \
    JOIN conversation_participants cp ON cp.conversation_id = c.id AND cp.user_id = $1 \
    JOIN conversation_participants other_cp ON other_cp.conversation_id = c.id AND other_cp.user_id <> $1 \
    JOIN users other_u ON other_u.id = other_cp.user_id \
    LEFT JOIN user_profiles other_up ON other_up.user_id = other_u.id";

pub async fn list_conversations_for_user(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    filter: ConversationFilter,
) -> Result<Vec<ConversationSummaryRow>, DbError> {
    let filter_clause = match filter {
        ConversationFilter::Active => "AND cp.archived_at IS NULL",
        ConversationFilter::Archived => "AND cp.archived_at IS NOT NULL",
        ConversationFilter::Muted => "AND cp.muted_at IS NOT NULL",
        ConversationFilter::Human => "AND cp.archived_at IS NULL AND c.kind = 'human'",
        ConversationFilter::Assistant => "AND cp.archived_at IS NULL AND c.kind = 'assistant'",
        ConversationFilter::Unread => {
            "AND cp.archived_at IS NULL AND EXISTS (\
                SELECT 1 FROM messages um \
                WHERE um.conversation_id = c.id \
                  AND um.superseded_by_id IS NULL \
                  AND um.user_id <> $1 \
                  AND um.id > COALESCE(cp.last_read_message_id, 0)\
            )"
        }
    };

    let sql = format!(
        "{CONVERSATION_SUMMARY_SELECT} \
         WHERE c.scenario_key IS NOT DISTINCT FROM $2 \
         {filter_clause} \
         ORDER BY c.last_message_at DESC, c.id DESC"
    );

    let rows = sqlx::query_as::<_, ConversationSummaryRow>(&sql)
        .bind(user_id)
        .bind(scenario_key)
        .fetch_all(pool)
        .await?;

    Ok(rows)
}

pub async fn find_accessible_conversation(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    public_id: Uuid,
) -> Result<Option<ConversationSummaryRow>, DbError> {
    let sql = format!(
        "{CONVERSATION_SUMMARY_SELECT} \
         WHERE c.public_id = $2 AND c.scenario_key IS NOT DISTINCT FROM $3 \
         LIMIT 1"
    );

    let row = sqlx::query_as::<_, ConversationSummaryRow>(&sql)
        .bind(user_id)
        .bind(public_id)
        .bind(scenario_key)
        .fetch_optional(pool)
        .await?;

    Ok(row)
}

pub async fn resolve_conversation(
    pool: &PgPool,
    actor_id: i64,
    friendship_public_id: &str,
    kind: ConversationKind,
    scenario_key: Option<&str>,
) -> Result<Result<ConversationSummaryRow, ConversationMutationError>, DbError> {
    let friendship: Option<(i64, i64, i64)> = sqlx::query_as(
        "SELECT id, user_id, friend_id \
         FROM friendships \
         WHERE public_id = $1 AND state = 'accepted' AND (user_id = $2 OR friend_id = $2) \
         LIMIT 1",
    )
    .bind(friendship_public_id)
    .bind(actor_id)
    .fetch_optional(pool)
    .await?;

    let Some((friendship_id, user_id, friend_id)) = friendship else {
        return Ok(Err(ConversationMutationError::FriendshipUnavailable));
    };

    let existing_public_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT public_id FROM conversations \
         WHERE friendship_id = $1 AND kind = $2 AND scenario_key IS NOT DISTINCT FROM $3 \
         LIMIT 1",
    )
    .bind(friendship_id)
    .bind(kind.as_str())
    .bind(scenario_key)
    .fetch_optional(pool)
    .await?;

    let public_id = if let Some(pid) = existing_public_id {
        pid
    } else {
        let mut tx = pool.begin().await?;
        let (conv_id, conv_public_id): (i64, Uuid) = sqlx::query_as(
            "INSERT INTO conversations (kind, scenario_key, friendship_id, last_message_at, created_at, updated_at) \
             VALUES ($1, $2, $3, NOW(), NOW(), NOW()) \
             RETURNING id, public_id",
        )
        .bind(kind.as_str())
        .bind(scenario_key)
        .bind(friendship_id)
        .fetch_one(&mut *tx)
        .await?;

        for uid in [user_id, friend_id] {
            sqlx::query(
                "INSERT INTO conversation_participants (conversation_id, user_id, created_at, updated_at) \
                 VALUES ($1, $2, NOW(), NOW())",
            )
            .bind(conv_id)
            .bind(uid)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        conv_public_id
    };

    let summary = find_accessible_conversation(pool, actor_id, scenario_key, public_id)
        .await?
        .ok_or(DbError::Sqlx(sqlx::Error::RowNotFound))?;

    Ok(Ok(summary))
}

pub async fn get_conversation_with_messages(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    public_id: Uuid,
) -> Result<Option<(ConversationSummaryRow, Vec<MessageRow>)>, DbError> {
    let Some(conv) = find_accessible_conversation(pool, user_id, scenario_key, public_id).await?
    else {
        return Ok(None);
    };

    let messages = sqlx::query_as::<_, MessageRow>(
        "SELECT m.id, m.conversation_id, m.user_id, u.email AS author_email, \
                up.display_name AS author_display_name, m.body, m.headers, m.kind, \
                m.action_state, m.auto_applied, \
                EXISTS(SELECT 1 FROM message_actions ma WHERE ma.message_id = m.id AND ma.action = 'acknowledge' AND ma.outcome = 'succeeded') AS acknowledged, \
                m.applied_at, m.reverted_at, \
                m.superseded_by_id, m.reference_transactable_type, \
                m.reference_transactable_id, m.read_at, m.created_at \
         FROM messages m \
         JOIN users u ON u.id = m.user_id \
         LEFT JOIN user_profiles up ON up.user_id = u.id \
         WHERE m.conversation_id = $1 AND m.superseded_by_id IS NULL \
         ORDER BY m.id ASC",
    )
    .bind(conv.id)
    .fetch_all(pool)
    .await?;

    if let Some(last_msg) = messages.last() {
        advance_read_cursor(pool, conv.id, user_id, last_msg.id).await?;
    }

    // Re-fetch summary so unread_count reflects the updated read cursor.
    let updated_conv = find_accessible_conversation(pool, user_id, scenario_key, public_id)
        .await?
        .unwrap_or(conv);

    Ok(Some((updated_conv, messages)))
}

pub async fn send_human_message(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    public_id: Uuid,
    body: &str,
) -> Result<Option<Result<MessageRow, ConversationMutationError>>, DbError> {
    let Some(clean_body) = validate_message_body(body) else {
        return Ok(Some(Err(ConversationMutationError::EmptyMessageBody)));
    };

    let Some(conv) = find_accessible_conversation(pool, user_id, scenario_key, public_id).await?
    else {
        return Ok(None);
    };

    if conv.kind == ConversationKind::Assistant.as_str() {
        return Ok(Some(Err(ConversationMutationError::AssistantReadOnly)));
    }

    let mut tx = pool.begin().await?;

    let message_id: i64 = sqlx::query_scalar(
        "INSERT INTO messages (conversation_id, user_id, body, kind, action_state, created_at, updated_at) \
         VALUES ($1, $2, $3, 'human', NULL, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(conv.id)
    .bind(user_id)
    .bind(clean_body)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("UPDATE conversations SET last_message_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(conv.id)
        .execute(&mut *tx)
        .await?;

    // Reactivate both participants on new activity & advance sender's read cursor.
    sqlx::query(
        "UPDATE conversation_participants \
         SET archived_at = NULL, \
             last_read_message_id = CASE WHEN user_id = $2 THEN GREATEST(COALESCE(last_read_message_id, 0), $3) ELSE last_read_message_id END, \
             updated_at = NOW() \
         WHERE conversation_id = $1",
    )
    .bind(conv.id)
    .bind(user_id)
    .bind(message_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let row = sqlx::query_as::<_, MessageRow>(
        "SELECT m.id, m.conversation_id, m.user_id, u.email AS author_email, \
                up.display_name AS author_display_name, m.body, m.headers, m.kind, \
                m.action_state, m.auto_applied, \
                EXISTS(SELECT 1 FROM message_actions ma WHERE ma.message_id = m.id AND ma.action = 'acknowledge' AND ma.outcome = 'succeeded') AS acknowledged, \
                m.applied_at, m.reverted_at, \
                m.superseded_by_id, m.reference_transactable_type, \
                m.reference_transactable_id, m.read_at, m.created_at \
         FROM messages m \
         JOIN users u ON u.id = m.user_id \
         LEFT JOIN user_profiles up ON up.user_id = u.id \
         WHERE m.id = $1",
    )
    .bind(message_id)
    .fetch_one(pool)
    .await?;

    Ok(Some(Ok(row)))
}

pub async fn update_participant_flags(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    public_id: Uuid,
    archived: Option<bool>,
    muted: Option<bool>,
) -> Result<Option<ConversationSummaryRow>, DbError> {
    let Some(conv) = find_accessible_conversation(pool, user_id, scenario_key, public_id).await?
    else {
        return Ok(None);
    };

    if let Some(arch) = archived {
        sqlx::query(
            "UPDATE conversation_participants \
             SET archived_at = CASE WHEN $3 THEN COALESCE(archived_at, NOW()) ELSE NULL END, \
                 updated_at = NOW() \
             WHERE conversation_id = $1 AND user_id = $2",
        )
        .bind(conv.id)
        .bind(user_id)
        .bind(arch)
        .execute(pool)
        .await?;
    }

    if let Some(mute) = muted {
        sqlx::query(
            "UPDATE conversation_participants \
             SET muted_at = CASE WHEN $3 THEN COALESCE(muted_at, NOW()) ELSE NULL END, \
                 updated_at = NOW() \
             WHERE conversation_id = $1 AND user_id = $2",
        )
        .bind(conv.id)
        .bind(user_id)
        .bind(mute)
        .execute(pool)
        .await?;
    }

    find_accessible_conversation(pool, user_id, scenario_key, public_id).await
}

pub async fn mark_conversation_read(
    pool: &PgPool,
    user_id: i64,
    scenario_key: Option<&str>,
    public_id: Uuid,
) -> Result<Option<ConversationSummaryRow>, DbError> {
    let Some(conv) = find_accessible_conversation(pool, user_id, scenario_key, public_id).await?
    else {
        return Ok(None);
    };

    let latest_id: Option<i64> = sqlx::query_scalar(
        "SELECT MAX(id) FROM messages WHERE conversation_id = $1 AND superseded_by_id IS NULL",
    )
    .bind(conv.id)
    .fetch_one(pool)
    .await?;

    if let Some(msg_id) = latest_id {
        advance_read_cursor(pool, conv.id, user_id, msg_id).await?;
    }

    find_accessible_conversation(pool, user_id, scenario_key, public_id).await
}

async fn advance_read_cursor(
    pool: &PgPool,
    conversation_id: i64,
    user_id: i64,
    message_id: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "UPDATE conversation_participants \
         SET last_read_message_id = GREATEST(COALESCE(last_read_message_id, 0), $3), updated_at = NOW() \
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind(conversation_id)
    .bind(user_id)
    .bind(message_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_conversation_participant_user_ids(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Vec<i64>, DbError> {
    let ids = sqlx::query_scalar(
        "SELECT cp.user_id \
         FROM conversation_participants cp \
         INNER JOIN conversations c ON c.id = cp.conversation_id \
         WHERE c.public_id = $1",
    )
    .bind(public_id)
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kinds_filters_and_message_bodies() {
        assert_eq!(ConversationKind::parse("human"), Some(ConversationKind::Human));
        assert_eq!(
            ConversationKind::parse("assistant"),
            Some(ConversationKind::Assistant)
        );
        assert_eq!(ConversationKind::parse("other"), None);

        assert_eq!(ConversationFilter::parse(None), ConversationFilter::Active);
        assert_eq!(
            ConversationFilter::parse(Some("unread")),
            ConversationFilter::Unread
        );
        assert_eq!(
            ConversationFilter::parse(Some("archived")),
            ConversationFilter::Archived
        );

        assert_eq!(validate_message_body("   "), None);
        assert_eq!(
            validate_message_body("  oi amigo  "),
            Some("oi amigo".to_owned())
        );
    }
}
