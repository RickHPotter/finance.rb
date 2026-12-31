use finance_db::AppConfig;
use serde::Serialize;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
pub struct ConversationEvent {
    pub conversation_public_id: String,
    pub kind: String,
    #[serde(skip_serializing)]
    pub recipient_user_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: PgPool,
    pub conversation_tx: broadcast::Sender<ConversationEvent>,
}

impl AppState {
    #[must_use]
    pub fn new(config: AppConfig, db: PgPool) -> Self {
        let (conversation_tx, _) = broadcast::channel(256);
        Self {
            config: Arc::new(config),
            db,
            conversation_tx,
        }
    }

    pub fn publish_conversation_event(&self, event: ConversationEvent) {
        let _ = self.conversation_tx.send(event);
    }

    pub fn publish_user_invalidation(&self, kind: &str, recipient_user_ids: Vec<i64>) {
        if recipient_user_ids.is_empty() {
            return;
        }
        self.publish_conversation_event(ConversationEvent {
            conversation_public_id: String::new(),
            kind: kind.to_owned(),
            recipient_user_ids,
        });
    }
}
