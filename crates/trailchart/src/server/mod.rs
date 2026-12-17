//! HTTP API for trailchart: the same state machine the CLI uses, reached over
//! the network with bearer tokens.

mod access;
mod error;
mod handlers;

use std::sync::{Arc, Mutex, MutexGuard};

use crate::store::Store;
use axum::{
    Router,
    routing::{delete, get, post},
};

pub use error::ApiError;
pub use handlers::authenticate;

/// Shared server state: one database, one writer.
pub struct App {
    store: Mutex<Store>,
}

/// The handle axum carries around.
pub type AppState = Arc<App>;

impl App {
    /// Wrap a store.
    pub fn new(store: Store) -> AppState {
        Arc::new(Self {
            store: Mutex::new(store),
        })
    }

    /// Take the write lock. A poisoned lock still yields the store: the
    /// database, not the mutex, is the source of truth.
    pub fn lock(&self) -> MutexGuard<'_, Store> {
        self.store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Current unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Build the router. Split out so tests can drive it without a socket.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(handlers::health))
        .route(
            "/api/v1/cards",
            get(handlers::list_cards).post(handlers::create_card),
        )
        .route("/api/v1/cards/{id}", get(handlers::get_card))
        .route("/api/v1/cards/{id}/commands", post(handlers::apply_command))
        .route("/api/v1/cards/{id}/review", post(handlers::review_card))
        .route("/api/v1/board", get(handlers::board))
        .route(
            "/api/v1/projects",
            get(handlers::list_projects).post(handlers::create_project),
        )
        .route("/api/v1/events", get(handlers::events))
        .route("/api/v1/settle", post(handlers::settle))
        .route(
            "/api/v1/tokens",
            get(handlers::list_tokens)
                .post(handlers::add_token)
                .delete(handlers::revoke_one_token),
        )
        .route("/api/v1/tokens/{agent}", delete(handlers::revoke_token))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}
