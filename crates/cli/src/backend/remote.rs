//! The multi-machine backend: everything goes through the HTTP API.

use serde_json::{Value, json};
use trailchart_state::{Actor, CardEvent, Command};
use trailchart_store::{Board, CardView, Outcome, Scope, TokenRow};

use crate::backend::Backend;
use crate::error::CliError;

/// A backend that talks to a trailchart server.
pub struct Remote {
    base: String,
    token: String,
    http: reqwest::blocking::Client,
}

impl Remote {
    /// Build a client for `base`, authenticating with `token`.
    pub fn new(base: String, token: String) -> Result<Self, CliError> {
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(concat!("trailchart/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| CliError::Transport(e.to_string()))?;
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            token,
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

    fn read<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, CliError> {
        serde_json::from_value(value)
            .map_err(|e| CliError::Transport(format!("unexpected response shape: {e}")))
    }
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

/// Translate a command into the wire body the server parses.
pub fn command_body(command: &Command, event_id: &str) -> Value {
    match command {
        Command::Claim {
            lease,
            expected_version,
        } => json!({
            "kind": "claim",
            "lease": lease,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Renew {
            lease,
            expected_version,
        } => json!({
            "kind": "renew",
            "lease": lease,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Release {
            reason,
            expected_version,
        } => json!({
            "kind": "release",
            "reason": reason,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Block {
            on,
            reason,
            depends_on,
            expected_version,
        } => json!({
            "kind": "block",
            "on": on.as_str(),
            "reason": reason,
            "depends_on": depends_on.as_ref().map(ToString::to_string),
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Unblock { expected_version } => json!({
            "kind": "unblock",
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Done {
            reason,
            expected_version,
        } => json!({
            "kind": "done",
            "reason": reason,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Reopen {
            reason,
            expected_version,
        } => json!({
            "kind": "reopen",
            "reason": reason,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::HumanDone {
            reason,
            expected_version,
        } => json!({
            "kind": "human_done",
            "reason": reason,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::Verify { expected_version } => json!({
            "kind": "verify",
            "expected_version": expected_version,
            "event_id": event_id,
        }),
        Command::ForceRelease {
            reason,
            expected_version,
        } => json!({
            "kind": "force_release",
            "reason": reason,
            "expected_version": expected_version,
            "event_id": event_id,
        }),
    }
}

impl Backend for Remote {
    fn describe(&self) -> String {
        format!("server: {}", self.base)
    }

    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError> {
        let body = json!({ "id": id, "title": title, "body": body });
        Self::read(self.send("POST", "/api/v1/cards", Some(body))?)
    }

    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError> {
        match self.send("GET", &format!("/api/v1/cards/{id}"), None) {
            Ok(value) => Ok(Some(Self::read(value)?)),
            Err(CliError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn all(&mut self) -> Result<Vec<CardView>, CliError> {
        Self::read(self.send("GET", "/api/v1/cards", None)?)
    }

    fn board(&mut self) -> Result<Board, CliError> {
        Self::read(self.send("GET", "/api/v1/board", None)?)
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
        Self::read(self.send("POST", "/api/v1/settle", None)?)
    }

    fn events(&mut self, card: Option<&str>, limit: u32) -> Result<Vec<CardEvent>, CliError> {
        let path = match card {
            Some(card) => format!("/api/v1/events?card={card}&limit={limit}"),
            None => format!("/api/v1/events?limit={limit}"),
        };
        Self::read(self.send("GET", &path, None)?)
    }

    fn add_token(&mut self, agent: &str, scope: Scope) -> Result<String, CliError> {
        let body = json!({ "agent": agent, "scope": scope.as_str() });
        let value = self.send("POST", "/api/v1/tokens", Some(body))?;
        value
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| CliError::Transport("server did not return a token".to_owned()))
    }

    fn revoke_token(&mut self, agent: &str) -> Result<usize, CliError> {
        let value = self.send("DELETE", &format!("/api/v1/tokens/{agent}"), None)?;
        Ok(value
            .get("revoked")
            .and_then(Value::as_u64)
            .unwrap_or_default() as usize)
    }

    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError> {
        Self::read(self.send("GET", "/api/v1/tokens", None)?)
    }
}
