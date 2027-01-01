use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use finance_db::{
    FriendshipMutationError, FriendshipRow, create_friendship, list_friendships_for_user,
    parse_auto_accept_policy, remove_friendship, update_friendship,
};
use finance_domain::ErrorCode;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::auth::BearerAuth;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct CreateFriendshipRequest {
    pub identifier: String,
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
pub struct UpdateFriendshipRequest {
    #[ts(optional)]
    pub state: Option<String>,
    #[ts(optional)]
    pub auto_accept_actionable_messages: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FriendshipCounterpartDto {
    #[ts(type = "number")]
    pub id: i64,
    pub public_id: String,
    pub email: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FriendshipDto {
    pub public_id: String,
    pub state: String,
    pub is_requester: bool,
    pub auto_accept_actionable_messages: bool,
    pub counterpart: FriendshipCounterpartDto,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct FriendshipListResponse {
    pub friendships: Vec<FriendshipDto>,
}

impl FriendshipDto {
    #[must_use]
    pub fn from_row(row: &FriendshipRow, viewer_user_id: i64) -> Self {
        Self {
            public_id: row.public_id.clone(),
            state: row.state.clone(),
            is_requester: row.user_id == viewer_user_id,
            auto_accept_actionable_messages: parse_auto_accept_policy(&row.policies),
            counterpart: FriendshipCounterpartDto {
                id: row.counterpart_id,
                public_id: row.counterpart_public_id.clone(),
                email: row.counterpart_email.clone(),
                display_name: row.counterpart_display_name.clone(),
            },
            created_at: row.created_at.and_utc().to_rfc3339(),
            updated_at: row.updated_at.and_utc().to_rfc3339(),
        }
    }
}

fn map_friendship_error(err: FriendshipMutationError) -> ApiError {
    match err {
        FriendshipMutationError::TargetUserNotFound => ApiError::not_found("user"),
        FriendshipMutationError::CannotFriendSelf => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "cannot_friend_self",
        ),
        FriendshipMutationError::AlreadyExists => ApiError::new(
            StatusCode::CONFLICT,
            ErrorCode::Conflict,
            "friendship_already_exists",
        ),
        FriendshipMutationError::InvalidState => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_friendship_state",
        ),
        FriendshipMutationError::InvalidTransition => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "invalid_friendship_transition",
        ),
        FriendshipMutationError::CannotCancelReceivedRequest => ApiError::new(
            StatusCode::FORBIDDEN,
            ErrorCode::Forbidden,
            "cannot_cancel_received_request",
        ),
        FriendshipMutationError::PolicyRequiresAccepted => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorCode::Validation,
            "friendship_not_accepted",
        ),
    }
}

pub async fn index(
    State(state): State<AppState>,
    auth: BearerAuth,
) -> Result<Json<FriendshipListResponse>, ApiError> {
    let rows = list_friendships_for_user(&state.db, auth.user_id).await?;
    let friendships = rows
        .iter()
        .map(|row| FriendshipDto::from_row(row, auth.user_id))
        .collect();

    Ok(Json(FriendshipListResponse { friendships }))
}

pub async fn create(
    State(state): State<AppState>,
    auth: BearerAuth,
    Json(payload): Json<CreateFriendshipRequest>,
) -> Result<(StatusCode, Json<FriendshipDto>), ApiError> {
    let created = create_friendship(&state.db, auth.user_id, &payload.identifier)
        .await?
        .map_err(map_friendship_error)?;

    Ok((
        StatusCode::CREATED,
        Json(FriendshipDto::from_row(&created, auth.user_id)),
    ))
}

pub async fn update(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(public_id): Path<String>,
    Json(payload): Json<UpdateFriendshipRequest>,
) -> Result<Json<FriendshipDto>, ApiError> {
    let updated = update_friendship(
        &state.db,
        auth.user_id,
        &public_id,
        payload.state.as_deref(),
        payload.auto_accept_actionable_messages,
    )
    .await?
    .ok_or_else(|| ApiError::not_found("friendship"))?
    .map_err(map_friendship_error)?;

    Ok(Json(FriendshipDto::from_row(&updated, auth.user_id)))
}

pub async fn destroy(
    State(state): State<AppState>,
    auth: BearerAuth,
    Path(public_id): Path<String>,
) -> Result<Json<FriendshipDto>, ApiError> {
    let removed = remove_friendship(&state.db, auth.user_id, &public_id)
        .await?
        .ok_or_else(|| ApiError::not_found("friendship"))?
        .map_err(map_friendship_error)?;

    Ok(Json(FriendshipDto::from_row(&removed, auth.user_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_friendship_errors_to_expected_http_statuses() {
        assert_eq!(
            map_friendship_error(FriendshipMutationError::TargetUserNotFound).status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            map_friendship_error(FriendshipMutationError::AlreadyExists).status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            map_friendship_error(FriendshipMutationError::CannotCancelReceivedRequest).status,
            StatusCode::FORBIDDEN
        );
    }
}
