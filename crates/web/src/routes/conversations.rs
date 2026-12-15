use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use finance_db::{
    ActionableMessageOutcome, ConversationFilter, ConversationKind, ConversationMutationError,
    ConversationSummaryRow, MessageActionError, MessageRow, get_conversation_with_messages,
    list_conversations_for_user, mark_conversation_read, perform_message_action,
    resolve_conversation, send_human_message, update_participant_flags,
};
use finance_domain::{ErrorCode, MessageActionKind};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ConversationListQuery {
    pub filter: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ResolveConversationRequest {
    pub friendship_public_id: String,
    #[ts(optional)]
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct SendMessageRequest {
    pub body: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ConversationSummaryDto {
    pub public_id: String,
    pub kind: String,
    pub friendship_public_id: Option<String>,
    pub scenario_key: Option<String>,
    pub counterpart_email: String,
    pub counterpart_display_name: Option<String>,
    #[ts(type = "number")]
    pub unread_count: i64,
    pub last_message_body: Option<String>,
    pub last_message_at: String,
    pub archived_at: Option<String>,
    pub muted_at: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ConversationListResponse {
    pub conversations: Vec<ConversationSummaryDto>,
    #[ts(type = "number")]
    pub total_unread: i64,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MessageDto {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub user_id: i64,
    pub author_email: String,
    pub author_display_name: Option<String>,
    pub body: Option<String>,
    pub kind: String,
    pub action_state: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct ConversationDetailResponse {
    pub conversation: ConversationSummaryDto,
    pub messages: Vec<MessageDto>,
}

impl From<&ConversationSummaryRow> for ConversationSummaryDto {
    fn from(row: &ConversationSummaryRow) -> Self {
        Self {
            public_id: row.public_id.to_string(),
            kind: row.kind.clone(),
            friendship_public_id: row.friendship_public_id.clone(),
            scenario_key: row.scenario_key.clone(),
            counterpart_email: row.counterpart_email.clone(),
            counterpart_display_name: row.counterpart_display_name.clone(),
            unread_count: row.unread_count,
            last_message_body: row.last_message_body.clone(),
            last_message_at: row.last_message_at.and_utc().to_rfc3339(),
            archived_at: row.archived_at.map(|ts| ts.and_utc().to_rfc3339()),
            muted_at: row.muted_at.map(|ts| ts.and_utc().to_rfc3339()),
        }
    }
}

impl From<&MessageRow> for MessageDto {
    fn from(row: &MessageRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            author_email: row.author_email.clone(),
            author_display_name: row.author_display_name.clone(),
            body: row.body.clone(),
            kind: row.kind.clone(),
            action_state: row.action_state.clone(),
            created_at: row.created_at.and_utc().to_rfc3339(),
        }
    }
}

fn parse_conversation_uuid(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw.trim()).map_err(|_| ApiError::not_found("conversation"))
}

fn map_conversation_error(err: ConversationMutationError) -> ApiError {
    match err {
        ConversationMutationError::FriendshipUnavailable => ApiError::not_found("friendship"),
        ConversationMutationError::InvalidKind => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_conversation_kind",
        ),
        ConversationMutationError::EmptyMessageBody => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "empty_message_body",
        ),
    }
}

pub async fn index(
    State(state): State<AppState>,
    active: ActiveContext,
    Query(query): Query<ConversationListQuery>,
) -> Result<Json<ConversationListResponse>, ApiError> {
    let filter = ConversationFilter::parse(query.filter.as_deref());
    let rows = list_conversations_for_user(
        &state.db,
        active.user_id,
        active.context.scenario_key.as_deref(),
        filter,
    )
    .await?;

    let total_unread: i64 = rows.iter().map(|r| r.unread_count).sum();
    let conversations = rows.iter().map(ConversationSummaryDto::from).collect();

    Ok(Json(ConversationListResponse {
        conversations,
        total_unread,
    }))
}

pub async fn create(
    State(state): State<AppState>,
    active: ActiveContext,
    Json(payload): Json<ResolveConversationRequest>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    active.ensure_writable()?;

    let kind_raw = payload.kind.as_deref().unwrap_or("human");
    let kind = ConversationKind::parse(kind_raw)
        .ok_or_else(|| map_conversation_error(ConversationMutationError::InvalidKind))?;

    let summary = resolve_conversation(
        &state.db,
        active.user_id,
        payload.friendship_public_id.trim(),
        kind,
        active.context.scenario_key.as_deref(),
    )
    .await?
    .map_err(map_conversation_error)?;

    Ok(Json(ConversationSummaryDto::from(&summary)))
}

pub async fn show(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationDetailResponse>, ApiError> {
    let conv_uuid = parse_conversation_uuid(&public_id)?;
    let (conv, messages) = get_conversation_with_messages(
        &state.db,
        active.user_id,
        active.context.scenario_key.as_deref(),
        conv_uuid,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("conversation"))?;

    Ok(Json(ConversationDetailResponse {
        conversation: ConversationSummaryDto::from(&conv),
        messages: messages.iter().map(MessageDto::from).collect(),
    }))
}

pub async fn send_message(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
    Json(payload): Json<SendMessageRequest>,
) -> Result<(StatusCode, Json<MessageDto>), ApiError> {
    active.ensure_writable()?;
    let conv_uuid = parse_conversation_uuid(&public_id)?;

    let message = send_human_message(
        &state.db,
        active.user_id,
        active.context.scenario_key.as_deref(),
        conv_uuid,
        &payload.body,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("conversation"))?
    .map_err(map_conversation_error)?;

    Ok((StatusCode::CREATED, Json(MessageDto::from(&message))))
}

pub async fn archive(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    update_flag(state, active, &public_id, Some(true), None).await
}

pub async fn unarchive(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    update_flag(state, active, &public_id, Some(false), None).await
}

pub async fn mute(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    update_flag(state, active, &public_id, None, Some(true)).await
}

pub async fn unmute(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    update_flag(state, active, &public_id, None, Some(false)).await
}

pub async fn mark_read(
    State(state): State<AppState>,
    active: ActiveContext,
    Path(public_id): Path<String>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    let conv_uuid = parse_conversation_uuid(&public_id)?;
    let updated = mark_conversation_read(
        &state.db,
        active.user_id,
        active.context.scenario_key.as_deref(),
        conv_uuid,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("conversation"))?;

    Ok(Json(ConversationSummaryDto::from(&updated)))
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct ExecuteMessageActionRequest {
    pub action: MessageActionKind,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct MessageActionOutcomeDto {
    #[ts(type = "number")]
    pub message_id: i64,
    pub action: MessageActionKind,
    pub outcome: String,
    pub resulting_state: String,
    pub error_code: Option<String>,
    pub audit_operation_id: Option<String>,
    #[ts(type = "number | null")]
    pub local_cash_transaction_id: Option<i64>,
}

impl From<&ActionableMessageOutcome> for MessageActionOutcomeDto {
    fn from(o: &ActionableMessageOutcome) -> Self {
        Self {
            message_id: o.message_id,
            action: o.action,
            outcome: o.outcome.clone(),
            resulting_state: o.resulting_state.clone(),
            error_code: o.error_code.clone(),
            audit_operation_id: o.audit_operation_id.map(|u| u.to_string()),
            local_cash_transaction_id: o.local_cash_transaction_id,
        }
    }
}

fn map_message_action_error(err: MessageActionError) -> ApiError {
    match err {
        MessageActionError::ConversationNotFound => ApiError::not_found("conversation"),
        MessageActionError::MessageNotFound => ApiError::not_found("message"),
        MessageActionError::WrongRecipient | MessageActionError::WrongContext => ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            match err {
                MessageActionError::WrongRecipient => "wrong_recipient",
                _ => "wrong_context",
            },
        ),
        other => {
            let key = match other {
                MessageActionError::HumanMessageNotActionable => "unsupported_action",
                MessageActionError::InvalidPayload => "invalid_payload",
                MessageActionError::StateUnavailable => "state_unavailable",
                MessageActionError::PaidHistoryLocked => "paid_history",
                MessageActionError::ConversationNotFound
                | MessageActionError::MessageNotFound
                | MessageActionError::WrongRecipient
                | MessageActionError::WrongContext => unreachable!(),
            };
            ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::Validation, key)
        }
    }
}

pub async fn execute_action(
    State(state): State<AppState>,
    active: ActiveContext,
    Path((public_id, message_id)): Path<(String, i64)>,
    Json(payload): Json<ExecuteMessageActionRequest>,
) -> Result<Json<MessageActionOutcomeDto>, ApiError> {
    active.ensure_writable()?;
    let conv_uuid = parse_conversation_uuid(&public_id)?;

    let outcome = perform_message_action(
        &state.db,
        active.user_id,
        active.id(),
        conv_uuid,
        message_id,
        payload.action,
    )
    .await?
    .map_err(map_message_action_error)?;

    Ok(Json(MessageActionOutcomeDto::from(&outcome)))
}

async fn update_flag(
    state: AppState,
    active: ActiveContext,
    public_id: &str,
    archived: Option<bool>,
    muted: Option<bool>,
) -> Result<Json<ConversationSummaryDto>, ApiError> {
    let conv_uuid = parse_conversation_uuid(public_id)?;
    let updated = update_participant_flags(
        &state.db,
        active.user_id,
        active.context.scenario_key.as_deref(),
        conv_uuid,
        archived,
        muted,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("conversation"))?;

    Ok(Json(ConversationSummaryDto::from(&updated)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_conversation_uuids_and_error_mappings() {
        assert_eq!(
            parse_conversation_uuid("not-a-uuid").unwrap_err().error_key,
            "conversation_not_found"
        );
        assert!(parse_conversation_uuid(&Uuid::new_v4().to_string()).is_ok());
        assert_eq!(
            map_conversation_error(ConversationMutationError::EmptyMessageBody).status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}
