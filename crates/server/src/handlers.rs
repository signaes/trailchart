//! Request handlers. Every one of them authenticates before it does anything.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, header::AUTHORIZATION},
};
use trailchart_state::CardEvent;
use trailchart_store::{Board, CardView, Outcome, Scope, TokenIdentity, TokenRow};

use crate::error::ApiError;
use crate::{AppState, now};
use trailchart_protocol::{CommandRequest, CreateCard};

/// Resolve the bearer token in `headers`.
pub fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<TokenIdentity, ApiError> {
    let raw = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let token = raw
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or(ApiError::Unauthorized)?;
    let store = state.lock();
    store.authenticate(token)?.ok_or(ApiError::Unauthorized)
}

fn require_human(identity: &TokenIdentity) -> Result<(), ApiError> {
    if identity.scope == Scope::Human {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "this endpoint requires a human-scope token".to_owned(),
        ))
    }
}

/// Liveness probe, no token.
pub async fn health() -> &'static str {
    "ok"
}

/// Every card, newest activity first.
pub async fn list_cards(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<CardView>>, ApiError> {
    authenticate(&state, &headers)?;
    let store = state.lock();
    Ok(Json(store.all()?))
}

/// One card.
pub async fn get_card(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<CardView>, ApiError> {
    authenticate(&state, &headers)?;
    let store = state.lock();
    store.get(&id)?.map(Json).ok_or(ApiError::NotFound(id))
}

/// Create a card.
pub async fn create_card(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateCard>,
) -> Result<Json<CardView>, ApiError> {
    authenticate(&state, &headers)?;
    let title = body.title.unwrap_or_else(|| body.id.clone());
    let mut store = state.lock();
    Ok(Json(store.create(
        &body.id,
        &title,
        body.body.as_deref(),
        now(),
    )?))
}

/// A token speaks only for itself.
///
/// The CLI sends the actor it intends to act as; if that is not who the token
/// belongs to, the request is refused. Without this, `--as opencode` with
/// hermes' token would silently succeed as hermes, and an agent would believe it
/// had done something it had not.
fn require_self(identity: &TokenIdentity, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(raw) = headers
        .get("x-trailchart-actor")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
    else {
        return Ok(());
    };
    let me = identity.actor.label();
    if raw == me {
        Ok(())
    } else {
        Err(ApiError::Forbidden(format!(
            "this token is {me}, not {raw}; the actor must match the token"
        )))
    }
}

/// Apply one command.
pub async fn apply_command(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<CommandRequest>,
) -> Result<Json<Outcome>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_self(&identity, &headers)?;
    let validated = request.validate()?;
    if validated.human_only {
        require_human(&identity)?;
    }
    let mut store = state.lock();
    Ok(Json(store.apply(
        &id,
        &identity.actor,
        &validated.command,
        &validated.event_id,
        now(),
    )?))
}

/// The board, bucketed for a human.
pub async fn board(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Board>, ApiError> {
    authenticate(&state, &headers)?;
    let store = state.lock();
    Ok(Json(store.board(now())?))
}

/// Recent events.
pub async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Vec<CardEvent>>, ApiError> {
    authenticate(&state, &headers)?;
    let limit = params
        .get("limit")
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(50)
        .min(500);
    let card = params.get("card").map(String::as_str);
    let store = state.lock();
    Ok(Json(store.events(card, limit)?))
}

/// Reclaim lapsed leases.
pub async fn settle(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<CardEvent>>, ApiError> {
    authenticate(&state, &headers)?;
    let mut store = state.lock();
    Ok(Json(store.settle(now())?))
}

/// Tokens, without their secrets.
pub async fn list_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<TokenRow>>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_human(&identity)?;
    let store = state.lock();
    Ok(Json(store.tokens()?))
}

/// Mint a token.
pub async fn add_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_human(&identity)?;

    let agent = body
        .get("agent")
        .and_then(|value| value.as_str())
        .ok_or_else(|| ApiError::Invalid("expected {\"agent\": \"...\"}".to_owned()))?;
    let scope = body
        .get("scope")
        .and_then(|value| value.as_str())
        .map(|raw| {
            Scope::parse(raw).ok_or_else(|| ApiError::Invalid(format!("unknown scope '{raw}'")))
        })
        .transpose()?
        .unwrap_or(Scope::Agent);

    let mut store = state.lock();
    let token = store.add_token(agent, scope, now())?;
    Ok(Json(serde_json::json!({
        "agent": agent,
        "scope": scope.as_str(),
        "token": token,
    })))
}

/// Revoke an agent's tokens.
pub async fn revoke_token(
    State(state): State<AppState>,
    Path(agent): Path<String>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_human(&identity)?;
    let mut store = state.lock();
    let revoked = store.revoke_token(&agent, now())?;
    Ok(Json(
        serde_json::json!({ "agent": agent, "revoked": revoked }),
    ))
}
