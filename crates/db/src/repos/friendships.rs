use chrono::NaiveDateTime;
use finance_domain::AuditEventKind;
use serde_json::{Map, Value, json};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::pool::DbError;
use crate::repos::audits::{SimpleAuditEntry, record_simple_audit_tx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendshipState {
    Pending,
    Accepted,
    Rejected,
    Blocked,
    Removed,
}

impl FriendshipState {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "pending" => Some(Self::Pending),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "blocked" => Some(Self::Blocked),
            "removed" => Some(Self::Removed),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Blocked => "blocked",
            Self::Removed => "removed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendshipMutationError {
    TargetUserNotFound,
    CannotFriendSelf,
    AlreadyExists,
    InvalidState,
    InvalidTransition,
    CannotCancelReceivedRequest,
    PolicyRequiresAccepted,
}

#[derive(Debug, Clone, FromRow)]
pub struct FriendshipRow {
    pub id: i64,
    pub user_id: i64,
    pub friend_id: i64,
    pub state: String,
    pub public_id: String,
    pub policies: Value,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub counterpart_id: i64,
    pub counterpart_public_id: String,
    pub counterpart_email: String,
    pub counterpart_display_name: Option<String>,
}

#[must_use]
pub fn parse_auto_accept_policy(policies: &Value) -> bool {
    match policies.get("auto_accept_actionable_messages") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "1" | "t"),
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        _ => false,
    }
}

#[must_use]
pub fn merge_auto_accept_policy(policies: &Value, enabled: bool) -> Value {
    let mut map = policies.as_object().cloned().unwrap_or_else(Map::new);
    map.insert(
        "auto_accept_actionable_messages".to_owned(),
        Value::Bool(enabled),
    );
    Value::Object(map)
}

pub fn validate_state_transition(
    current: FriendshipState,
    target: FriendshipState,
    is_requester: bool,
) -> Result<(), FriendshipMutationError> {
    match target {
        FriendshipState::Accepted | FriendshipState::Rejected => {
            if !is_requester && current == FriendshipState::Pending {
                Ok(())
            } else {
                Err(FriendshipMutationError::InvalidTransition)
            }
        }
        FriendshipState::Blocked => Ok(()),
        FriendshipState::Removed => {
            if current == FriendshipState::Pending && !is_requester {
                Err(FriendshipMutationError::CannotCancelReceivedRequest)
            } else {
                Ok(())
            }
        }
        FriendshipState::Pending => Err(FriendshipMutationError::InvalidTransition),
    }
}

const FRIENDSHIP_SELECT: &str = "\
    SELECT f.id, f.user_id, f.friend_id, f.state, f.public_id, f.policies, f.created_at, f.updated_at, \
           u.id AS counterpart_id, u.public_id AS counterpart_public_id, u.email AS counterpart_email, \
           up.display_name AS counterpart_display_name \
    FROM friendships f \
    JOIN users u ON u.id = CASE WHEN f.user_id = $1 THEN f.friend_id ELSE f.user_id END \
    LEFT JOIN user_profiles up ON up.user_id = u.id";

