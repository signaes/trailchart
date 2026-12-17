//! Table-driven tests for the card state machine.
//!
//! The centrepiece is [`agent_matrix`]: four states times nine commands, every
//! cell asserted, and [`matrix_is_complete`] proves the table has no gaps or
//! duplicates. Guards (versions, ownership, reasons, leases) get their own
//! tables below it.

use trailchart::state::{
    Actor, AgentId, BlockedOn, Card, CardId, CardState, Command, EventKind, LeaseSecs, Timestamp,
    TransitionError, apply, settle,
};

const T0: Timestamp = 1_700_000_000;
const LEASE: LeaseSecs = 600;
const HERMES: &str = "hermes";

fn agent(name: &str) -> AgentId {
    AgentId::parse(name).expect("valid agent id")
}

fn cid(id: &str) -> CardId {
    CardId::parse(id).expect("valid card id")
}

/// A card in `state` that satisfies every invariant, built to look like it got
/// there the honest way (versions and attempt counts included).
fn card_in(state: CardState) -> Card {
    let mut c = Card::new(cid("demo-1"), T0);
    match state {
        CardState::Idle => {}
        CardState::InProgress => {
            c.state = CardState::InProgress;
            c.owner = Some(agent(HERMES));
            c.lease_expires_at = Some(T0 + LEASE);
            c.attempts = 1;
            c.version = 2;
        }
        CardState::Blocked => {
            c.state = CardState::Blocked;
            c.blocked_on = Some(BlockedOn::Human);
            c.blocked_reason = Some("waiting on the deploy key".to_owned());
            c.version = 2;
        }
        CardState::Done => {
            c.state = CardState::Done;
            c.owner = Some(agent(HERMES));
            c.attempts = 1;
            c.version = 3;
        }
    }
    c.check_invariants().expect("fixture is a legal card");
    c
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    Claim,
    Renew,
    Release,
    Block,
    Unblock,
    Done,
    Reopen,
    HumanDone,
    Verify,
    Force,
}

const CMDS: [Cmd; 10] = [
    Cmd::Claim,
    Cmd::Renew,
    Cmd::Release,
    Cmd::Block,
    Cmd::Unblock,
    Cmd::Done,
    Cmd::Reopen,
    Cmd::HumanDone,
    Cmd::Verify,
    Cmd::Force,
];

