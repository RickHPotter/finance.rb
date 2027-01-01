use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::routing::{get, patch, post};
use finance_db::{AppConfig, AppEnv};
use std::path::PathBuf;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::context::CONTEXT_ID_HEADER;
use crate::error::ApiError;
use crate::routes::{
    allocation_mutations, attachments, audits, auth, balances, budgets, card_transactions,
    cards_and_banks, cash_transactions, categories, contexts, contract, conversations, entities,
    exchanges, fiscal_drafts, fiscal_imports, friendships, health, investments, ledger_shares,
    line_items, monthly_analysis, piggy_banks, profile, references, reminders, subscriptions,
};
use crate::spa::serve_embedded_spa;
use crate::state::AppState;

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

pub fn api_routes() -> Router<AppState> {
    auth_and_social_routes()
        .merge(data_routes())
        .merge(ledger_routes())
        .merge(audit_exchange_and_piggy_routes())
        .merge(fiscal_and_reminder_routes())
        .fallback(not_found_fallback)
}

fn auth_and_social_routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(health::liveness))
        .route("/health/ready", get(health::readiness))
        .route("/readiness", get(health::readiness))
        .route("/health_check/diagnostics", get(health::diagnostics))
        .route(
            "/health_check/checks/{check_key}/repair",
            post(health::repair_check),
        )
        .route("/health_check/repair_all", post(health::repair_all))
        .route("/contract", get(contract::show))
        .route("/auth/login", post(auth::login))
        .route("/auth/register", post(auth::register))
        .route("/auth/password/forgot", post(auth::forgot_password))
        .route("/auth/password/reset", post(auth::reset_password))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/me", get(auth::me))
        .route("/contexts", get(contexts::index).post(contexts::create))
        .route(
            "/contexts/{id}",
            get(contexts::show).delete(contexts::destroy),
        )
        .route("/contexts/{id}/archive", patch(contexts::archive))
        .route("/contexts/{id}/unarchive", patch(contexts::unarchive))
        .route("/contexts/{id}/switch", patch(contexts::switch))
        .route("/profile", get(profile::show).patch(profile::update))
        .route("/preferences/locale", patch(profile::update_locale))
        .route(
            "/friendships",
            get(friendships::index).post(friendships::create),
        )
        .route(
            "/friendships/{public_id}",
            patch(friendships::update).delete(friendships::destroy),
        )
        .route(
            "/conversations",
            get(conversations::index).post(conversations::create),
        )
        .route("/conversations/stream", get(conversations::stream))
        .route("/conversations/{public_id}", get(conversations::show))
        .route(
            "/conversations/{public_id}/messages",
            post(conversations::send_message),
        )
        .route(
            "/conversations/{public_id}/archive",
            patch(conversations::archive),
        )
        .route(
            "/conversations/{public_id}/unarchive",
            patch(conversations::unarchive),
        )
        .route("/conversations/{public_id}/mute", patch(conversations::mute))
        .route(
            "/conversations/{public_id}/unmute",
            patch(conversations::unmute),
        )
        .route(
            "/conversations/{public_id}/read",
            patch(conversations::mark_read),
        )
        .route(
            "/conversations/{public_id}/messages/{message_id}/actions",
            post(conversations::execute_action),
        )
}

fn data_routes() -> Router<AppState> {
    Router::new()
        .route("/banks", get(cards_and_banks::banks_index))
        .route("/cards", get(cards_and_banks::cards_index))
        .route(
            "/user_bank_accounts",
            get(cards_and_banks::bank_accounts_index)
                .post(cards_and_banks::bank_accounts_create),
        )
        .route(
            "/user_bank_accounts/{id}",
            get(cards_and_banks::bank_accounts_show)
                .patch(cards_and_banks::bank_accounts_update)
                .delete(cards_and_banks::bank_accounts_destroy),
        )
        .route(
            "/user_bank_accounts/{id}/active",
            patch(cards_and_banks::bank_accounts_set_active),
        )
        .route(
            "/user_cards",
            get(cards_and_banks::user_cards_index).post(cards_and_banks::user_cards_create),
        )
        .route(
            "/user_cards/{id}",
            get(cards_and_banks::user_cards_show)
                .patch(cards_and_banks::user_cards_update)
                .delete(cards_and_banks::user_cards_destroy),
        )
        .route(
            "/user_cards/{id}/references",
            get(cards_and_banks::user_card_references_index)
                .post(cards_and_banks::user_card_references_resolve),
        )
        .route(
            "/user_cards/{id}/references/{ref_id}",
            patch(references::update),
        )
        .route(
            "/user_cards/{id}/references/merge",
            post(references::merge),
        )
}

