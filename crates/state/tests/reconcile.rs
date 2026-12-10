//! The reconciliation table: every (file intent, board state, holder, actor)
//! combination, and the one thing pushing it must do.

use trailchart_state::{
    Actor, AgentId, BlockedOn, CardState, Decision, Intent, Snapshot, reconcile,
};

const ME: &str = "hermes";
const OTHER: &str = "opencode";

fn agent(name: &str) -> Actor {
    Actor::Agent(AgentId::parse(name.to_owned()).expect("valid agent id"))
}

fn intent(state: CardState) -> Intent<'static> {
    Intent {
        state,
        blocked_on: Some(BlockedOn::Human),
        blocked_reason: Some("waiting on a decision"),
        lease: 600,
        why: "pushed from the repository",
    }
}

fn board(state: CardState, owner: Option<&str>) -> Snapshot {
    Snapshot {
        state,
        owner: owner.map(|name| AgentId::parse(name.to_owned()).expect("valid agent id")),
        version: 7,
    }
}

/// `settled`, `send <verb>` or `stuck`, for one combination.
fn outcome(
    intent_state: CardState,
    board_state: CardState,
    owner: Option<&str>,
    actor: &Actor,
) -> String {
    match reconcile(&intent(intent_state), &board(board_state, owner), actor) {
        Decision::Settled => "settled".to_owned(),
        Decision::Send(command) => format!("send {}", command.name()),
        Decision::Stuck(why) => {
            assert!(!why.is_empty(), "a stuck decision must say why");
            "stuck".to_owned()
        }
    }
}

#[test]
fn the_whole_table_agrees() {
    use CardState::{Blocked, Done, Idle, InProgress};
    let me = agent(ME);
    let human = Actor::Human;

    // (intent, board state, holder, actor, expected)
    let rows: Vec<(CardState, CardState, Option<&str>, &Actor, &str)> = vec![
        (Idle, Idle, None, &me, "settled"),
        (Idle, InProgress, Some(ME), &me, "send release"),
        (Idle, InProgress, Some(OTHER), &me, "stuck"),
        (Idle, InProgress, Some(OTHER), &human, "send force-release"),
        (Idle, Blocked, None, &me, "send unblock"),
        (Idle, Done, None, &me, "send reopen"),
        (InProgress, Idle, None, &me, "send claim"),
        (InProgress, InProgress, Some(ME), &me, "settled"),
        // The repository wants it worked on and someone is working on it.
        (InProgress, InProgress, Some(OTHER), &me, "settled"),
        (InProgress, Blocked, None, &me, "stuck"),
        (InProgress, Done, None, &me, "stuck"),
        (Blocked, Idle, None, &me, "send block"),
        (Blocked, InProgress, Some(ME), &me, "send block"),
        (Blocked, InProgress, Some(OTHER), &me, "stuck"),
        (Blocked, Blocked, None, &me, "settled"),
        (Blocked, Done, None, &me, "stuck"),
        (Done, Idle, None, &human, "send human-done"),
        (Done, Idle, None, &me, "stuck"),
        (Done, InProgress, Some(ME), &me, "send done"),
        (Done, InProgress, Some(OTHER), &human, "send human-done"),
        (Done, InProgress, Some(OTHER), &me, "stuck"),
        (Done, Blocked, None, &me, "stuck"),
    ];

    for (intent_state, board_state, owner, actor, expected) in rows {
        assert_eq!(
            outcome(intent_state, board_state, owner, actor),
            expected,
            "intent {}, board {}, holder {owner:?}, actor {}",
            intent_state.as_str(),
            board_state.as_str(),
            actor.label()
        );
    }
}

#[test]
fn the_table_covers_every_state_pair() {
    // Nothing panics and nothing is silent for any pair, holder or actor.
    let me = agent(ME);
    for intent_state in CardState::ALL {
        for board_state in CardState::ALL {
            for owner in [None, Some(ME), Some(OTHER)] {
                let _ = outcome(intent_state, board_state, owner, &me);
                let _ = outcome(intent_state, board_state, owner, &Actor::Human);
            }
        }
    }
}

#[test]
fn a_claim_carries_the_lease_and_a_block_carries_the_reason() {
    let me = agent(ME);
    let intent = Intent {
        state: CardState::InProgress,
        blocked_on: None,
        blocked_reason: None,
        lease: 900,
        why: "pushed",
    };
    match reconcile(&intent, &board(CardState::Idle, None), &me) {
        Decision::Send(command) => assert_eq!(command, trailchart_state::Command::claim(900, 7)),
        other => panic!("expected a claim, got {other:?}"),
    }

    let parking = Intent {
        state: CardState::Blocked,
        blocked_on: Some(BlockedOn::Dependency),
        blocked_reason: Some("needs demo-0002"),
        lease: 600,
        why: "pushed",
    };
    match reconcile(&parking, &board(CardState::Idle, None), &me) {
        Decision::Send(command) => assert_eq!(
            command,
            trailchart_state::Command::block(BlockedOn::Dependency, "needs demo-0002", None, 7)
        ),
        other => panic!("expected a block, got {other:?}"),
    }
}

#[test]
fn a_block_without_a_reason_is_refused_rather_than_guessed() {
    let me = agent(ME);
    let vague = Intent {
        state: CardState::Blocked,
        blocked_on: None,
        blocked_reason: None,
        lease: 600,
        why: "pushed",
    };
    match reconcile(&vague, &board(CardState::Idle, None), &me) {
        Decision::Stuck(why) => assert!(why.contains("blocked_on"), "{why}"),
        other => panic!("expected stuck, got {other:?}"),
    }
}
