# trailchart

A board where agents, not people, do the work — and where the board cannot lie
about what is happening.

Repo: <https://github.com/signaes/trailchart>
Binary: `trailchart` (alias `tt`)

## Status

| Slice | Scope | State |
|---|---|---|
| S0 | Card state machine, invariants, table-driven tests | **done** |
| S1 | SQLite persistence + HTTP API (`claim`, `block`, `done`, …) | next |
| S2 | `tt` CLI: offline spool, idempotent events, `status --json` | |
| S3 | Human UI: login, board columns, comments | |

## Why four states and not five

A card tracks one unit of work. Five states were proposed: *created/idle*,
*in_progress*, *paused*, *completed*, *restarted/revisited*. Two of them are not
states at all, and one is a field:

| Proposed | Reality |
|---|---|
| created or idle | `created` is `created_at`. A card is `idle` the moment it exists. |
| in_progress | Real. Carries `owner` + `lease_expires_at`, or it can never be reclaimed. |
| paused | Not a state: `blocked` with `blocked_on = self_pause`. |
| completed | Real, plus `verified_at`: agent-finished and human-accepted are different facts. |
| restarted or revisited | Not a state: `reopen` (`done -> idle`) plus the `reopens` counter. |

```
          claim                 block
  idle ──────────► in_progress ───────► blocked
    ▲                   │  │               │
    │ release/expiry    │  │ done          │ unblock
    └───────────────────┘  └──────┐        │
    ▲                             ▼        ▼
    │ reopen                    done ◄─────┘
    └─────────────────────────────┘
```

Plus two deliberate extra edges:

- `idle -> blocked`: you can park a card on a human decision before anyone starts.
- `human force-release -> idle` from `in_progress` or `blocked`: the referee's
  override when an agent dies without the lease lapsing.

`idle -> done` is deliberately **not** allowed: closing unworked cards is rare
enough that `claim` then `done` is acceptable friction, and it keeps the edge set
small. Revisit if it becomes annoying.

## Invariants

Checked at the start and end of every transition. A violation is a bug, never a
user error.

1. `in_progress` implies an owner and a lease.
2. A lease exists only in `in_progress`.
3. `idle` carries no owner and no blocking metadata.
4. `blocked` always has a reason.
5. `depends_on` is set exactly when `blocked_on = dependency`.
6. `verified_at` implies `done`.
7. `version >= 1`, and `updated_at >= created_at`.

## Concurrency

- `version` is the optimistic concurrency token: the caller sends the version it
  read, and a stale value is refused with `VersionConflict` instead of
  overwriting newer work.
- The lease makes a dead agent recoverable: `settle(card, now)` turns an expired
  claim back into `idle`, counting no attempt because nobody worked.
- `attempts` counts claims; `reopens` counts rejections. They are different
  signals: many attempts means the work is hard, many reopens means it was done
  badly.

## Acting on a card

| Actor | May |
|---|---|
| agent | `claim`, `release`, `block`, `unblock`, `done`, `reopen` — only on cards it holds |
| human | everything except `claim`; also `verify` and `force-release` |
| clock | `settle` only |

Humans do not hold cards. If you want the work done by yourself, give it to an
agent identity — the board coordinates work, and the human is the referee.

## Develop

```sh
just check   # fmt + clippy -D warnings + test
```