#[allow(clippy::too_many_lines)]
fn ledger_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/cash_transactions",
            get(cash_transactions::index).post(cash_transactions::create),
        )
        .route(
            "/cash_installments",
            get(cash_transactions::installments_index),
        )
        .route(
            "/cash_installments/pay_multiple",
            post(cash_transactions::pay_multiple),
        )
        .route(
            "/cash_installments/transfer_multiple",
            post(cash_transactions::transfer_multiple),
        )
        .route(
            "/cash_transactions/{id}",
            get(cash_transactions::show)
                .patch(cash_transactions::update)
                .delete(cash_transactions::destroy),
        )
        .route(
            "/cash_transactions/{id}/installments/{inst_id}/toggle_paid",
            patch(cash_transactions::toggle_installment_paid),
        )
        .route(
            "/card_transactions",
            get(card_transactions::index).post(card_transactions::create),
        )
        .route(
            "/card_installments",
            get(card_transactions::installments_index),
        )
        .route(
            "/card_transactions/pay_in_advance",
            post(card_transactions::pay_in_advance),
        )
        .route(
            "/card_transactions/{id}",
            get(card_transactions::show)
                .patch(card_transactions::update)
                .delete(card_transactions::destroy),
        )
        .route(
            "/card_transactions/{id}/installments/{inst_id}/toggle_paid",
            patch(card_transactions::toggle_installment_paid),
        )
        .route(
            "/categories",
            get(categories::index).post(categories::create),
        )
        .route(
            "/categories/{id}",
            get(categories::show)
                .patch(categories::update)
                .delete(categories::destroy),
        )
        .route(
            "/categories/{id}/merge/preview",
            post(categories::merge_preview),
        )
        .route(
            "/categories/{id}/merge",
            post(categories::merge_apply),
        )
        .route(
            "/entities",
            get(entities::index).post(entities::create),
        )
        .route(
            "/entities/{id}",
            get(entities::show)
                .patch(entities::update)
                .delete(entities::destroy),
        )
        .route(
            "/entities/{id}/merge/preview",
            post(entities::merge_preview),
        )
        .route(
            "/entities/{id}/merge",
            post(entities::merge_apply),
        )
        .route(
            "/entities/{id}/ledger_shares",
            get(ledger_shares::index).post(ledger_shares::create),
        )
        .route(
            "/entities/{id}/ledger_shares/{public_id}/rotate",
            patch(ledger_shares::rotate),
        )
        .route(
            "/entities/{id}/ledger_shares/{public_id}",
            axum::routing::delete(ledger_shares::destroy),
        )
        .route(
            "/ledgers/internal/{entity_public_id}",
            get(ledger_shares::internal_entity_book),
        )
        .route(
            "/public/ledgers/alias/{alias}",
            get(ledger_shares::public_alias_book),
        )
        .route(
            "/public/ledgers/shared/{share_token}",
            get(ledger_shares::external_share_book),
        )
        .route("/budgets", get(budgets::index).post(budgets::create))
        .route("/budgets/bulk", post(budgets::bulk_update))
        .route(
            "/budgets/{id}",
            get(budgets::show)
                .patch(budgets::update)
                .delete(budgets::destroy),
        )
        .route("/monthly_analysis", get(monthly_analysis::show))
        .route("/balances/overview", get(balances::overview))
}

fn audit_exchange_and_piggy_routes() -> Router<AppState> {
    Router::new()
        .route("/audit_operations", get(audits::operations_index))
        .route("/audit_operations/{id}", get(audits::operations_show))
        .route(
            "/audit_operations/{id}/rollback/preview",
            post(audits::rollback_preview),
        )
        .route(
            "/audit_operations/{id}/rollback",
            post(audits::rollback_execute),
        )
        .route("/audit_versions", get(audits::versions_index))
        .route(
            "/entity_transactions",
            get(exchanges::index).post(exchanges::upsert),
        )
        .route(
            "/entity_transactions/{id}",
            axum::routing::delete(exchanges::destroy),
        )
        .route(
            "/line_items",
            get(line_items::index).put(line_items::replace),
        )
        .route("/investment_types", get(investments::list_types))
        .route("/investments", get(investments::index).post(investments::create))
        .route(
            "/investments/{id}",
            get(investments::show)
                .patch(investments::update)
                .delete(investments::destroy),
        )
        .route(
            "/piggy_banks",
            get(piggy_banks::index).post(piggy_banks::create),
        )
        .route(
            "/piggy_banks/{id}",
            get(piggy_banks::show)
                .patch(piggy_banks::update)
                .delete(piggy_banks::destroy),
        )
        .route(
            "/piggy_bank_reconciliations/preview",
            post(piggy_banks::preview_reconciliation),
        )
        .route(
            "/piggy_bank_reconciliations/apply",
            post(piggy_banks::apply_reconciliation),
        )
        .route(
            "/subscriptions",
            get(subscriptions::index).post(subscriptions::create),
        )
        .route(
            "/subscriptions/bulk",
            post(subscriptions::bulk_update),
        )
        .route(
            "/subscriptions/{id}",
            get(subscriptions::show)
                .patch(subscriptions::update)
                .delete(subscriptions::destroy),
        )
        .route(
            "/subscriptions/{id}/transition",
            post(subscriptions::transition),
        )
        .route(
            "/subscriptions/{id}/attach",
            post(subscriptions::attach),
        )
        .route(
            "/allocation_mutations/preview",
            post(allocation_mutations::preview),
        )
        .route(
            "/allocation_mutations/apply",
            post(allocation_mutations::apply),
        )
}

