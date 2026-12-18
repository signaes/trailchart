//! Request handlers. Every one of them authenticates before it does anything.

use std::collections::HashMap;

use crate::store::{
    Board, CardView, DEFAULT_PROJECT, Outcome, Project, Scope, TokenIdentity, TokenRow,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, header::AUTHORIZATION},
};

use crate::protocol::{CommandRequest, CreateCard, EventWire, ReviewRequest, ValidatedReview};
use crate::server::access;
use crate::server::error::ApiError;
use crate::server::{AppState, now};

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

/// A project is board structure, not a verdict.
///
/// An unbound token may partition the board, agent or human alike; a token bound
/// to one project acts only inside it, so creating another is the same refusal
/// `access.rs` gives a card write. Humans are never bound, so they pass here too.
fn require_may_create_project(identity: &TokenIdentity) -> Result<(), ApiError> {
    match identity.bound_project() {
        None => Ok(()),
        Some(bound) => Err(ApiError::Forbidden(format!(
            "this token is bound to project '{bound}'; it cannot create another project"
        ))),
    }
}

/// `?project=slug`: narrow a read to one project.
fn project_of(params: &HashMap<String, String>) -> Option<&str> {
    params
        .get("project")
        .map(String::as_str)
        .map(str::trim)
        .filter(|slug| !slug.is_empty())
}

/// Liveness probe, no token.
pub async fn health() -> &'static str {
    "ok"
}

/// Every card, newest activity first, optionally for one project.
pub async fn list_cards(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Vec<CardView>>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    let project = access::read_project(&identity, project_of(&params))?;
    let store = state.lock();
    Ok(Json(store.all(project.as_deref())?))
}

/// One card.
pub async fn get_card(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<CardView>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    let store = state.lock();
    let card = store
        .get(&id)?
        .ok_or_else(|| ApiError::NotFound(format!("no card '{id}'")))?;
    access::check_card(&identity, &card)?;
    Ok(Json(card))
}

/// Create a card.
pub async fn create_card(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateCard>,
) -> Result<Json<CardView>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    let title = body.title.unwrap_or_else(|| body.id.clone());
    let project = access::write_project(&identity, body.project.as_deref(), DEFAULT_PROJECT)?;
    let mut store = state.lock();
    Ok(Json(store.create_as(
        &project,
        &body.id,
        &title,
        body.body.as_deref(),
        &identity.actor,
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
    // The write path is where the bind must bite: an agent token for one
    // project must not move a card that lives in another.
    let card = store
        .get(&id)?
        .ok_or_else(|| ApiError::NotFound(format!("no card '{id}'")))?;
    access::check_card(&identity, &card)?;
    Ok(Json(store.apply(
        &id,
        &identity.actor,
        &validated.command,
        &validated.event_id,
        now(),
    )?))
}

/// Review a done card: annotate it with evidence, or reject it to in_progress.
///
/// An agent token may call this; independence (reviewer != owner) and the
/// version binding are enforced by the same pure rules the local store uses.
pub async fn review_card(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ReviewRequest>,
) -> Result<Json<Outcome>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_self(&identity, &headers)?;
    access::require_may_review(&identity)?;
    let event_id = if request.event_id.trim().is_empty() {
        uuid::Uuid::new_v4().simple().to_string()
    } else {
        request.event_id.clone()
    };
    let validated = request.validate()?;
    let reviewer = identity
        .actor
        .agent()
        .cloned()
        .ok_or_else(|| ApiError::Forbidden("review requires an agent identity".to_owned()))?;
    let mut store = state.lock();
    let card = store
        .get(&id)?
        .ok_or_else(|| ApiError::NotFound(format!("no card '{id}'")))?;
    access::check_card(&identity, &card)?;
    let outcome = match validated {
        ValidatedReview::Approve {
            expected_version,
            evidence,
        } => store.review(
            &id,
            &reviewer,
            expected_version,
            &evidence,
            &event_id,
            now(),
        )?,
        ValidatedReview::Reject {
            expected_version,
            reason,
        } => store.reject_review(&id, &reviewer, expected_version, &reason, &event_id, now())?,
    };
    Ok(Json(outcome))
}

/// The board, bucketed for a human, optionally for one project.
pub async fn board(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Board>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    let project = access::read_project(&identity, project_of(&params))?;
    let store = state.lock();
    Ok(Json(store.board(project.as_deref(), now())?))
}

/// The projects on this board, with card counts.
pub async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Project>>, ApiError> {
    authenticate(&state, &headers)?;
    let store = state.lock();
    Ok(Json(store.projects()?))
}

/// Body of `POST /api/v1/projects`.
#[derive(Debug, serde::Deserialize)]
pub struct NewProject {
    /// Slug; becomes the prefix of its card ids.
    pub slug: String,
    /// Human-facing title.
    #[serde(default)]
    pub title: Option<String>,
}

/// Create a project. Structural change: humans only.
pub async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<NewProject>,
) -> Result<Json<Project>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_may_create_project(&identity)?;
    let mut store = state.lock();
    Ok(Json(store.create_project(
        &body.slug,
        body.title.as_deref(),
        now(),
    )?))
}

/// Recent events.
pub async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Vec<EventWire>>, ApiError> {
    authenticate(&state, &headers)?;
    // Zero means "everything"; anything else is capped so one caller cannot pull
    // an unbounded history by accident.
    let limit = match params.get("limit").and_then(|raw| raw.parse::<u32>().ok()) {
        Some(0) => 0,
        Some(other) => other.min(500),
        None => 50,
    };
    let card = params.get("card").map(String::as_str);
    let actor = params.get("actor").map(String::as_str);
    let since = params.get("since").and_then(|raw| raw.parse::<i64>().ok());
    let store = state.lock();
    let events: Vec<EventWire> = store
        .events(card, actor, since, limit)?
        .iter()
        .map(EventWire::from)
        .collect();
    Ok(Json(events))
}

/// Reclaim lapsed leases, optionally within one project.
pub async fn settle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Vec<EventWire>>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    let project = access::read_project(&identity, project_of(&params))?;
    let mut store = state.lock();
    let events: Vec<EventWire> = store
        .settle(project.as_deref(), now())?
        .iter()
        .map(EventWire::from)
        .collect();
    Ok(Json(events))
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
    let project = body
        .get("project")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|slug| !slug.is_empty());

    let mut store = state.lock();
    let token = store.add_token(agent, scope, project, now())?;
    Ok(Json(serde_json::json!({
        "agent": agent,
        "scope": scope.as_str(),
        "project": project,
        "token": token,
    })))
}

/// Revoke every active token an agent owns.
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

/// Revoke by handle: `DELETE /api/v1/tokens?id=<handle>`.
///
/// A handle names one row, so one leaked token no longer forces rotating every
/// token the agent owns. `?agent=` is accepted too, for symmetry with the path
/// form; naming both or neither is a usage error.
pub async fn revoke_one_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let identity = authenticate(&state, &headers)?;
    require_human(&identity)?;
    let mut store = state.lock();
    match (params.get("id"), params.get("agent")) {
        (Some(handle), None) => {
            let revoked = store.revoke_token_by_handle(handle, now())?;
            Ok(Json(
                serde_json::json!({ "handle": handle, "revoked": revoked }),
            ))
        }
        (None, Some(agent)) => {
            let revoked = store.revoke_token(agent, now())?;
            Ok(Json(
                serde_json::json!({ "agent": agent, "revoked": revoked }),
            ))
        }
        _ => Err(ApiError::Invalid(
            "name exactly one: ?id=<handle> or ?agent=<name>".to_owned(),
        )),
    }
}