pub async fn list_friendships_for_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Vec<FriendshipRow>, DbError> {
    let sql = format!(
        "{FRIENDSHIP_SELECT} \
         WHERE f.user_id = $1 OR f.friend_id = $1 \
         ORDER BY f.updated_at DESC, f.id DESC"
    );
    let rows = sqlx::query_as::<_, FriendshipRow>(&sql)
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn find_friendship_by_public_id(
    pool: &PgPool,
    user_id: i64,
    public_id: &str,
) -> Result<Option<FriendshipRow>, DbError> {
    let sql = format!(
        "{FRIENDSHIP_SELECT} \
         WHERE (f.user_id = $1 OR f.friend_id = $1) AND f.public_id = $2 \
         LIMIT 1"
    );
    let row = sqlx::query_as::<_, FriendshipRow>(&sql)
        .bind(user_id)
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub async fn create_friendship(
    pool: &PgPool,
    requester_id: i64,
    identifier: &str,
) -> Result<Result<FriendshipRow, FriendshipMutationError>, DbError> {
    let trimmed = identifier.trim();
    if trimmed.is_empty() {
        return Ok(Err(FriendshipMutationError::TargetUserNotFound));
    }

    let lowered = trimmed.to_ascii_lowercase();
    let target_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM users WHERE public_id = $1 OR LOWER(email) = $2 LIMIT 1",
    )
    .bind(trimmed)
    .bind(lowered)
    .fetch_optional(pool)
    .await?;

    let Some(friend_id) = target_id else {
        return Ok(Err(FriendshipMutationError::TargetUserNotFound));
    };

    if friend_id == requester_id {
        return Ok(Err(FriendshipMutationError::CannotFriendSelf));
    }

    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM friendships \
         WHERE LEAST(user_id, friend_id) = LEAST($1, $2) \
           AND GREATEST(user_id, friend_id) = GREATEST($1, $2) \
         LIMIT 1",
    )
    .bind(requester_id)
    .bind(friend_id)
    .fetch_optional(pool)
    .await?;

    if exists.is_some() {
        return Ok(Err(FriendshipMutationError::AlreadyExists));
    }

    let public_id = Uuid::new_v4().to_string();
    let insert_res = sqlx::query_scalar::<_, String>(
        "INSERT INTO friendships (user_id, friend_id, state, public_id, policies, created_at, updated_at) \
         VALUES ($1, $2, 'pending', $3, '{}'::jsonb, NOW(), NOW()) \
         RETURNING public_id",
    )
    .bind(requester_id)
    .bind(friend_id)
    .bind(&public_id)
    .fetch_one(pool)
    .await;

    let inserted_public_id = match insert_res {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            return Ok(Err(FriendshipMutationError::AlreadyExists));
        }
        Err(err) => return Err(DbError::Sqlx(err)),
    };

    let row = find_friendship_by_public_id(pool, requester_id, &inserted_public_id)
        .await?
        .ok_or_else(|| DbError::Sqlx(sqlx::Error::RowNotFound))?;

    let mut audit_tx = pool.begin().await?;
    record_simple_audit_tx(
        &mut audit_tx,
        SimpleAuditEntry {
            user_id: requester_id,
            context_id: None,
            action: "create_friendship",
            item_type: "Friendship",
            item_id: row.id,
            event: AuditEventKind::Create,
            object: Some(json!({
                "id": row.id,
                "public_id": row.public_id,
                "state": row.state,
            })),
            object_changes: Some(json!({
                "state": [null, row.state],
            })),
        },
    )
    .await?;
    audit_tx.commit().await?;

    Ok(Ok(row))
}

pub async fn update_friendship(
    pool: &PgPool,
    actor_id: i64,
    public_id: &str,
    next_state: Option<&str>,
    auto_accept: Option<bool>,
) -> Result<Option<Result<FriendshipRow, FriendshipMutationError>>, DbError> {
    let Some(existing) = find_friendship_by_public_id(pool, actor_id, public_id).await? else {
        return Ok(None);
    };

    let current_state = FriendshipState::parse(&existing.state)
        .ok_or_else(|| DbError::Sqlx(sqlx::Error::Decode("invalid friendship state".into())))?;
    let is_requester = existing.user_id == actor_id;

    let target_state = match next_state {
        Some(raw) => {
            let Some(parsed) = FriendshipState::parse(raw) else {
                return Ok(Some(Err(FriendshipMutationError::InvalidState)));
            };
            if let Err(err) = validate_state_transition(current_state, parsed, is_requester) {
                return Ok(Some(Err(err)));
            }
            parsed
        }
        None => current_state,
    };

    let next_policies = match auto_accept {
        Some(enabled) => {
            if target_state != FriendshipState::Accepted {
                return Ok(Some(Err(FriendshipMutationError::PolicyRequiresAccepted)));
            }
            merge_auto_accept_policy(&existing.policies, enabled)
        }
        None => existing.policies.clone(),
    };

    let mut tx = pool.begin().await?;

    sqlx::query(
        "UPDATE friendships \
         SET state = $1, policies = $2, updated_at = NOW() \
         WHERE id = $3",
    )
    .bind(target_state.as_str())
    .bind(&next_policies)
    .bind(existing.id)
    .execute(&mut *tx)
    .await?;

    if current_state == FriendshipState::Accepted && target_state != FriendshipState::Accepted {
        revoke_conversation_access(&mut tx, existing.id, actor_id).await?;
    }

    record_simple_audit_tx(
        &mut tx,
        SimpleAuditEntry {
            user_id: actor_id,
            context_id: None,
            action: "update_friendship",
            item_type: "Friendship",
            item_id: existing.id,
            event: if target_state == FriendshipState::Removed {
                AuditEventKind::Destroy
            } else {
                AuditEventKind::Update
            },
            object: Some(json!({
                "id": existing.id,
                "public_id": public_id,
                "state": target_state.as_str(),
            })),
            object_changes: Some(json!({
                "state": [current_state.as_str(), target_state.as_str()],
            })),
        },
    )
    .await?;
    tx.commit().await?;

    let updated = find_friendship_by_public_id(pool, actor_id, public_id)
        .await?
        .ok_or_else(|| DbError::Sqlx(sqlx::Error::RowNotFound))?;

    Ok(Some(Ok(updated)))
}

