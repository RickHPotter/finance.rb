pub mod auth;
pub mod context;
pub mod error;
pub mod mailer;
pub mod password;
pub mod router;
pub mod routes;
pub mod spa;
pub mod state;

pub use auth::{BearerAuth, TokenClaims, TokenKind, issue_token, verify_token};
pub use context::{ActiveContext, CONTEXT_ID_HEADER};
pub use error::{ApiError, ApiErrorBody};
pub use router::{
    api_routes, build_router, build_router_with_embedded_spa, build_router_with_spa,
};
pub use spa::has_embedded_spa;
pub use state::AppState;