impl Cmd {
    /// The command, built with valid arguments for `version`.
    fn command(self, version: u64) -> Command {
        match self {
            Self::Claim => Command::claim(LEASE, version),
            Self::Renew => Command::renew(LEASE, version),
            Self::Release => Command::release(Some("handing back"), version),
            Self::Block => Command::block(BlockedOn::Human, "need a decision", None, version),
            Self::Unblock => Command::unblock(version),
            Self::Done => Command::done(Some("finished"), version),
            Self::Reopen => Command::reopen("not good enough", version),
            Self::HumanDone => Command::human_done("I did this one myself", version),
            Self::Verify => Command::verify(version),
            Self::Force => Command::force_release("agent died", version),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Claim => "claim",
            Self::Renew => "renew",
            Self::Release => "release",
            Self::Block => "block",
            Self::Unblock => "unblock",
            Self::Done => "done",
            Self::Reopen => "reopen",
            Self::HumanDone => "human-done",
            Self::Verify => "verify",
            Self::Force => "force-release",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The command is legal and lands in this state.
    To(CardState),
    /// Wrong state for this command.
    Illegal,
    /// Agents cannot run this one.
    HumanOnly,
    /// Humans cannot claim.
    HumanCannotClaim,
    /// The actor does not hold the card.
    NotOwner,
    /// The caller's version is stale.
    VersionConflict,
    /// A mandatory reason was missing.
    EmptyReason,
    /// Dependency and blocking reason disagree.
    DependencyMismatch,
    /// Lease is not positive.
    InvalidLease,
    /// The card was already accepted.
    AlreadyVerified,
    /// A system transition was requested by hand.
    SystemCannotAct,
    /// The stored card breaks an invariant.
    InvalidCard,
    /// The reviewer wrote the work it is approving.
    ReviewByOwner,
    /// A review read a version the card has left behind.
    StaleReview,
    /// A review arrived without evidence.
    EmptyEvidence,
}

fn outcome_of(error: &TransitionError) -> Outcome {
    match error {
        TransitionError::Illegal { .. } => Outcome::Illegal,
        TransitionError::HumanOnly { .. } => Outcome::HumanOnly,
        TransitionError::HumanCannotClaim => Outcome::HumanCannotClaim,
        TransitionError::NotOwner { .. } => Outcome::NotOwner,
        TransitionError::VersionConflict { .. } => Outcome::VersionConflict,
        TransitionError::EmptyReason { .. } => Outcome::EmptyReason,
        TransitionError::DependencyMismatch { .. } => Outcome::DependencyMismatch,
        TransitionError::InvalidLease(_) => Outcome::InvalidLease,
        TransitionError::AlreadyVerified => Outcome::AlreadyVerified,
        TransitionError::SystemCannotAct => Outcome::SystemCannotAct,
        TransitionError::InvalidCard(_) => Outcome::InvalidCard,
        TransitionError::ReviewByOwner { .. } => Outcome::ReviewByOwner,
        TransitionError::StaleReview { .. } => Outcome::StaleReview,
        TransitionError::EmptyEvidence => Outcome::EmptyEvidence,
    }
}

/// Run one case and check the outcome, plus the invariants a legal transition
/// must preserve.
fn run(state: CardState, cmd: Cmd, actor: &Actor, expected: Outcome) {
    let card = card_in(state);
    let command = cmd.command(card.version);
    let result = apply(&card, actor, &command, T0);

    match result {
        Ok(t) => {
            let Outcome::To(next_state) = expected else {
                panic!(
                    "{state} + {} expected {expected:?} but the command succeeded into {}",
                    cmd.name(),
                    t.card.state
                );
            };
            assert_eq!(
                t.card.state,
                next_state,
                "{state} + {} should land in {next_state}",
                cmd.name()
            );
            assert_eq!(
                t.card.version,
                card.version + 1,
                "{state} + {} must bump the version exactly once",
                cmd.name()
            );
            assert_eq!(t.event.from, state);
            assert_eq!(t.event.to, next_state);
            assert_eq!(t.event.version, t.card.version);
            assert_eq!(t.event.card, card.id);
            t.card
                .check_invariants()
                .unwrap_or_else(|e| panic!("{state} + {} broke an invariant: {e}", cmd.name()));
        }
        Err(e) => {
            let got = outcome_of(&e);
            assert_eq!(
                got,
                expected,
                "{state} + {} expected {expected:?}, got {got:?} ({e})",
                cmd.name()
            );
        }
    }
}

/// Every legal and illegal combination of state and command for an agent.
fn agent_matrix() -> Vec<(CardState, Cmd, Outcome)> {
    use CardState::{Blocked, Done, Idle, InProgress};
    use Cmd::{
        Block, Claim, Done as Do, Force, HumanDone, Release, Renew, Reopen, Unblock, Verify,
    };
    vec![
        // idle: claim or block; nothing else has anything to act on.
        (Idle, Claim, Outcome::To(InProgress)),
        (Idle, Renew, Outcome::Illegal),
        (Idle, Release, Outcome::Illegal),
        (Idle, Block, Outcome::To(Blocked)),
        (Idle, Unblock, Outcome::Illegal),
        (Idle, Do, Outcome::Illegal),
        (Idle, Reopen, Outcome::Illegal),
        (Idle, HumanDone, Outcome::HumanOnly),
        (Idle, Verify, Outcome::HumanOnly),
        (Idle, Force, Outcome::HumanOnly),
        // in_progress: hand back, block, finish, or be overridden.
        (InProgress, Claim, Outcome::Illegal),
        (InProgress, Renew, Outcome::To(InProgress)),
        (InProgress, Release, Outcome::To(Idle)),
        (InProgress, Block, Outcome::To(Blocked)),
        (InProgress, Unblock, Outcome::Illegal),
        (InProgress, Do, Outcome::To(Done)),
        (InProgress, Reopen, Outcome::Illegal),
        (InProgress, HumanDone, Outcome::HumanOnly),
        (InProgress, Verify, Outcome::HumanOnly),
        (InProgress, Force, Outcome::HumanOnly),
        // blocked: clear it, finish it as wontfix, or be overridden.
        (Blocked, Claim, Outcome::Illegal),
        (Blocked, Renew, Outcome::Illegal),
        (Blocked, Release, Outcome::Illegal),
        (Blocked, Block, Outcome::Illegal),
        (Blocked, Unblock, Outcome::To(Idle)),
        (Blocked, Do, Outcome::To(Done)),
        (Blocked, Reopen, Outcome::Illegal),
        (Blocked, HumanDone, Outcome::HumanOnly),
        (Blocked, Verify, Outcome::HumanOnly),
        (Blocked, Force, Outcome::HumanOnly),
        // done: only reopen moves it; verify belongs to the human.
        (Done, Claim, Outcome::Illegal),
        (Done, Renew, Outcome::Illegal),
        (Done, Release, Outcome::Illegal),
        (Done, Block, Outcome::Illegal),
        (Done, Unblock, Outcome::Illegal),
        (Done, Do, Outcome::Illegal),
        (Done, Reopen, Outcome::To(Idle)),
        (Done, HumanDone, Outcome::HumanOnly),
        (Done, Verify, Outcome::HumanOnly),
        (Done, Force, Outcome::HumanOnly),
    ]
}

#[test]
fn matrix_is_complete() {
    let table = agent_matrix();
    assert_eq!(table.len(), 40, "matrix must cover 4 states x 10 commands");

    for state in CardState::ALL {
        for cmd in CMDS {
            let hits = table
                .iter()
                .filter(|(s, c, _)| *s == state && *c == cmd)
                .count();
            assert_eq!(hits, 1, "{state} + {} appears {hits} times", cmd.name());
        }
    }
}

#[test]
fn agent_matrix_holds() {
    for (state, cmd, expected) in agent_matrix() {
        // The owner acts when there is one; a fresh agent otherwise.
        let actor = Actor::Agent(card_in(state).owner.unwrap_or_else(|| agent("opencode")));
        run(state, cmd, &actor, expected);
    }
}

/// The human is the referee: no claims, but every override.
fn human_matrix() -> Vec<(CardState, Cmd, Outcome)> {
    use CardState::{Blocked, Done, Idle, InProgress};
    use Cmd::{
        Block, Claim, Done as Do, Force, HumanDone, Release, Renew, Reopen, Unblock, Verify,
    };
    vec![
        (Idle, Claim, Outcome::HumanCannotClaim),
        (Idle, Renew, Outcome::Illegal),
        (Idle, Release, Outcome::Illegal),
        (Idle, Block, Outcome::To(Blocked)),
        (Idle, Unblock, Outcome::Illegal),
        (Idle, HumanDone, Outcome::To(Done)),
        (InProgress, Claim, Outcome::HumanCannotClaim),
        (InProgress, Renew, Outcome::To(InProgress)),
        (InProgress, Release, Outcome::To(Idle)),
        (InProgress, Block, Outcome::To(Blocked)),
        (InProgress, Do, Outcome::To(Done)),
        (InProgress, HumanDone, Outcome::To(Done)),
        (InProgress, Force, Outcome::To(Idle)),
        (InProgress, Verify, Outcome::Illegal),
        (InProgress, Reopen, Outcome::Illegal),
        (Blocked, Claim, Outcome::HumanCannotClaim),
        (Blocked, Unblock, Outcome::To(Idle)),
        (Blocked, Do, Outcome::To(Done)),
        (Blocked, Force, Outcome::To(Idle)),
        (Blocked, HumanDone, Outcome::Illegal),
        (Blocked, Verify, Outcome::Illegal),
        (Blocked, Reopen, Outcome::Illegal),
        (Done, Claim, Outcome::HumanCannotClaim),
        (Done, Reopen, Outcome::To(Idle)),
        (Done, Verify, Outcome::To(Done)),
        (Done, HumanDone, Outcome::Illegal),
        (Done, Force, Outcome::Illegal),
        (Done, Block, Outcome::Illegal),
    ]
}

#[test]
fn human_matrix_holds() {
    for (state, cmd, expected) in human_matrix() {
        run(state, cmd, &Actor::Human, expected);
    }
}

#[test]
fn stale_versions_are_refused_before_anything_else() {
    for cmd in CMDS {
        for state in CardState::ALL {
            let card = card_in(state);
            let stale = cmd.command(card.version + 7);
            let result = apply(&card, &Actor::Human, &stale, T0);
            assert_eq!(
                result.map_err(|e| outcome_of(&e)),
                Err(Outcome::VersionConflict),
                "{state} + {} must refuse a stale version",
                cmd.name()
            );
        }
    }
}

#[test]
fn ownership_is_enforced() {
    let card = card_in(CardState::InProgress);
    let intruder = Actor::Agent(agent("opencode"));

    for cmd in [Cmd::Release, Cmd::Block, Cmd::Done] {
        let command = cmd.command(card.version);
        let err = apply(&card, &intruder, &command, T0).unwrap_err();
        assert_eq!(outcome_of(&err), Outcome::NotOwner, "{}", cmd.name());
    }

    // The owner itself is fine.
    let owner = Actor::Agent(agent(HERMES));
    assert!(apply(&card, &owner, &Command::release(None, card.version), T0).is_ok());
}

#[test]
fn reasons_and_dependencies_are_validated() {
    let card = card_in(CardState::InProgress);

    let empty = Command::block(BlockedOn::Human, "   ", None, card.version);
    assert_eq!(
        outcome_of(&apply(&card, &Actor::Human, &empty, T0).unwrap_err()),
        Outcome::EmptyReason
    );

    let missing_dep = Command::block(BlockedOn::Dependency, "waiting", None, card.version);
    assert_eq!(
        outcome_of(&apply(&card, &Actor::Human, &missing_dep, T0).unwrap_err()),
        Outcome::DependencyMismatch
    );

    let stray_dep = Command::block(
        BlockedOn::Human,
        "waiting",
        Some(cid("demo-2")),
        card.version,
    );
    assert_eq!(
        outcome_of(&apply(&card, &Actor::Human, &stray_dep, T0).unwrap_err()),
        Outcome::DependencyMismatch
    );

    let forced = Command::force_release("  ", card.version);
    assert_eq!(
        outcome_of(&apply(&card, &Actor::Human, &forced, T0).unwrap_err()),
        Outcome::EmptyReason
    );

    let reopened = Command::reopen("", card_in(CardState::Done).version);
    assert_eq!(
        outcome_of(&apply(&card_in(CardState::Done), &Actor::Human, &reopened, T0).unwrap_err()),
        Outcome::EmptyReason
    );
}

#[test]
fn leases_must_be_positive() {
    let card = card_in(CardState::Idle);
    let actor = Actor::Agent(agent(HERMES));
    for lease in [0, -1, -600] {
        let err = apply(&card, &actor, &Command::claim(lease, card.version), T0).unwrap_err();
        assert_eq!(outcome_of(&err), Outcome::InvalidLease, "lease {lease}");
    }
}

#[test]
fn a_card_can_only_be_verified_once() {
    let mut card = card_in(CardState::Done);
    card.verified_at = Some(T0 - 10);
    card.check_invariants()
        .expect("verified done card is legal");

    let err = apply(&card, &Actor::Human, &Command::verify(card.version), T0).unwrap_err();
    assert_eq!(outcome_of(&err), Outcome::AlreadyVerified);
}

#[test]
fn the_clock_cannot_be_driven_by_hand() {
    let card = card_in(CardState::InProgress);
    let err = apply(
        &card,
        &Actor::System,
        &Command::claim(LEASE, card.version),
        T0,
    )
    .unwrap_err();
    assert_eq!(outcome_of(&err), Outcome::SystemCannotAct);
}

#[test]
fn impossible_cards_are_rejected() {
    let card = card_in(CardState::InProgress);
    let actor = Actor::Agent(agent(HERMES));
    let command = Command::release(None, card.version);

    let mut ownerless = card.clone();
    ownerless.owner = None;
    assert_eq!(
        outcome_of(&apply(&ownerless, &actor, &command, T0).unwrap_err()),
        Outcome::InvalidCard
    );

    let mut leaseless = card.clone();
    leaseless.lease_expires_at = None;
    assert_eq!(
        outcome_of(&apply(&leaseless, &actor, &command, T0).unwrap_err()),
        Outcome::InvalidCard
    );

    let mut idle_with_lease = card_in(CardState::Idle);
    idle_with_lease.lease_expires_at = Some(T0);
    assert_eq!(
        outcome_of(&apply(&idle_with_lease, &actor, &command, T0).unwrap_err()),
        Outcome::InvalidCard
    );

    let mut blocked_without_reason = card_in(CardState::Blocked);
    blocked_without_reason.blocked_reason = None;
    assert_eq!(
        outcome_of(&apply(&blocked_without_reason, &actor, &command, T0).unwrap_err()),
        Outcome::InvalidCard
    );
}

/// The implicit transition: only the clock moves a stale lease, and only
/// `in_progress` cards can go stale.
#[test]
fn settle_table() {
    let running = card_in(CardState::InProgress);
    let expires = running.lease_expires_at.expect("fixture has a lease");

    let cases: [(CardState, Timestamp, bool); 6] = [
        (CardState::InProgress, expires - 1, false),
        (CardState::InProgress, expires, true),
        (CardState::InProgress, expires + 1, true),
        (CardState::Idle, expires + 1, false),
        (CardState::Blocked, expires + 1, false),
        (CardState::Done, expires + 1, false),
    ];

    for (state, now, should_expire) in cases {
        let card = card_in(state);
        let result = settle(&card, now).expect("fixture is legal");
        match (result, should_expire) {
            (Some(t), true) => {
                assert_eq!(t.card.state, CardState::Idle);
                assert!(t.card.owner.is_none());
                assert!(t.card.lease_expires_at.is_none());
                assert_eq!(t.event.kind, EventKind::LeaseExpired);
                assert_eq!(t.event.actor, "system");
                assert_eq!(t.card.version, card.version + 1);
                // Reclaiming is not an attempt: nobody did any work.
                assert_eq!(t.card.attempts, card.attempts);
                t.card.check_invariants().expect("settled card is legal");
            }
            (None, false) => {}
            (Some(_), false) => panic!("{state} should not expire at {now}"),
            (None, true) => panic!("{state} should expire at {now}"),
        }
    }
}

#[test]
fn off_trail_predicate_matches_settle() {
    let card = card_in(CardState::InProgress);
    let expires = card.lease_expires_at.expect("fixture has a lease");
    assert!(!card.is_off_trail(expires - 1));
    assert!(card.is_off_trail(expires));
    assert!(!card_in(CardState::Blocked).is_off_trail(T0 + 10 * LEASE));
}

#[test]
fn claim_effects_are_exact() {
    let card = card_in(CardState::Idle);
    let actor = Actor::Agent(agent("opencode"));
    let t = apply(&card, &actor, &Command::claim(90, card.version), T0 + 5).unwrap();

    assert_eq!(t.card.state, CardState::InProgress);
    assert_eq!(t.card.owner.as_ref().unwrap().as_str(), "opencode");
    assert_eq!(t.card.lease_expires_at, Some(T0 + 5 + 90));
    assert_eq!(t.card.attempts, 1);
    assert_eq!(t.card.updated_at, T0 + 5);
    assert_eq!(t.event.kind, EventKind::Claimed);
    assert_eq!(t.event.actor, "agent:opencode");
}

#[test]
fn block_keeps_the_owner_for_attribution_and_unblock_releases_it() {
    let card = card_in(CardState::InProgress);
    let owner = Actor::Agent(agent(HERMES));

    let blocked = apply(
        &card,
        &owner,
        &Command::block(
            BlockedOn::SelfPause,
            "resume after lunch",
            None,
            card.version,
        ),
        T0 + 1,
    )
    .unwrap()
    .card;
    assert_eq!(blocked.state, CardState::Blocked);
    assert_eq!(blocked.owner.as_ref().unwrap().as_str(), HERMES);
    assert!(blocked.lease_expires_at.is_none());
    assert_eq!(blocked.blocked_on, Some(BlockedOn::SelfPause));

    let unblocked = apply(&blocked, &owner, &Command::unblock(blocked.version), T0 + 2)
        .unwrap()
        .card;
    assert_eq!(unblocked.state, CardState::Idle);
    assert!(unblocked.owner.is_none(), "the pool gets it back");
    assert!(unblocked.blocked_reason.is_none());
}

#[test]
fn reopen_counts_and_requires_verification_again() {
    let mut card = card_in(CardState::Done);
    card.verified_at = Some(T0 - 1);
    card.check_invariants().expect("fixture is legal");

    let reopened = apply(
        &card,
        &Actor::Human,
        &Command::reopen("the tests were skipped", card.version),
        T0,
    )
    .unwrap()
    .card;

    assert_eq!(reopened.state, CardState::Idle);
    assert_eq!(reopened.reopens, 1);
    assert_eq!(
        reopened.attempts, card.attempts,
        "reopening is not an attempt"
    );
    assert!(reopened.verified_at.is_none(), "acceptance is void");
    assert!(reopened.owner.is_none());
    reopened.check_invariants().expect("reopened card is legal");
}

/// Two agents contending for one card, with one of them dying mid-run.
///
/// This is the guarantee the CLI sells: a stale handle cannot overwrite newer
/// work, and a dead agent's card always comes back.
#[test]
fn scenario_two_agents_contend() {
    let hermes = Actor::Agent(agent("hermes"));
    let opencode = Actor::Agent(agent("opencode"));

    let mut c = Card::new(cid("demo-1"), T0);
    c = apply(&c, &hermes, &Command::claim(60, c.version), T0)
        .unwrap()
        .card;
    assert_eq!((c.attempts, c.version), (1, 2));

    let live = apply(&c, &opencode, &Command::claim(60, c.version), T0 + 1);
    assert_eq!(
        live.map_err(|e| outcome_of(&e)),
        Err(Outcome::Illegal),
        "a live claim blocks other agents"
    );

    assert!(settle(&c, T0 + 59).unwrap().is_none());
    let expiry = settle(&c, T0 + 60).unwrap().expect("lease lapsed");
    assert_eq!(expiry.event.kind, EventKind::LeaseExpired);
    c = expiry.card;
    assert_eq!((c.state, c.version), (CardState::Idle, 3));

    c = apply(&c, &opencode, &Command::claim(60, c.version), T0 + 60)
        .unwrap()
        .card;
    assert_eq!((c.attempts, c.version), (2, 4));

    // hermes comes back from the dead holding version 2.
    let stale = apply(&c, &hermes, &Command::done(None, 2), T0 + 61);
    assert_eq!(
        stale.map_err(|e| outcome_of(&e)),
        Err(Outcome::VersionConflict)
    );

    c = apply(
        &c,
        &opencode,
        &Command::block(
            BlockedOn::Dependency,
            "waiting on schema",
            Some(cid("demo-2")),
            c.version,
        ),
        T0 + 62,
    )
    .unwrap()
    .card;
    assert_eq!(c.depends_on.as_ref().unwrap().as_str(), "demo-2");

    c = apply(&c, &opencode, &Command::unblock(c.version), T0 + 63)
        .unwrap()
        .card;
    c = apply(&c, &hermes, &Command::claim(60, c.version), T0 + 64)
        .unwrap()
        .card;
    assert_eq!(c.attempts, 3);

    c = apply(
        &c,
        &hermes,
        &Command::done(Some("tests green"), c.version),
        T0 + 65,
    )
    .unwrap()
    .card;
    assert_eq!(c.state, CardState::Done);
    assert!(
        c.verified_at.is_none(),
        "agents cannot accept their own work"
    );

    c = apply(&c, &Actor::Human, &Command::verify(c.version), T0 + 66)
        .unwrap()
        .card;
    assert_eq!(c.verified_at, Some(T0 + 66));

    c = apply(
        &c,
        &Actor::Human,
        &Command::reopen("flaky test", c.version),
        T0 + 67,
    )
    .unwrap()
    .card;
    assert_eq!((c.state, c.reopens, c.attempts), (CardState::Idle, 1, 3));
    assert!(c.verified_at.is_none());
    c.check_invariants().expect("card is legal at the end");
}

#[test]
fn wire_values_are_stable() {
    assert_eq!(CardState::InProgress.as_str(), "in_progress");
    assert_eq!(BlockedOn::SelfPause.as_str(), "self_pause");
    assert_eq!(EventKind::LeaseExpired.as_str(), "lease_expired");

    for state in CardState::ALL {
        assert_eq!(CardState::parse(state.as_str()), Some(state));
    }
    for on in BlockedOn::ALL {
        assert_eq!(BlockedOn::parse(on.as_str()), Some(on));
    }
    assert_eq!(CardState::parse("paused"), None);
    assert_eq!(BlockedOn::parse("blocked"), None);
}

#[test]
fn identifiers_reject_junk() {
    assert!(AgentId::parse("").is_err());
    assert!(AgentId::parse("hermes").is_ok());
    assert!(AgentId::parse("agent:hermes").is_ok());
    assert!(AgentId::parse("hermes two").is_err());
    assert!(AgentId::parse("x".repeat(65)).is_err());
}

#[test]
fn renew_pushes_the_lease_out_without_counting_an_attempt() {
    let card = card_in(CardState::InProgress);
    let t = apply(
        &card,
        &Actor::Agent(agent(HERMES)),
        &Command::renew(3600, card.version),
        T0 + 100,
    )
    .expect("the owner may renew");

    assert_eq!(t.card.state, CardState::InProgress);
    assert_eq!(t.card.lease_expires_at, Some(T0 + 100 + 3600));
    assert_eq!(
        t.card.attempts, card.attempts,
        "renewing is recovery, not a new attempt"
    );
    assert_eq!(t.card.owner, card.owner);
    assert_eq!(t.event.kind, EventKind::Renewed);
    assert_eq!(t.event.from, CardState::InProgress);
    assert_eq!(t.event.to, CardState::InProgress);
}

#[test]
fn renew_revives_a_lease_nobody_has_settled_yet() {
    let card = card_in(CardState::InProgress);
    let lapsed = T0 + LEASE + 10;
    assert!(
        card.is_off_trail(lapsed),
        "the fixture must start off-trail"
    );

    let t = apply(
        &card,
        &Actor::Agent(agent(HERMES)),
        &Command::renew(LEASE, card.version),
        lapsed,
    )
    .expect("the owner is still the owner until settle runs");

    assert!(!t.card.is_off_trail(lapsed), "the lease is live again");
    assert!(settle(&t.card, lapsed).expect("valid card").is_none());
}

#[test]
fn a_settled_card_cannot_be_renewed() {
    let card = card_in(CardState::InProgress);
    let settled = settle(&card, T0 + LEASE + 1)
        .expect("valid card")
        .expect("the lease lapsed")
        .card;
    assert_eq!(settled.state, CardState::Idle);

    let err = apply(
        &settled,
        &Actor::Agent(agent(HERMES)),
        &Command::renew(LEASE, settled.version),
        T0 + LEASE + 2,
    )
    .expect_err("the card is back in the pool");
    assert_eq!(outcome_of(&err), Outcome::Illegal);
}

#[test]
fn only_the_owner_can_renew() {
    let card = card_in(CardState::InProgress);
    let err = apply(
        &card,
        &Actor::Agent(agent("opencode")),
        &Command::renew(LEASE, card.version),
        T0,
    )
    .expect_err("another agent must not extend the lease");
    assert_eq!(outcome_of(&err), Outcome::NotOwner);
}

#[test]
fn renew_needs_a_positive_lease() {
    let card = card_in(CardState::InProgress);
    for lease in [0, -60] {
        let err = apply(
            &card,
            &Actor::Agent(agent(HERMES)),
            &Command::renew(lease, card.version),
            T0,
        )
        .expect_err("a lease must be positive");
        assert_eq!(outcome_of(&err), Outcome::InvalidLease, "lease {lease}");
    }
}

#[test]
fn human_done_finishes_and_accepts_in_one_step() {
    let card = card_in(CardState::Idle);
    let t = apply(
        &card,
        &Actor::Human,
        &Command::human_done("wrote the migration by hand", card.version),
        T0 + 30,
    )
    .expect("a human may close work they did themselves");

    assert_eq!(t.card.state, CardState::Done);
    assert_eq!(
        t.card.verified_at,
        Some(T0 + 30),
        "the human is the referee"
    );
    assert_eq!(t.card.owner, None, "no agent did this");
    assert_eq!(t.card.attempts, 0, "nobody claimed it");
    assert_eq!(t.event.kind, EventKind::HumanCompleted);
    assert_eq!(t.event.from, CardState::Idle);
    assert_eq!(t.event.to, CardState::Done);
    assert_eq!(
        t.event.reason.as_deref(),
        Some("wrote the migration by hand")
    );
}

#[test]
fn human_done_clears_the_agent_that_held_it() {
    let card = card_in(CardState::InProgress);
    assert_eq!(card.owner, Some(agent(HERMES)), "fixture holds a claim");

    let t = apply(
        &card,
        &Actor::Human,
        &Command::human_done("finished it myself while the agent was out", card.version),
        T0 + 5,
    )
    .expect("a human may take over a live claim");

    assert_eq!(t.card.state, CardState::Done);
    assert_eq!(t.card.owner, None, "the holder must not be credited");
    assert_eq!(t.card.lease_expires_at, None);
    assert_eq!(t.card.verified_at, Some(T0 + 5));
}

#[test]
fn human_done_needs_a_reason() {
    let card = card_in(CardState::Idle);
    for reason in ["", "   "] {
        let err = apply(
            &card,
            &Actor::Human,
            &Command::human_done(reason, card.version),
            T0,
        )
        .expect_err("the note is the only record of the work");
        assert_eq!(outcome_of(&err), Outcome::EmptyReason, "reason {reason:?}");
    }
}

#[test]
fn agents_cannot_close_a_card_as_a_human() {
    let card = card_in(CardState::Idle);
    let err = apply(
        &card,
        &Actor::Agent(agent(HERMES)),
        &Command::human_done("sneaky", card.version),
        T0,
    )
    .expect_err("human-done is human-only");
    assert_eq!(outcome_of(&err), Outcome::HumanOnly);
}

#[test]
fn human_done_is_not_a_way_out_of_done_or_blocked() {
    let done = card_in(CardState::Done);
    let err = apply(
        &done,
        &Actor::Human,
        &Command::human_done("again", done.version),
        T0,
    )
    .expect_err("done cards reopen, they do not get re-done");
    assert_eq!(outcome_of(&err), Outcome::Illegal);

    let blocked = card_in(CardState::Blocked);
    let err = apply(
        &blocked,
        &Actor::Human,
        &Command::human_done("while blocked", blocked.version),
        T0,
    )
    .expect_err("a blocked card must be unblocked first");
    assert_eq!(outcome_of(&err), Outcome::Illegal);
}