pub async fn remove_friendship(
    pool: &PgPool,
    actor_id: i64,
    public_id: &str,
) -> Result<Option<Result<FriendshipRow, FriendshipMutationError>>, DbError> {
    update_friendship(pool, actor_id, public_id, Some("removed"), None).await
}

async fn revoke_conversation_access(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    friendship_id: i64,
    _actor_id: i64,
) -> Result<(), DbError> {
    let pending_messages: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT m.id, m.conversation_id, m.user_id \
         FROM messages m \
         JOIN conversations c ON c.id = m.conversation_id \
         WHERE c.friendship_id = $1 AND m.action_state IN ('pending', 'failed')",
    )
    .bind(friendship_id)
    .fetch_all(&mut **tx)
    .await?;

    for (message_id, conversation_id, sender_id) in pending_messages {
        sqlx::query(
            "UPDATE messages SET action_state = 'unavailable', updated_at = NOW() WHERE id = $1",
        )
        .bind(message_id)
        .execute(&mut **tx)
        .await?;

        let recipient: Option<(i64, Option<String>)> = sqlx::query_as(
            "SELECT cp.user_id, c.scenario_key \
             FROM conversation_participants cp \
             JOIN conversations c ON c.id = cp.conversation_id \
             WHERE cp.conversation_id = $1 AND cp.user_id <> $2 \
             LIMIT 1",
        )
        .bind(conversation_id)
        .bind(sender_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((recipient_id, scenario_key)) = recipient {
            let ctx_id: Option<i64> = if let Some(ref sk) = scenario_key {
                sqlx::query_scalar(
                    "SELECT id FROM contexts \
                     WHERE user_id = $1 AND archived_at IS NULL AND main = false AND scenario_key = $2 \
                     LIMIT 1",
                )
                .bind(recipient_id)
                .bind(sk)
                .fetch_optional(&mut **tx)
                .await?
            } else {
                sqlx::query_scalar(
                    "SELECT id FROM contexts \
                     WHERE user_id = $1 AND archived_at IS NULL AND main = true \
                     LIMIT 1",
                )
                .bind(recipient_id)
                .fetch_optional(&mut **tx)
                .await?
            };

            if let Some(recipient_context_id) = ctx_id {
                sqlx::query(
                    "INSERT INTO message_actions \
                        (message_id, conversation_id, friendship_id, actor_id, friend_id, \
                         recipient_context_id, action, initiator, outcome, resulting_state, \
                         error_code, metadata, created_at) \
                     VALUES \
                        ($1, $2, $3, $4, $5, $6, 'apply', 'system', 'failed', 'unavailable', \
                         'friendship_unavailable', '{}'::jsonb, NOW())",
                )
                .bind(message_id)
                .bind(conversation_id)
                .bind(friendship_id)
                .bind(recipient_id)
                .bind(sender_id)
                .bind(recipient_context_id)
                .execute(&mut **tx)
                .await?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_merges_auto_accept_policy_booleans() {
        assert!(!parse_auto_accept_policy(&serde_json::json!({})));
        assert!(parse_auto_accept_policy(
            &serde_json::json!({ "auto_accept_actionable_messages": true })
        ));
        assert!(parse_auto_accept_policy(
            &serde_json::json!({ "auto_accept_actionable_messages": "true" })
        ));
        assert!(!parse_auto_accept_policy(
            &serde_json::json!({ "auto_accept_actionable_messages": "false" })
        ));

        let merged = merge_auto_accept_policy(&serde_json::json!({ "other": 1 }), true);
        assert_eq!(merged["other"], 1);
        assert_eq!(merged["auto_accept_actionable_messages"], true);
    }

    #[test]
    fn enforces_friendship_state_transition_rules() {
        // Recipient can accept or reject pending
        assert!(
            validate_state_transition(FriendshipState::Pending, FriendshipState::Accepted, false)
                .is_ok()
        );
        assert!(
            validate_state_transition(FriendshipState::Pending, FriendshipState::Rejected, false)
                .is_ok()
        );
        // Requester cannot accept their own pending request
        assert_eq!(
            validate_state_transition(FriendshipState::Pending, FriendshipState::Accepted, true),
            Err(FriendshipMutationError::InvalidTransition)
        );
        // Requester can cancel pending, recipient cannot
        assert!(
            validate_state_transition(FriendshipState::Pending, FriendshipState::Removed, true)
                .is_ok()
        );
        assert_eq!(
            validate_state_transition(FriendshipState::Pending, FriendshipState::Removed, false),
            Err(FriendshipMutationError::CannotCancelReceivedRequest)
        );
        // Blocking is allowed
        assert!(
            validate_state_transition(FriendshipState::Accepted, FriendshipState::Blocked, true)
                .is_ok()
        );
    }
}
