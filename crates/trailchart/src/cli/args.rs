//! Command-line surface. Every verb maps to exactly one edge of the state
//! machine, plus reads.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// A board where agents coordinate their own work.
#[derive(Debug, Parser)]
#[command(name = "trailchart", version, about, long_about = None)]
pub struct Cli {
    /// Where the board lives. `files` is this repository's card files and is the
    /// default when neither `--db` nor `--server` is given; `db` is the SQLite
    /// database.
    #[arg(
        long,
        global = true,
        env = "TT_SOURCE",
        value_enum,
        value_name = "SOURCE"
    )]
    pub source: Option<Source>,

    /// SQLite database (default: $TT_DB, else ~/.local/share/trailchart/trailchart.db).
    /// Given, it wins over an unspecified source: a repository's files are never
    /// inferred past it.
    #[arg(long, global = true, env = "TT_DB", value_name = "PATH")]
    pub db: Option<PathBuf>,

    /// Talk to a server instead of a database or the repository's files.
    #[arg(long, global = true, env = "TT_SERVER", value_name = "URL")]
    pub server: Option<String>,

    /// Bearer token for server mode.
    #[arg(
        long,
        global = true,
        env = "TT_TOKEN",
        value_name = "TOKEN",
        hide_env_values = true
    )]
    pub token: Option<String>,

    /// Work in one project (default: every project, else $TT_PROJECT).
    #[arg(
        long,
        short = 'p',
        global = true,
        env = "TT_PROJECT",
        value_name = "SLUG"
    )]
    pub project: Option<String>,

    /// Machine-readable output.
    #[arg(long, global = true)]
    pub json: bool,

    /// Pin the idempotency key so a retried call cannot apply twice
    /// (default: a fresh key per invocation).
    #[arg(long, global = true, env = "TT_EVENT_ID", value_name = "ID")]
    pub event_id: Option<String>,

    /// Subcommand.
    #[command(subcommand)]
    pub cmd: Cmd,
}

/// Project verbs.
#[derive(Debug, Subcommand)]
pub enum ProjectCmd {
    /// Create a project.
    New {
        /// Slug; becomes the prefix of its card ids.
        slug: String,
        /// Human-facing title (defaults to the slug).
        #[arg(long)]
        title: Option<String>,
    },
    /// List projects and how many cards each holds.
    Ls,
}

