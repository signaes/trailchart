//! Project confinement: an agent token bound to a project acts nowhere else.
//!
//! The rule is one line — a bound token may only touch cards in its own project
//! — but it has to hold on every write and on the cheap reads, and a refusal has
//! to name both projects so the caller can see what it hit.

use trailchart_store::{CardView, TokenIdentity};

use crate::error::ApiError;

/// Refuse a card that lives in another project than the token's.
pub fn check_card(identity: &TokenIdentity, card: &CardView) -> Result<(), ApiError> {
    match identity.bound_project() {
        Some(bound) if bound != card.project => Err(ApiError::Forbidden(format!(
            "this token is bound to project '{bound}'; card '{}' belongs to project '{}'",
            card.id, card.project
        ))),
        _ => Ok(()),
    }
}

/// Resolve the project a read should be narrowed to.
///
/// A bound token reads its own project without asking, and is refused when it
/// asks for another one. `None` means every project, which only a human token
/// or an unbound (legacy) agent token gets.
pub fn read_project(
    identity: &TokenIdentity,
    requested: Option<&str>,
) -> Result<Option<String>, ApiError> {
    match (identity.bound_project(), requested) {
        (Some(bound), Some(wanted)) if bound != wanted => Err(ApiError::Forbidden(format!(
            "this token is bound to project '{bound}'; it cannot read project '{wanted}'"
        ))),
        (Some(bound), _) => Ok(Some(bound.to_owned())),
        (None, requested) => Ok(requested.map(str::to_owned)),
    }
}

/// Resolve the project a new card lands in.
///
/// A bound token creating without naming a project lands in its own, never in
/// the default one; naming another project is a refusal, not a redirection.
pub fn write_project(
    identity: &TokenIdentity,
    requested: Option<&str>,
    default: &str,
) -> Result<String, ApiError> {
    match (identity.bound_project(), requested) {
        (Some(bound), Some(wanted)) if bound != wanted => Err(ApiError::Forbidden(format!(
            "this token is bound to project '{bound}'; it cannot create a card in project '{wanted}'"
        ))),
        (Some(bound), _) => Ok(bound.to_owned()),
        (None, requested) => Ok(requested.unwrap_or(default).to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trailchart_state::{Actor, AgentId};
    use trailchart_store::Scope;

    fn identity(project: Option<&str>) -> TokenIdentity {
        TokenIdentity {
            actor: Actor::Agent(AgentId::parse("hermes").unwrap()),
            scope: Scope::Agent,
            project: project.map(str::to_owned),
        }
    }

    fn card(project: &str) -> CardView {
        CardView {
            id: "other-1".to_owned(),
            project: project.to_owned(),
            title: "t".to_owned(),
            body: None,
            state: "idle".to_owned(),
            owner: None,
            lease_expires_at: None,
            blocked_on: None,
            blocked_reason: None,
            depends_on: None,
            attempts: 0,
            reopens: 0,
            version: 1,
            verified_at: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn a_refusal_names_both_projects() {
        match check_card(&identity(Some("alpha")), &card("beta")) {
            Err(ApiError::Forbidden(text)) => {
                assert!(text.contains("alpha"), "{text}");
                assert!(text.contains("beta"), "{text}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_bound_token_reads_its_own_project_without_asking() {
        let me = identity(Some("alpha"));
        assert_eq!(read_project(&me, None).unwrap(), Some("alpha".to_owned()));
        assert_eq!(
            write_project(&me, None, "default").unwrap(),
            "alpha",
            "a bound token never lands in the default project"
        );
    }

    #[test]
    fn an_unbound_token_reads_everything() {
        let legacy = identity(None);
        assert!(check_card(&legacy, &card("beta")).is_ok());
        assert_eq!(read_project(&legacy, None).unwrap(), None);
        assert_eq!(
            read_project(&legacy, Some("beta")).unwrap().as_deref(),
            Some("beta")
        );
        assert_eq!(write_project(&legacy, None, "default").unwrap(), "default");
    }
}