fn fiscal_and_reminder_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/attachments",
            get(attachments::index)
                .post(attachments::upload)
                .layer(DefaultBodyLimit::max(11 * 1024 * 1024)),
        )
        .route(
            "/attachments/{id}",
            get(attachments::download).delete(attachments::destroy),
        )
        .route(
            "/fiscal_imports/parse",
            post(fiscal_imports::parse).layer(DefaultBodyLimit::max(11 * 1024 * 1024)),
        )
        .route("/fiscal_document_links", post(fiscal_imports::link_document))
        .route(
            "/fiscal_drafts",
            get(fiscal_drafts::index).post(fiscal_drafts::create),
        )
        .route(
            "/fiscal_drafts/{id}",
            get(fiscal_drafts::show).delete(fiscal_drafts::destroy),
        )
        .route(
            "/fiscal_drafts/{id}/retry_ocr",
            post(fiscal_drafts::retry_ocr),
        )
        .route(
            "/fiscal_drafts/{id}/convert_cash",
            post(fiscal_drafts::convert_cash),
        )
        .route(
            "/fiscal_drafts/{id}/convert_card",
            post(fiscal_drafts::convert_card),
        )
        .route(
            "/fiscal_drafts/ocr_upload",
            post(fiscal_drafts::ocr_upload).layer(DefaultBodyLimit::max(11 * 1024 * 1024)),
        )
        .route(
            "/push_subscriptions",
            get(reminders::push_index).post(reminders::push_upsert),
        )
        .route(
            "/push_subscriptions/{id}",
            axum::routing::delete(reminders::push_destroy),
        )
        .route("/reminders/due_payments", get(reminders::due_payments))
}

pub fn build_router(state: AppState) -> Router {
    build_router_with_spa_mode(state, None, false)
}

pub fn build_router_with_spa(state: AppState, spa_dist_dir: Option<PathBuf>) -> Router {
    build_router_with_spa_mode(state, spa_dist_dir, true)
}

pub fn build_router_with_embedded_spa(state: AppState) -> Router {
    build_router_with_spa_mode(state, None, true)
}

fn build_router_with_spa_mode(
    state: AppState,
    spa_dist_dir: Option<PathBuf>,
    enable_embedded_fallback: bool,
) -> Router {
    let cors = build_cors_layer(&state.config);

    let api_router = Router::new()
        .route("/up", get(health::readiness))
        .nest("/api/v1", api_routes())
        .with_state(state);

    let router = match spa_dist_dir {
        Some(dir) if dir.is_dir() => {
            let index = dir.join("index.html");
            let serve_spa = ServeDir::new(&dir).fallback(ServeFile::new(index));
            api_router.fallback_service(serve_spa)
        }
        _ if enable_embedded_fallback => api_router.fallback(serve_embedded_spa),
        _ => api_router.fallback(not_found_fallback),
    };

    router
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
        .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid))
}

fn build_cors_layer(config: &AppConfig) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            REQUEST_ID_HEADER,
            CONTEXT_ID_HEADER,
        ]);

    match config.env {
        AppEnv::Development | AppEnv::Test => base.allow_origin(Any),
        AppEnv::Homolog | AppEnv::Production => {
            // Single-binary SPA serves same-origin; Tauri desktop and configured hosts are explicitly allowed.
            let mut origins: Vec<HeaderValue> = [
                "https://30fev.com",
                "https://rust.30fev.com",
                "https://homolog.30fev.com",
                "tauri://localhost",
                "http://tauri.localhost",
                "https://tauri.localhost",
            ]
            .into_iter()
            .map(|origin| origin.parse().expect("valid static origin"))
            .collect();

            if let Some(ref host) = config.app_host {
                let candidate = format!("https://{host}");
                if let Ok(value) = candidate.parse::<HeaderValue>()
                    && !origins.contains(&value)
                {
                    origins.push(value);
                }
            }

            for raw in &config.cors_allowed_origins {
                let trimmed = raw.trim();
                if !trimmed.is_empty()
                    && let Ok(value) = trimmed.parse::<HeaderValue>()
                    && !origins.contains(&value)
                {
                    origins.push(value);
                }
            }

            base.allow_origin(origins)
        }
    }
}

async fn not_found_fallback() -> ApiError {
    ApiError::not_found("route")
}
