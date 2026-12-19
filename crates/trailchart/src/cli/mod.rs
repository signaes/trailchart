//! trailchart command line: the board agents talk to.
//!
//! Exit codes are part of the contract:
//! 0 ok, 1 usage, 2 version conflict, 3 not found, 4 rejected, 5 transport/db,
//! 6 unauthorized.

mod args;
mod backend;
mod cards;
mod check;
mod context;
mod error;
mod file_scope;
mod files;
mod hook;
mod hooks;
mod man;
mod projects;
mod push;
mod reads;
mod render;
pub mod repo;
mod reviews;
mod source;
mod take;
mod tokens;
mod trailer;
mod util;
mod why;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::args::{Cli, Cmd};
use crate::cli::backend::{Backend, Files, Local};
use crate::cli::error::CliError;

pub(crate) use file_scope::pick_project;

/// Exit the way a SIGPIPE death would, without printing a panic message.
///
/// `std::io::stdout` panics when the reader closed the pipe; a command-line
/// tool should just stop. The default panic hook stays in place for every
/// other failure.
#[cfg(unix)]
fn exit_quietly_on_broken_pipe() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let text = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if text.contains("Broken pipe") {
            std::process::exit(141);
        }
        default_hook(info);
    }));
}

/// Parse arguments and run.
pub fn run() -> ExitCode {
    // Rust makes SIGPIPE ignored and turns a closed stdout into a panic, so
    // `tt status | head -3` looks like a crash. Restoring the signal needs
    // unsafe, which the crate forbids, so the broken-pipe panic is handled
    // here instead: exit silently on SIGPIPE's conventional status, and let
    // every other panic print as usual.
    #[cfg(unix)]
    exit_quietly_on_broken_pipe();

    // clap exits 2 on a usage error, which would collide with the exit code we
    // reserve for version conflicts. Usage is 1; --help/--version still exit 0.
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let code = if err.use_stderr() { 1 } else { 0 };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    match execute(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tt: {err}");
            ExitCode::from(err.exit_code())
        }
    }
}

