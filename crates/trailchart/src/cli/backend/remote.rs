//! The multi-machine backend: everything goes through the HTTP API.

use crate::protocol::EventWire;
use crate::protocol::{CommandRequest, CreateCard, ReviewRequest};
use crate::state::{Actor, AgentId, CardEvent, Command};
use crate::store::{Board, CardView, Outcome, Project, Scope, TokenRow};
use serde_json::{Value, json};

use crate::cli::backend::{Backend, TokenTarget};
use crate::cli::error::CliError;

/// A backend that talks to a trailchart server.
pub struct Remote {
    base: String,
    token: String,
    project: Option<String>,
    http: reqwest::blocking::Client,
}

impl Remote {
    /// Build a client for `base`, authenticating with `token`.
    pub fn new(base: &str, token: String, project: Option<String>) -> Result<Self, CliError> {
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(concat!("trailchart/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| CliError::Transport(e.to_string()))?;
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            token,
            project,
            http,
        })
    }

    /// Send a request, optionally stating which actor it is for. The server
    /// refuses an actor that does not match the token, so an agent cannot
    /// silently act as another one.
    fn send_as(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        actor: Option<&Actor>,
    ) -> Result<Value, CliError> {
        let url = format!("{}{}", self.base, path);
        let request = match method {
            "GET" => self.http.get(&url),
            "POST" => self.http.post(&url),
            "DELETE" => self.http.delete(&url),
            other => return Err(CliError::Invalid(format!("unsupported method {other}"))),
        }
        .bearer_auth(&self.token);
        let request = match actor {
            Some(actor) => request.header("x-trailchart-actor", actor.label()),
            None => request,
        };
        let request = match body {
            Some(body) => request.json(&body),
            None => request,
        };
        let response = request
            .send()
            .map_err(|e| CliError::Transport(e.to_string()))?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if status.is_success() {
            if text.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&text)
                .map_err(|e| CliError::Transport(format!("unexpected response: {e}")));
        }
        Err(decode_error(status.as_u16(), &text))
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, CliError> {
        self.send_as(method, path, body, None)
    }

    /// Add the project filter to a read path, when one is set.
    fn query(&self, path: &str) -> String {
        match &self.project {
            Some(project) => format!("{path}?project={project}"),
            None => path.to_owned(),
        }
    }

    fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, CliError> {
        serde_json::from_value(value)
            .map_err(|e| CliError::Transport(format!("unexpected response shape: {e}")))
    }

    fn post_review(
        &self,
        reviewer: &AgentId,
        id: &str,
        request: &ReviewRequest,
    ) -> Result<Outcome, CliError> {
        let body = serde_json::to_value(request)
            .map_err(|e| CliError::Transport(format!("could not encode the review: {e}")))?;
        let path = format!("/api/v1/cards/{id}/review");
        let actor = Actor::Agent(reviewer.clone());
        Self::read(self.send_as("POST", &path, Some(body), Some(&actor))?)
    }
}

fn wire_events(wire: Vec<EventWire>) -> Result<Vec<CardEvent>, CliError> {
    wire.into_iter()
        .map(|event| {
            CardEvent::try_from(event)
                .map_err(|e| CliError::Transport(format!("unexpected response shape: {e}")))
        })
        .collect()
}

fn decode_error(status: u16, text: &str) -> CliError {
    let parsed: Option<Value> = serde_json::from_str(text).ok();
    let message = parsed
        .as_ref()
        .and_then(|v| v.get("message"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| text.trim().to_owned());
    match status {
        401 => CliError::Unauthorized,
        403 => CliError::Forbidden(message),
        404 => CliError::NotFound(message),
        409 => CliError::Conflict {
            expected: parsed
                .as_ref()
                .and_then(|v| v.get("expected"))
                .and_then(Value::as_u64)
                .unwrap_or(0),
            actual: parsed
                .as_ref()
                .and_then(|v| v.get("actual"))
                .and_then(Value::as_u64)
                .unwrap_or(0),
        },
        400 | 422 => CliError::Rejected(message),
        _ => CliError::Transport(format!("HTTP {status}: {message}")),
    }
}

/// Encode a command into the wire body the server parses.
///
/// The shape lives in `crate::protocol` with the test that pins it, so this
/// file cannot disagree with the server about what a verb looks like.
pub fn command_body(command: &Command, event_id: &str) -> Value {
    #[expect(
        clippy::expect_used,
        reason = "a protocol request is a plain struct of strings and numbers; serde_json cannot fail to encode it"
    )]
    serde_json::to_value(CommandRequest::from_command(command, event_id))
        .expect("a protocol request always serializes")
}

impl Backend for Remote {
    fn describe(&self) -> String {
        match self.project() {
            Some(project) => format!("server: {} (project {project})", self.base),
            None => format!("server: {}", self.base),
        }
    }

    fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }

    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError> {
        let card = CreateCard {
            id: id.to_owned(),
            title: Some(title.to_owned()),
            body: body.map(str::to_owned),
            project: self.project.clone(),
        };
        let body = serde_json::to_value(card)
            .map_err(|e| CliError::Transport(format!("could not encode the card: {e}")))?;
        Self::read(self.send("POST", "/api/v1/cards", Some(body))?)
    }

    fn create_in(
        &mut self,
        project: &str,
        id: &str,
        title: &str,
        body: Option<&str>,
    ) -> Result<CardView, CliError> {
        // The server still checks the token: a bound agent naming another
        // project is refused with 403, not redirected.
        let card = CreateCard {
            id: id.to_owned(),
            title: Some(title.to_owned()),
            body: body.map(str::to_owned),
            project: Some(project.to_owned()),
        };
        let body = serde_json::to_value(card)
            .map_err(|e| CliError::Transport(format!("could not encode the card: {e}")))?;
        Self::read(self.send("POST", "/api/v1/cards", Some(body))?)
    }

    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError> {
        match self.send("GET", &format!("/api/v1/cards/{id}"), None) {
            Ok(value) => Ok(Some(Self::read(value)?)),
            Err(CliError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn projects(&mut self) -> Result<Vec<Project>, CliError> {
        Self::read(self.send("GET", "/api/v1/projects", None)?)
    }

    fn create_project(&mut self, slug: &str, title: Option<&str>) -> Result<Project, CliError> {
        let body = json!({ "slug": slug, "title": title });
        Self::read(self.send("POST", "/api/v1/projects", Some(body))?)
    }

    fn all(&mut self) -> Result<Vec<CardView>, CliError> {
        Self::read(self.send("GET", &self.query("/api/v1/cards"), None)?)
    }

    fn board(&mut self) -> Result<Board, CliError> {
        Self::read(self.send("GET", &self.query("/api/v1/board"), None)?)
    }

    fn apply(
        &mut self,
        actor: &Actor,
        id: &str,
        command: &Command,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        let body = command_body(command, event_id);
        let path = format!("/api/v1/cards/{id}/commands");
        Self::read(self.send_as("POST", &path, Some(body), Some(actor))?)
    }

    fn settle(&mut self) -> Result<Vec<CardEvent>, CliError> {
        let wire: Vec<EventWire> =
            Self::read(self.send("POST", &self.query("/api/v1/settle"), None)?)?;
        wire_events(wire)
    }

    fn review(
        &mut self,
        reviewer: &AgentId,
        id: &str,
        expected_version: u64,
        evidence: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        let request = ReviewRequest {
            expected_version,
            evidence: Some(evidence.to_owned()),
            reject: false,
            reason: None,
            event_id: event_id.to_owned(),
        };
        self.post_review(reviewer, id, &request)
    }

    fn reject_review(
        &mut self,
        reviewer: &AgentId,
        id: &str,
        expected_version: u64,
        reason: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        let request = ReviewRequest {
            expected_version,
            evidence: None,
            reject: true,
            reason: Some(reason.to_owned()),
            event_id: event_id.to_owned(),
        };
        self.post_review(reviewer, id, &request)
    }

    fn events(
        &mut self,
        card: Option<&str>,
        actor: Option<&str>,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<CardEvent>, CliError> {
        let mut path = format!("/api/v1/events?limit={limit}");
        if let Some(card) = card {
            path.push_str(&format!("&card={card}"));
        }
        if let Some(actor) = actor {
            path.push_str(&format!("&actor={actor}"));
        }
        if let Some(since) = since {
            path.push_str(&format!("&since={since}"));
        }
        let wire: Vec<EventWire> = Self::read(self.send("GET", &path, None)?)?;
        wire_events(wire)
    }

    fn add_token(
        &mut self,
        agent: &str,
        scope: Scope,
        project: Option<&str>,
    ) -> Result<String, CliError> {
        let body = json!({ "agent": agent, "scope": scope.as_str(), "project": project });
        let value = self.send("POST", "/api/v1/tokens", Some(body))?;
        value
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| CliError::Transport("server did not return a token".to_owned()))
    }

    fn revoke_tokens(&mut self, target: TokenTarget<'_>) -> Result<usize, CliError> {
        // The path form keeps its meaning; the handle rides a query because a
        // path segment cannot say whether it is an agent or a handle.
        let path = match target {
            TokenTarget::Agent(agent) => format!("/api/v1/tokens/{agent}"),
            TokenTarget::Handle(handle) => format!("/api/v1/tokens?id={handle}"),
        };
        let value = self.send("DELETE", &path, None)?;
        Ok(value
            .get("revoked")
            .and_then(Value::as_u64)
            .unwrap_or_default() as usize)
    }

    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError> {
        Self::read(self.send("GET", "/api/v1/tokens", None)?)
    }
}