/// The verbs.
#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Create the board: `trailchart/<project>/` here, or the database when one
    /// was asked for. In a git work tree it also installs the commit-msg hook.
    Init {
        /// Do not install the commit-msg hook.
        #[arg(long)]
        no_hooks: bool,
    },

    /// Manage projects: the partitions of the board.
    Project {
        /// What to do.
        #[command(subcommand)]
        cmd: ProjectCmd,
    },

    /// Validate the board files in this repository: `trailchart/<project>/`.
    Check {
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
    },

    /// Write this project's cards into `trailchart/<project>/cards/`.
    Export {
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
    },

    /// Add a card to the board and to its project directory, numbered for you.
    New {
        /// Short summary.
        #[arg(long)]
        title: String,
        /// Longer description.
        #[arg(long)]
        body: Option<String>,
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
    },

    /// Create the cards that exist only in files. Leaves existing cards alone.
    Import {
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
    },

    /// Copy the board's state into the files. Never creates or deletes a card.
    Pull {
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
    },

    /// Send the state the files declare to the board, one legal command per card.
    Push {
        /// The trailchart/ directory (default: search upwards from here).
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
        /// Who is pushing: an agent name, or `human`.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
    },

    /// Create a card in `idle`.
    Add {
        /// Card id, e.g. `demo-rounding`.
        id: String,
        /// Short summary (defaults to the id).
        #[arg(long)]
        title: Option<String>,
        /// Longer description.
        #[arg(long)]
        body: Option<String>,
    },

    /// Take an idle card.
    Claim {
        /// Card id.
        id: String,
        /// Agent taking it.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
        /// Lease length in seconds.
        #[arg(long, default_value_t = 1800)]
        lease: i64,
        /// Version you believe the card has (default: read it first).
        #[arg(long)]
        version: Option<u64>,
    },

    /// Push a lease out so a long task does not go off-trail.
    Renew {
        /// Card id.
        id: String,
        /// Agent holding it.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
        /// New lease length in seconds.
        #[arg(long, default_value_t = 1800)]
        lease: i64,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Hand a held card back to the pool.
    Release {
        /// Card id.
        id: String,
        /// Agent holding it.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
        /// Why.
        #[arg(long)]
        reason: Option<String>,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Stop work and say what must move first.
    Block {
        /// Card id.
        id: String,
        /// Agent (only needed if the card is in progress).
        #[arg(
            long = "as",
            env = "TT_AGENT",
            value_name = "AGENT",
            default_value = "human"
        )]
        agent: String,
        /// Who or what must move.
        #[arg(long, value_enum)]
        on: BlockReason,
        /// Mandatory explanation.
        #[arg(long)]
        reason: String,
        /// The card that must finish first (required with `dependency`).
        #[arg(long)]
        depends_on: Option<String>,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Clear a block; the card returns to the pool.
    Unblock {
        /// Card id.
        id: String,
        /// Agent clearing it.
        #[arg(
            long = "as",
            env = "TT_AGENT",
            value_name = "AGENT",
            default_value = "human"
        )]
        agent: String,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Close a card you did yourself: completion and acceptance in one step.
    HumanDone {
        /// Card id.
        id: String,
        /// What you did. Mandatory: it is the only record of the work.
        #[arg(long)]
        reason: String,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Finish a card. It still needs human verification.
    Done {
        /// Card id.
        id: String,
        /// Agent that did the work.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
        /// What was done.
        #[arg(long)]
        reason: Option<String>,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Reject finished work; the card goes back to the pool.
    Reopen {
        /// Card id.
        id: String,
        /// Who is rejecting it (human by default).
        #[arg(
            long = "as",
            env = "TT_AGENT",
            value_name = "AGENT",
            default_value = "human"
        )]
        agent: String,
        /// What was insufficient.
        #[arg(long)]
        reason: String,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Review a done card: annotate it with evidence, or reject it back to work.
    Review {
        /// Card id.
        id: String,
        /// Agent reviewing it. Must not be the card's owner.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: String,
        /// What was run, what was read, and what was not checked. Mandatory unless --reject.
        #[arg(long, conflicts_with = "reject")]
        evidence: Option<String>,
        /// Reject the work instead of approving it: returns the card to in_progress.
        #[arg(long)]
        reject: bool,
        /// Why the work is rejected. Mandatory with --reject.
        #[arg(long)]
        reason: Option<String>,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// Accept finished work. Human only.
    Verify {
        /// Card id.
        id: String,
        /// Version you believe the card has.
        #[arg(long)]
        version: Option<u64>,
    },

    /// What the reviews currently say, per reviewer.
    ///
    /// A snapshot, not a rate: a review that a later transition voided is gone from the
    /// card, so the history that would make a ratio lives in the event log, which file
    /// boards do not have.
    Audit,

    /// Accept every reviewed card that has gone quiet. Human only.
    ///
    /// Prints what it would accept unless `--yes` is given: an action that touches many
    /// cards at once should be seen before it happens.
    Accept {
        /// Only cards whose last change is older than this (30m, 12h, 7d, or an instant).
        #[arg(long)]
        older_than: Option<String>,
        /// Only cards reviewed by this agent.
        #[arg(long)]
        reviewed_by: Option<String>,
        /// Accept for real, instead of printing the list.
        #[arg(long)]
        yes: bool,
    },

    /// Override a live claim. Human only.
    #[command(name = "force-release")]
    ForceRelease {
        /// Card id.
        id: String,
        /// Why.
        #[arg(long)]
        reason: String,
    },

    /// Reclaim lapsed leases, then claim the longest-idle card. In file mode,
    /// `--reclaim <age>` clears a claim older than that age and claims nothing.
    Take {
        /// Agent taking work. Required unless `--reclaim` is given.
        #[arg(long = "as", env = "TT_AGENT", value_name = "AGENT")]
        agent: Option<String>,
        /// Lease length in seconds.
        #[arg(long, default_value_t = 1800)]
        lease: i64,
        /// File mode only: force-release every claim older than this (`30m`,
        /// `12h`, `7d`, `2026-12-01`) and claim nothing. A file board has no
        /// clock, so nothing expires without this act.
        #[arg(long, value_name = "AGE")]
        reclaim: Option<String>,
        /// Why the stale claims are being cleared; only with `--reclaim`.
        #[arg(long, value_name = "WHY")]
        reason: Option<String>,
    },

    /// Reclaim lapsed leases without claiming a card.
    Settle,

    /// One card with its history.
    Show {
        /// Card id.
        id: String,
        /// How many events to include.
        #[arg(long, default_value_t = 10)]
        events: u32,
    },

    /// Cards, newest activity first.
    List {
        /// Only this state.
        #[arg(long)]
        state: Option<String>,
        /// Only this owner.
        #[arg(long)]
        owner: Option<String>,
    },

    /// The board, ordered by what needs attention.
    Status,

    /// Recent events, newest first.
    Events {
        /// Only this card.
        #[arg(long)]
        card: Option<String>,
        /// Only this actor (`agent:hermes`, `human`).
        #[arg(long)]
        actor: Option<String>,
        /// Only events at or after this instant: `30m`, `12h`, `7d`, `2026-12-01`.
        #[arg(long, value_name = "WHEN")]
        since: Option<String>,
        /// How many; 0 means every one.
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },

    /// Everything that ever happened to one card, oldest last.
    Log {
        /// Card id.
        id: String,
    },

    /// The manual for agents: the whole contract, from the binary.
    Man {
        /// One section (lifecycle, verbs, states, errors, log, files, tokens,
        /// rules); without it, the whole manual.
        section: Option<String>,
    },

    /// Manage agent tokens.
    Token {
        /// What to do.
        #[command(subcommand)]
        cmd: TokenCmd,
    },

    /// Check a commit message for a `Card:` trailer; the commit-msg hook runs
    /// this, and it needs no board to be open.
    Hook {
        /// What to do.
        #[command(subcommand)]
        cmd: HookCmd,
    },

    /// Manage the repository's commit-msg hook: the shim that runs `tt hook`.
    Hooks {
        /// What to do.
        #[command(subcommand)]
        cmd: HooksCmd,
    },

    /// Explain the commit behind a line: blame, Card trailer, card record.
    Why {
        /// `<path>` or `<path>:<line>`.
        #[arg(value_name = "PATH[:LINE]")]
        target: String,
    },

    /// Print the card a commit names, with its Decisions and Done evidence.
    Explain {
        /// Commit, branch, tag, or any rev git understands.
        #[arg(value_name = "REV")]
        rev: String,
    },

    /// Show how the CLI resolved its configuration.
    Doctor,
}

/// Hook entry points, called by the shim `tt hooks install` writes.
#[derive(Debug, Subcommand)]
pub enum HookCmd {
    /// Validate one commit message file against the board.
    CommitMsg {
        /// Path to the message file git handed the hook.
        file: PathBuf,
    },
}

/// Installing and inspecting the repository's commit-msg hook.
#[derive(Debug, Subcommand)]
pub enum HooksCmd {
    /// Write `.githooks/commit-msg` and point `core.hooksPath` at it.
    Install,
    /// Print whether the hook is installed, conflicted, or absent.
    Status,
    /// Remove the hook, when it is tt's.
    Uninstall,
}

/// Token administration.
#[derive(Debug, Subcommand)]
pub enum TokenCmd {
    /// Mint a token for an agent (printed once).
    Add {
        /// Agent name.
        agent: String,
        /// What the token may do.
        #[arg(long, value_enum, default_value_t = ScopeChoice::Agent)]
        scope: ScopeChoice,
        /// Bind an agent token to one project (default: unbound, the whole board).
        ///
        /// A pinned session (`$TT_PROJECT`) narrows it too. Agent tokens only.
        #[arg(long, value_name = "SLUG")]
        project: Option<String>,
    },
    /// Revoke one token by handle, or every active token of an agent.
    Revoke {
        /// Handle from `tt token ls`: the first 8 characters of the hash.
        #[arg(long, value_name = "HANDLE", conflicts_with = "agent")]
        id: Option<String>,
        /// Agent name: revokes every active token it owns.
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// List tokens by handle, without their secrets.
    #[command(name = "ls", alias = "list")]
    List,
}

/// Where the board lives, when the default is not wanted.
///
/// With neither variant named, `tt` resolves the source itself: `--server`, then
/// `--db`, then this repository's files. An explicit variant that contradicts
/// `--db` or `--server` is a usage error naming both, never a silent winner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Source {
    /// This repository's card files: no database, no server, no tokens. The
    /// default when no other source is named.
    Files,
    /// The SQLite database: `--db`, or the default path.
    Db,
}

/// Blocking reason as typed on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BlockReason {
    /// A human decision is required.
    Human,
    /// Another card must finish first.
    Dependency,
    /// The agent paused itself and will resume.
    #[value(name = "self")]
    SelfPause,
}

/// Token scope as typed on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ScopeChoice {
    /// Acts as one agent.
    Agent,
    /// Acts as the human referee.
    Human,
}