fn execute(cli: Cli) -> Result<(), CliError> {
    // `tt man` answers without a board: no database, no token, no server. It is
    // handled before anything opens one, so it works on a machine that has never
    // run `tt init` — which is exactly the machine an agent may be on.
    if let Cmd::Man { section } = &cli.cmd {
        print!("{}", man::render(section.as_deref())?);
        return Ok(());
    }
    // `init` is the one verb whose job is to create what every other verb requires, so
    // it is answered before a backend is opened: `Files::open` refuses a working
    // directory with no board and a project filter that names nothing, which are
    // exactly the two conditions `init` exists to fix.
    // The hook verbs answer before a backend too: `tt hook commit-msg` runs
    // inside git, where there may be no board at all, and `tt hooks` manages a
    // repository file rather than a board read. Neither needs one to open.
    match &cli.cmd {
        Cmd::Hook { cmd } => {
            hook::run(cmd)?;
            return Ok(());
        }
        Cmd::Hooks { cmd } => {
            hooks::run(cmd, cli.json)?;
            return Ok(());
        }
        // `why` and `explain` read git and the card files, never a backend.
        Cmd::Why { target } => {
            why::why(target)?;
            return Ok(());
        }
        Cmd::Explain { rev } => {
            why::explain(rev)?;
            return Ok(());
        }
        _ => {}
    }
    if let Cmd::Init { no_hooks } = cli.cmd
        && cli.db.is_none()
        && cli.server.is_none()
    {
        return projects::init_file(cli.project.as_deref(), cli.json, no_hooks);
    }
    let json = cli.json;
    let db = cli.db.clone().unwrap_or_else(util::default_db_path);
    // The source is resolved once, by `choose`: an explicit `--source` decides
    // and contradicts nothing, and with nothing explicit the files are the
    // default only after `--server` and `--db` have had their turn.
    let mut backend: Box<dyn Backend> =
        match source::choose(cli.source, cli.db.as_deref(), cli.server.as_deref())? {
            source::Choice::Files => Box::new(Files::open(cli.project.clone())?),
            source::Choice::Database => Box::new(Local::open(db.clone(), cli.project.clone())?),
            source::Choice::Remote(base) => source::remote_backend(&base, &cli)?,
        };
    let now = util::now();
    // A caller may pin the idempotency key; otherwise every invocation gets one.
    let event_id = cli.event_id.clone().unwrap_or_else(util::event_id);
    let mut cx = context::Context {
        backend: &mut *backend,
        json,
        now,
        event_id: &event_id,
        db,
    };

    match cli.cmd {
        // Answered before a backend existed; unreachable here by construction.
        Cmd::Man { .. } => {}

        // File mode returned before any backend was opened; here a database was asked for.
        Cmd::Init { .. } => projects::init_db(&cx)?,

        // Answered before a backend existed; unreachable here by construction.
        Cmd::Hook { .. } | Cmd::Hooks { .. } | Cmd::Why { .. } | Cmd::Explain { .. } => {}

        Cmd::Project { cmd } => projects::run(&mut cx, cmd)?,
        Cmd::Check { dir } => check::run(&cx, dir.as_deref())?,
        Cmd::Export { dir } => files::export(&mut cx, dir.as_deref())?,
        Cmd::New { title, body, dir } => {
            files::new_card(&mut cx, &title, body.as_deref(), dir.as_deref())?;
        }
        Cmd::Import { dir } => files::import(&mut cx, dir.as_deref())?,
        Cmd::Pull { dir } => files::pull(&mut cx, dir.as_deref())?,
        Cmd::Push { dir, agent } => push::run(&mut cx, dir.as_deref(), &agent)?,

        Cmd::Add { id, title, body } => {
            cards::add(&mut cx, &id, title.as_deref(), body.as_deref())?;
        }
        Cmd::Claim {
            id,
            agent,
            lease,
            version,
        } => cards::claim(&mut cx, &id, &agent, lease, version)?,
        Cmd::Renew {
            id,
            agent,
            lease,
            version,
        } => cards::renew(&mut cx, &id, &agent, lease, version)?,
        Cmd::Release {
            id,
            agent,
            reason,
            version,
        } => cards::release(&mut cx, &id, &agent, reason.as_deref(), version)?,
        Cmd::Block {
            id,
            agent,
            on,
            reason,
            depends_on,
            version,
        } => cards::block(
            &mut cx,
            &id,
            &agent,
            on,
            &reason,
            depends_on.as_deref(),
            version,
        )?,
        Cmd::Unblock { id, agent, version } => cards::unblock(&mut cx, &id, &agent, version)?,
        Cmd::HumanDone {
            id,
            reason,
            version,
        } => cards::human_done(&mut cx, &id, &reason, version)?,
        Cmd::Done {
            id,
            agent,
            reason,
            version,
        } => cards::done(&mut cx, &id, &agent, reason.as_deref(), version)?,
        Cmd::Reopen {
            id,
            agent,
            reason,
            version,
        } => cards::reopen(&mut cx, &id, &agent, &reason, version)?,
        Cmd::Review {
            id,
            agent,
            evidence,
            reject,
            reason,
            version,
        } => reviews::review(
            &mut cx,
            &id,
            &agent,
            evidence.as_deref(),
            reject,
            reason.as_deref(),
            version,
        )?,
        Cmd::Verify { id, version } => cards::verify(&mut cx, &id, version)?,
        Cmd::Audit => reviews::audit(&mut cx)?,
        Cmd::Accept {
            older_than,
            reviewed_by,
            yes,
        } => reviews::accept(&mut cx, older_than.as_deref(), reviewed_by.as_deref(), yes)?,
        Cmd::ForceRelease { id, reason } => cards::force_release(&mut cx, &id, &reason)?,

        Cmd::Take {
            agent,
            lease,
            reclaim,
            reason,
        } => take::take(
            &mut cx,
            agent.as_deref(),
            lease,
            reclaim.as_deref(),
            reason.as_deref(),
        )?,
        Cmd::Settle => take::settle(&mut cx)?,

        Cmd::Show { id, events } => reads::show(&mut cx, &id, events)?,
        Cmd::List { state, owner } => reads::list(&mut cx, state.as_deref(), owner.as_deref())?,
        Cmd::Status => reads::status(&mut cx)?,
        Cmd::Events {
            card,
            actor,
            since,
            limit,
        } => reads::events(
            &mut cx,
            card.as_deref(),
            actor.as_deref(),
            since.as_deref(),
            limit,
        )?,
        Cmd::Log { id } => reads::log(&mut cx, &id)?,

        Cmd::Token { cmd } => tokens::run(&mut cx, cmd)?,

        Cmd::Doctor => reads::doctor(&mut cx)?,
    }

    Ok(())
}
