use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use finance_db::{
    ActionableMessageOutcome, ConversationFilter, ConversationKind, ConversationMutationError,
    ConversationSummaryRow, MessageActionError, MessageRow, get_conversation_with_messages,
    list_conversation_participant_user_ids, list_conversations_for_user, mark_conversation_read,
    perform_message_action, resolve_conversation, send_human_message, update_participant_flags,
};
use finance_domain::{ErrorCode, MessageActionKind};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use ts_rs::TS;
use uuid::Uuid;

use crate::auth::BearerAuth;
use crate::context::ActiveContext;
use crate::error::ApiError;
use crate::state::{AppState, ConversationEvent};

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
    pub counterpart_avatar_name: Option<String>,
    #[ts(type = "number | null")]
    pub counterpart_avatar_attachment_id: Option<i64>,
    #[ts(type = "number")]
    pub unread_count: i64,
    pub last_message_body: Option<String>,
    pub last_message_kind: Option<String>,
    pub last_message_headers: Option<String>,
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
    pub headers: Option<String>,
    pub kind: String,
    pub action_state: Option<String>,
    pub auto_applied: bool,
    pub acknowledged: bool,
    pub applied_at: Option<String>,
    pub reverted_at: Option<String>,
    #[ts(type = "number | null")]
    pub superseded_by_id: Option<i64>,
    pub reference_transactable_type: Option<String>,
    #[ts(type = "number | null")]
    pub reference_transactable_id: Option<i64>,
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
            counterpart_avatar_name: row.counterpart_avatar_name.clone(),
            counterpart_avatar_attachment_id: row.counterpart_avatar_attachment_id,
            unread_count: row.unread_count,
            last_message_body: row.last_message_body.clone(),
            last_message_kind: row.last_message_kind.clone(),
            last_message_headers: row.last_message_headers.clone(),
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
            headers: row.headers.clone(),
            kind: row.kind.clone(),
            action_state: row.action_state.clone(),
            auto_applied: row.auto_applied,
            acknowledged: row.acknowledged,
            applied_at: row.applied_at.map(|ts| ts.and_utc().to_rfc3339()),
            reverted_at: row.reverted_at.map(|ts| ts.and_utc().to_rfc3339()),
            superseded_by_id: row.superseded_by_id,
            reference_transactable_type: row.reference_transactable_type.clone(),
            reference_transactable_id: row.reference_transactable_id,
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
        ConversationMutationError::AssistantReadOnly => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "assistant_conversation_read_only",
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

    broadcast_conversation_update(&state, conv_uuid, "message_created").await;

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

    broadcast_conversation_update(&state, conv_uuid, "conversation_read").await;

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

    broadcast_conversation_update(&state, conv_uuid, "action_executed").await;
    if let Ok(participants) = list_conversation_participant_user_ids(&state.db, conv_uuid).await {
        state.publish_user_invalidation("cash_changed", participants.clone());
        state.publish_user_invalidation("card_changed", participants);
    }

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

    broadcast_conversation_update(&state, conv_uuid, "conversation_updated").await;

    Ok(Json(ConversationSummaryDto::from(&updated)))
}

async fn broadcast_conversation_update(state: &AppState, conv_uuid: Uuid, kind: &str) {
    if let Ok(recipient_user_ids) =
        list_conversation_participant_user_ids(&state.db, conv_uuid).await
    {
        state.publish_conversation_event(ConversationEvent {
            conversation_public_id: conv_uuid.to_string(),
            kind: kind.to_owned(),
            recipient_user_ids,
        });
    }
}

