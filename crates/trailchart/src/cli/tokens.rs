//! Token verbs: mint, revoke and list agent tokens.

use serde_json::json;

use crate::cli::args::{ScopeChoice, TokenCmd};
use crate::cli::backend::TokenTarget;
use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::store::Scope;

pub(super) fn run(cx: &mut Context<'_>, cmd: TokenCmd) -> Result<(), CliError> {
    match cmd {
        TokenCmd::Add {
            agent,
            scope,
            project,
        } => {
            let scope = match scope {
                ScopeChoice::Agent => Scope::Agent,
                ScopeChoice::Human => Scope::Human,
            };
            let token = cx.backend.add_token(&agent, scope, project.as_deref())?;
            if cx.json {
                println!(
                    "{}",
                    json!({
                        "agent": agent,
                        "scope": scope.as_str(),
                        "project": project,
                        "token": token,
                    })
                );
            } else {
                println!("{token}");
                eprintln!("shown once: store it now.");
            }
        }
        TokenCmd::Revoke { id, agent } => match (id, agent) {
            (Some(handle), None) => {
                let revoked = cx.backend.revoke_tokens(TokenTarget::Handle(&handle))?;
                if cx.json {
                    println!("{}", json!({ "id": handle, "revoked": revoked }));
                } else if revoked == 0 {
                    println!("token {handle} was already revoked");
                } else {
                    println!("revoked token {handle}");
                }
            }
            (None, Some(agent)) => {
                let revoked = cx.backend.revoke_tokens(TokenTarget::Agent(&agent))?;
                if cx.json {
                    println!("{}", json!({ "agent": agent, "revoked": revoked }));
                } else {
                    println!("revoked {revoked} token(s) for {agent}");
                }
            }
            _ => {
                return Err(CliError::Invalid(
                    "name exactly one: --id <handle> (one token) or --agent <name> (all of them)"
                        .to_owned(),
                ));
            }
        },
        TokenCmd::List => {
            let rows = cx.backend.tokens()?;
            let now = cx.now;
            cx.emit(&rows, || render::tokens(&rows, now))?;
        }
    }
    Ok(())
}