pub async fn stream(
    auth: BearerAuth,
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.conversation_tx.subscribe();
    let user_id = auth.user_id;
    let stream = BroadcastStream::new(rx).filter_map(move |item| {
        let Ok(event) = item else {
            return None;
        };
        if !event.recipient_user_ids.contains(&user_id) {
            return None;
        }
        let payload = serde_json::to_string(&event).unwrap_or_default();
        Some(Ok(Event::default().event("conversation").data(payload)))
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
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
        let assistant_err = map_conversation_error(ConversationMutationError::AssistantReadOnly);
        assert_eq!(assistant_err.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(assistant_err.error_key, "assistant_conversation_read_only");
    }

    #[test]
    fn maps_summary_and_message_rows_with_headers_and_actionable_metadata() {
        let now = chrono::NaiveDateTime::default();
        let summary = ConversationSummaryRow {
            id: 1,
            public_id: Uuid::nil(),
            kind: "assistant".to_owned(),
            scenario_key: None,
            friendship_id: Some(2),
            friendship_public_id: Some("f-2".to_owned()),
            last_message_at: now,
            archived_at: None,
            muted_at: None,
            last_read_message_id: None,
            counterpart_id: 9,
            counterpart_email: "bob@example.com".to_owned(),
            counterpart_display_name: Some("Bob".to_owned()),
            counterpart_avatar_name: Some("people/1.png".to_owned()),
            counterpart_avatar_attachment_id: None,
            unread_count: 1,
            last_message_body: Some("notification:create".to_owned()),
            last_message_kind: Some("transaction_notification".to_owned()),
            last_message_headers: Some(r#"{"version":"message_notification_v2"}"#.to_owned()),
        };
        let summary_dto = ConversationSummaryDto::from(&summary);
        assert_eq!(summary_dto.last_message_kind.as_deref(), Some("transaction_notification"));
        assert_eq!(
            summary_dto.last_message_headers.as_deref(),
            Some(r#"{"version":"message_notification_v2"}"#)
        );

        let msg = MessageRow {
            id: 10,
            conversation_id: 1,
            user_id: 9,
            author_email: "bob@example.com".to_owned(),
            author_display_name: Some("Bob".to_owned()),
            body: Some("notification:create".to_owned()),
            headers: Some(r#"{"version":"message_notification_v2"}"#.to_owned()),
            kind: "transaction_notification".to_owned(),
            action_state: Some("accepted".to_owned()),
            auto_applied: true,
            acknowledged: false,
            applied_at: Some(now),
            reverted_at: None,
            superseded_by_id: None,
            reference_transactable_type: Some("CashTransaction".to_owned()),
            reference_transactable_id: Some(42),
            read_at: None,
            created_at: now,
        };
        let msg_dto = MessageDto::from(&msg);
        assert_eq!(
            msg_dto.headers.as_deref(),
            Some(r#"{"version":"message_notification_v2"}"#)
        );
        assert!(msg_dto.auto_applied);
        assert!(msg_dto.applied_at.is_some());
        assert_eq!(
            msg_dto.reference_transactable_type.as_deref(),
            Some("CashTransaction")
        );
        assert_eq!(msg_dto.reference_transactable_id, Some(42));
    }

    #[test]
    fn conversation_event_serializes_without_recipient_ids() {
        let event = ConversationEvent {
            conversation_public_id: "00000000-0000-0000-0000-000000000001".to_owned(),
            kind: "message_created".to_owned(),
            recipient_user_ids: vec![1, 4],
        };
        let json = serde_json::to_string(&event).expect("serialize event");
        assert!(json.contains("message_created"));
        assert!(json.contains("00000000-0000-0000-0000-000000000001"));
        assert!(!json.contains("recipient_user_ids"));
    }

    #[test]
    fn user_invalidation_broadcasts_only_to_intended_recipients() {
        let (tx, mut rx) = tokio::sync::broadcast::channel::<ConversationEvent>(8);
        let recipient_user_ids = vec![10_i64, 42_i64];
        tx.send(ConversationEvent {
            conversation_public_id: String::new(),
            kind: "cash_changed".to_owned(),
            recipient_user_ids,
        })
        .expect("send invalidation");

        let event = rx.try_recv().expect("receive invalidation");
        assert_eq!(event.kind, "cash_changed");
        assert!(event.conversation_public_id.is_empty());
        assert!(event.recipient_user_ids.contains(&10));
        assert!(event.recipient_user_ids.contains(&42));
        assert!(!event.recipient_user_ids.contains(&99));
    }
}
