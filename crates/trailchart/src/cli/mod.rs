//! trailchart command line: the board agents talk to.
//!
//! Exit codes are part of the contract:
//! 0 ok, 1 usage, 2 version conflict, 3 not found, 4 rejected, 5 transport/db,
//! 6 unauthorized.

mod args;
mod backend;
mod error;
mod man;
mod render;
pub mod repo;
mod util;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use serde_json::json;

use crate::protocol::{BoardFile, CardView};
use crate::state::{
    Actor, BlockedOn, CardEvent, CardId, CardState, Command, Decision, EventKind, Intent, reconcile,
};
use crate::store::{Scope, Store};
use args::{BlockReason, Cli, Cmd, ProjectCmd, ScopeChoice, Source, TokenCmd};
#[cfg(feature = "remote")]
use backend::Remote;
use backend::{Backend, Files, Local, TokenTarget};
use error::CliError;

/// Turn a card as the board knows it into a card file.
///
/// File-backed projects name their cards `<slug>-<number>`, so the number is
/// visible in the path and the project is visible in the id. A card that does
/// not follow the rule cannot be filed without inventing an identity, so it is
/// refused with the fix rather than renamed behind the user's back.
fn card_doc(view: &CardView, slug: &str) -> Result<crate::protocol::CardDoc, CliError> {
    use crate::state::CardState;
    let prefix = format!("{slug}-");
    let numbered = view
        .id
        .strip_prefix(&prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()));
    if !numbered {
        return Err(CliError::Rejected(format!(
            "card '{}' is not named '{prefix}0001'; file-backed cards are numbered per project",
            view.id
        )));
    }
    let state = CardState::parse(&view.state).ok_or_else(|| {
        CliError::Rejected(format!(
            "card '{}' has unknown state '{}'",
            view.id, view.state
        ))
    })?;
    Ok(crate::protocol::CardDoc {
        meta: crate::protocol::CardMeta {
            id: view.id.clone(),
            title: view.title.clone(),
            state,
            owner: view.owner.clone(),
            // The board keeps a lease, not a claim instant: exporting one
            // would invent a timestamp nobody recorded.
            claimed_at: None,
            attempts: view.attempts,
            blocked_on: view.blocked_on.clone(),
            blocked_reason: view.blocked_reason.clone(),
            depends_on: view.depends_on.iter().cloned().collect(),
            verified_at: view.verified_at.map(crate::protocol::format_stamp),
            reviewed_by: view.reviewed_by.clone(),
            reviewed_at: view.reviewed_at.map(crate::protocol::format_stamp),
            reviewed_version: view.reviewed_version,
            evidence: view.evidence.clone(),
            created: crate::protocol::format_stamp(view.created_at),
        },
        body: view.body.clone().unwrap_or_default(),
    })
}

/// Which project a repository command applies to: the explicit one, else the
/// only project in the repository. Two projects and no `--project` is a usage
/// error naming them, because a guess would edit the wrong board.
pub(crate) fn pick_project(explicit: Option<&str>, repo: &repo::Repo) -> Result<String, CliError> {
    if let Some(slug) = explicit {
        return Ok(slug.to_owned());
    }
    let slugs = repo.projects()?;
    match slugs.len() {
        1 => Ok(slugs[0].clone()),
        0 => Err(CliError::Invalid(format!(
            "no projects in {}; name one with --project <slug>",
            repo.root().display()
        ))),
        _ => Err(CliError::Invalid(format!(
            "{} holds several projects ({}); name one with --project",
            repo.root().display(),
            slugs.join(", ")
        ))),
    }
}

/// Every project in the repository, or just the one the caller named.
///
/// The repository is the authority: a card's project is the directory it lives
/// in, so `--project` can only narrow an import or a pull to one of the
/// projects actually present. A slug that names nothing there is a typo, not a
/// filter, and it is refused instead of silently importing nothing or — worse —
/// importing into the project the client happens to be bound to.
fn projects_to_touch(repo: &repo::Repo, explicit: Option<&str>) -> Result<Vec<String>, CliError> {
    let present = repo.projects()?;
    match explicit {
        Some(slug) if present.iter().any(|known| known == slug) => Ok(vec![slug.to_owned()]),
        Some(slug) => {
            let holds = if present.is_empty() {
                "no projects".to_owned()
            } else {
                format!("'{}'", present.join("', '"))
            };
            Err(CliError::Invalid(format!(
                "--project '{slug}' is not in {}: it holds {holds}",
                repo.root().display()
            )))
        }
        None => Ok(present),
    }
}

/// Events as JSON: the epoch stays for machines, and an ISO instant rides along
/// because `1796932277` is not a date anyone can read.
fn events_json(events: &[CardEvent]) -> Vec<serde_json::Value> {
    events
        .iter()
        .map(|event| {
            let mut value = serde_json::to_value(crate::protocol::EventWire::from(event))
                .unwrap_or(serde_json::Value::Null);
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "at_iso".to_owned(),
                    serde_json::Value::String(crate::protocol::format_stamp(event.at)),
                );
            }
            value
        })
        .collect()
}

/// Prepend the creation, which the board stores on the card rather than as an
/// event: a log that starts at the first transition starts mid-sentence.
fn with_created(view: &CardView, mut events: Vec<CardEvent>) -> Result<Vec<CardEvent>, CliError> {
    if events.iter().any(|event| event.kind == EventKind::Created) {
        return Ok(events);
    }
    let card = CardId::parse(&view.id)
        .map_err(|e| CliError::Invalid(format!("card id '{}': {e}", view.id)))?;
    let created = CardEvent {
        // Not a stored record, so it has no sequence number.
        seq: None,
        card,
        kind: EventKind::Created,
        actor: "-".to_owned(),
        at: view.created_at,
        from: CardState::Idle,
        to: CardState::Idle,
        reason: None,
        version: 0,
    };
    events.push(created);
    Ok(events)
}

/// The three facts reconciliation needs, read off a wire view.
fn snapshot(view: &CardView) -> Result<crate::state::Snapshot, CliError> {
    use crate::state::{AgentId, CardState};
    let state = CardState::parse(&view.state).ok_or_else(|| {
        CliError::Rejected(format!(
            "card '{}' has unknown state '{}'",
            view.id, view.state
        ))
    })?;
    let owner = view
        .owner
        .as_ref()
        .map(|name| AgentId::parse(name.clone()))
        .transpose()
        .map_err(|e| CliError::Rejected(format!("card '{}': {e}", view.id)))?;
    Ok(crate::state::Snapshot {
        state,
        owner,
        version: view.version,
    })
}

/// Create `trailchart/<slug>/` in the working directory, once.
///
/// The title is the slug with its first letter raised, because a manifest needs one and
/// `main` reads better as `Main` in `tt project ls`. Idempotent by design: `init` is a
/// thing people type twice, and the second time is not an error.
fn init_board(project: Option<&str>, json: bool) -> Result<(), CliError> {
    let slug = project.unwrap_or(crate::store::DEFAULT_PROJECT);
    let dir = Path::new("trailchart").join(slug);
    let manifest = dir.join("board.toml");
    if manifest.is_file() {
        if json {
            println!("{}", json!({ "project": slug, "created": false }));
        } else {
            println!("trailchart/{slug}/ is already a board");
        }
        return Ok(());
    }
    std::fs::create_dir_all(dir.join("cards"))
        .map_err(|e| CliError::Invalid(format!("could not create {}: {e}", dir.display())))?;
    let mut chars = slug.chars();
    let title = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => return Err(CliError::Invalid("a project needs a name".to_owned())),
    };
    let board = BoardFile::new(slug, &title);
    let rendered = board
        .render()
        .map_err(|e| CliError::Invalid(format!("could not write {}: {e}", manifest.display())))?;
    std::fs::write(&manifest, rendered)
        .map_err(|e| CliError::Invalid(format!("could not write {}: {e}", manifest.display())))?;
    if json {
        println!(
            "{}",
            json!({ "project": slug, "created": true, "path": dir.display().to_string() })
        );
    } else {
        println!("board at {}/ (board.toml + cards/)", dir.display());
    }
    Ok(())
}

/// The client half, compiled only when the feature is on.
///
/// A build without it still understands `--server` far enough to say what is missing: a
/// silent fallback to the files would write a board nobody asked for, in a directory the
/// caller thought was a cache.
#[cfg(feature = "remote")]
fn remote_backend(base: String, cli: &Cli) -> Result<Box<dyn Backend>, CliError> {
    let token = cli
        .token
        .clone()
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| CliError::Invalid("server mode needs --token or TT_TOKEN".to_owned()))?;
    Ok(Box::new(Remote::new(base, token, cli.project.clone())?))
}

#[cfg(not(feature = "remote"))]
fn remote_backend(base: String, _cli: &Cli) -> Result<Box<dyn Backend>, CliError> {
    Err(CliError::Invalid(format!(
        "this build has no HTTP client: rebuild with --features remote to talk to {base}, \
         or drop --server to work on the files"
    )))
}

fn require_repo(repo: &repo::Repo) -> Result<(), CliError> {
    if repo.exists() {
        Ok(())
    } else {
        Err(CliError::Invalid(format!(
            "no trailchart/ directory at {}",
            repo.root().display()
        )))
    }
}

/// Refuse a verb that copies between a board and the files when the files are
/// the board: there is no other side to copy to, and pretending would either
/// duplicate the work or silently delete it.
fn needs_a_board(backend: &dyn Backend, verb: &str) -> Result<(), CliError> {
    if !backend.is_file_board() {
        return Ok(());
    }
    Err(CliError::Rejected(format!(
        "`{verb}` copies between a board and its files; in file mode (the default when no --db and no --server is given, or with --source files) the files are the board, so `tt new` adds a card and `tt check` validates them"
    )))
}

/// Where the data lives once flags, environment and defaults are resolved.
///
/// Precedence is fixed and never inferred: an explicit `--source`/`TT_SOURCE`
/// decides, and a contradiction with `--db`/`--server` is a usage error naming
/// both rather than a quiet winner. With nothing explicit, `--server` comes
/// first, then `--db`, and only then this repository's files — which is why
/// setting `TT_DB` in a checkout keeps using the database even though
/// `trailchart/` is right there.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    /// `trailchart/<project>/cards/` at or above the working directory.
    Files,
    /// A SQLite database: `--db`, or the default path.
    Database,
    /// An HTTP server at this base URL.
    Remote(String),
}

fn choose(
    source: Option<Source>,
    db: Option<&Path>,
    server: Option<&str>,
) -> Result<Choice, CliError> {
    // An empty TT_SERVER means "no server", so `TT_SERVER= tt ...` works.
    let server = server.map(str::trim).filter(|base| !base.is_empty());
    match (source, db, server) {
        (Some(Source::Files), Some(path), _) => Err(CliError::Invalid(format!(
            "--source files and --db {} name different boards: --source/TT_SOURCE asks for the repository's files, --db/TT_DB for a database; pass one",
            path.display()
        ))),
        (Some(Source::Files), None, Some(base)) => Err(CliError::Invalid(format!(
            "--source files and --server {base} name different boards: --source/TT_SOURCE asks for the repository's files, --server/TT_SERVER for a server; pass one"
        ))),
        (Some(Source::Db), _, Some(base)) => Err(CliError::Invalid(format!(
            "--source db and --server {base} name different boards: --source/TT_SOURCE asks for a database, --server/TT_SERVER for a server; pass one"
        ))),
        (Some(Source::Files), None, None) => Ok(Choice::Files),
        // `--source db` keeps the old behaviour explicit, with `--db` or the
        // default path; `--server` was refused above.
        (Some(Source::Db), _, None) => Ok(Choice::Database),
        (None, _, Some(base)) => Ok(Choice::Remote(base.to_owned())),
        (None, Some(_), None) => Ok(Choice::Database),
        (None, None, None) => Ok(Choice::Files),
    }
}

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
    if matches!(cli.cmd, Cmd::Init) && cli.db.is_none() && cli.server.is_none() {
        return init_board(cli.project.as_deref(), cli.json);
    }
    let json = cli.json;
    let db = cli.db.clone().unwrap_or_else(util::default_db_path);
    // The source is resolved once, by `choose`: an explicit `--source` decides
    // and contradicts nothing, and with nothing explicit the files are the
    // default only after `--server` and `--db` have had their turn.
    let mut backend: Box<dyn Backend> =
        match choose(cli.source, cli.db.as_deref(), cli.server.as_deref())? {
            Choice::Files => Box::new(Files::open(cli.project.clone())?),
            Choice::Database => Box::new(Local::open(db.clone(), cli.project.clone())?),
            Choice::Remote(base) => remote_backend(base, &cli)?,
        };
    let now = util::now();
    // A caller may pin the idempotency key; otherwise every invocation gets one.
    let event_id = cli.event_id.clone().unwrap_or_else(util::event_id);

    match cli.cmd {
        // Answered before a backend existed; unreachable here by construction.
        Cmd::Man { .. } => {}

        // File mode returned before any backend was opened; here a database was asked for.
        Cmd::Init => {
            Store::open(&db)?;
            if json {
                println!("{}", json!({ "db": db.display().to_string() }));
            } else {
                println!("{}", db.display());
            }
        }

        Cmd::Project { cmd } => match cmd {
            ProjectCmd::New { slug, title } => {
                let project = backend.create_project(&slug, title.as_deref())?;
                emit(json, &project, || {
                    format!("project '{}' created", project.slug)
                })?;
            }
            ProjectCmd::Ls => {
                let list = backend.projects()?;
                emit(json, &list, || render::projects(&list))?;
            }
        },

        Cmd::Check { dir } => {
            let repo = repo::locate(dir.as_deref())?;
            if !repo.exists() {
                return Err(CliError::Invalid(format!(
                    "no trailchart/ directory at {}",
                    repo.root().display()
                )));
            }
            let mut checked = 0;
            let mut problems = Vec::new();
            // The unnamed project is `main`. A board still sitting in `default/` is not
            // adopted: its slug prefixes every card id, so renaming the directory rewrites
            // the ids, and that is a decision a human makes with the diff in front of them.
            if repo.root().join("default").join("board.toml").is_file() {
                problems.push(
                    "default/: the unnamed project is called main - \
                     `git mv trailchart/default trailchart/main` and rename its cards \
                     (default-0001 becomes main-0001); not done for you, because an id \
                     rewrite is a decision, not a cleanup"
                        .to_owned(),
                );
            }
            for slug in repo.projects()? {
                let project = repo.load(&slug)?;
                checked += project.cards.len();
                problems.extend(project.check().into_iter().map(|p| format!("{slug}/{p}")));
            }
            if json {
                println!(
                    "{}",
                    json!({
                        "root": repo.root().display().to_string(),
                        "cards": checked,
                        "problems": problems,
                    })
                );
            } else if problems.is_empty() {
                println!("ok: {checked} cards in {}", repo.root().display());
            }
            if !problems.is_empty() {
                return Err(CliError::Rejected(problems.join("\n")));
            }
        }

        Cmd::Export { dir } => {
            needs_a_board(&*backend, "export")?;
            let slug = backend
                .project()
                .map(str::to_owned)
                .ok_or_else(|| CliError::Invalid("export needs --project <slug>".to_owned()))?;
            let views = backend.all()?;
            let repo = repo::locate(dir.as_deref())?;
            let project = match repo.load(&slug) {
                Ok(project) => project,
                Err(repo::RepoError::NoProject(_)) => repo.create(&slug, None)?,
                Err(err) => return Err(err.into()),
            };
            for view in &views {
                let card = card_doc(view, &slug)?;
                project.write_card(&card)?;
            }
            if json {
                println!(
                    "{}",
                    json!({ "project": slug.clone(), "cards": views.len(), "dir": project.dir.display().to_string() })
                );
            } else {
                println!(
                    "exported {} cards to {}",
                    views.len(),
                    project.dir.display()
                );
            }
        }

        Cmd::New { title, body, dir } => {
            // A file board has no database to create the card in: the number is
            // chosen and the file written in one locked step.
            if let Some(view) = backend.create_numbered(dir.as_deref(), &title, body.as_deref())? {
                let id = view.id.clone();
                emit(json, &view, || {
                    format!("{id} created (the files are the board)")
                })?;
            } else {
                let repo = repo::locate(dir.as_deref())?;
                let slug = pick_project(backend.project(), &repo)?;
                // A brand-new repository has no directory yet; `new` is the verb
                // that creates one, the same way `export` does.
                let project = match repo.load(&slug) {
                    Ok(project) => project,
                    Err(repo::RepoError::NoProject(_)) => repo.create(&slug, None)?,
                    Err(err) => return Err(err.into()),
                };
                // The board must know the project before it can hold a card in it.
                // Creating one is a human act, so an agent on a fresh project gets
                // the same 403 it would get from `tt project new`.
                if !backend.projects()?.iter().any(|known| known.slug == slug) {
                    backend.create_project(&slug, None)?;
                }
                let id = format!("{slug}-{:04}", project.next_number());
                let view = backend.create(&id, &title, body.as_deref())?;
                project.write_card(&card_doc(&view, &slug)?)?;
                emit(json, &view, || {
                    format!("{id} created in {} and on the board", project.dir.display())
                })?;
            }
        }

        Cmd::Import { dir } => {
            needs_a_board(&*backend, "import")?;
            let repo = repo::locate(dir.as_deref())?;
            require_repo(&repo)?;
            let (mut created, mut kept) = (0, 0);
            for slug in projects_to_touch(&repo, backend.project())? {
                let project = repo.load(&slug)?;
                for doc in &project.cards {
                    if backend.get(&doc.meta.id)?.is_some() {
                        kept += 1;
                        continue;
                    }
                    // The project is the directory's, never the client's: a
                    // multi-project repository imported with no `--project`
                    // would otherwise land every card in one project.
                    let prefix = format!("{slug}-");
                    if !doc.meta.id.starts_with(&prefix) {
                        return Err(CliError::Invalid(format!(
                            "'{}' cannot be imported into project '{slug}': cards in {} start with '{prefix}'",
                            doc.meta.id,
                            project.dir.display()
                        )));
                    }
                    backend.create_in(
                        &slug,
                        &doc.meta.id,
                        &doc.meta.title,
                        Some(doc.body.as_str()),
                    )?;
                    created += 1;
                }
            }
            if json {
                println!("{}", json!({ "created": created, "already": kept }));
            } else {
                println!("imported {created} cards, {kept} already on the board");
            }
        }

        Cmd::Pull { dir } => {
            let repo = repo::locate(dir.as_deref())?;
            require_repo(&repo)?;
            if backend.is_file_board() {
                // The files are both ends of the copy: there is no second side
                // to pull from. Say so, with the counters a script already
                // parses, rather than report a pull that never ran.
                if json {
                    println!("{}", json!({ "updated": 0, "absent": 0 }));
                } else {
                    println!("nothing to pull: the files are the board");
                }
                return Ok(());
            }
            let (mut updated, mut missing) = (0, 0);
            for slug in projects_to_touch(&repo, backend.project())? {
                let project = repo.load(&slug)?;
                for mut doc in project.cards.clone() {
                    match backend.get(&doc.meta.id)? {
                        Some(view) => {
                            if repo::absorb(&mut doc, &view) {
                                project.write_card(&doc)?;
                                updated += 1;
                            }
                        }
                        None => missing += 1,
                    }
                }
            }
            if json {
                println!("{}", json!({ "updated": updated, "absent": missing }));
            } else {
                println!("pulled into {updated} cards, {missing} not on the board");
            }
        }

        Cmd::Push { dir, agent } => {
            let repo = repo::locate(dir.as_deref())?;
            require_repo(&repo)?;
            if backend.is_file_board() {
                // Nothing is derived on the other side: state, owner, attempts
                // and acceptance are all in the file already. A no-op that says
                // so is what a script running `push` after every edit needs.
                if json {
                    println!(
                        "{}",
                        json!({ "sent": 0, "settled": 0, "stuck": Vec::<String>::new() })
                    );
                } else {
                    println!("nothing to push: the files are the board");
                }
                return Ok(());
            }
            let actor = util::actor(&agent)?;
            let (mut sent, mut settled) = (0, 0);
            let mut stuck = Vec::new();
            for slug in projects_to_touch(&repo, backend.project())? {
                let project = repo.load(&slug)?;
                for doc in &project.cards {
                    let Some(view) = backend.get(&doc.meta.id)? else {
                        stuck.push(format!(
                            "{}: not on the board; run `tt import`",
                            doc.meta.id
                        ));
                        continue;
                    };
                    let board = snapshot(&view)?;
                    let why = format!("pushed from trailchart/{slug}/{}", doc.meta.id);
                    let intent = Intent {
                        state: doc.meta.state,
                        blocked_on: doc.meta.blocked_on.as_deref().and_then(BlockedOn::parse),
                        blocked_reason: doc.meta.blocked_reason.as_deref(),
                        // One id travels; a file naming several contributes the
                        // first, and `check` has already refused malformed ones.
                        depends_on: doc
                            .meta
                            .depends_on
                            .first()
                            .and_then(|id| CardId::parse(id.clone()).ok()),
                        lease: 1800,
                        why: &why,
                    };
                    match reconcile(&intent, &board, &actor) {
                        Decision::Settled => settled += 1,
                        Decision::Send(command) => {
                            // Deterministic per (card, from, to): a retry after a
                            // timeout replays instead of applying twice.
                            let event_id = format!(
                                "push:{}:{}->{}",
                                doc.meta.id,
                                board.state.as_str(),
                                doc.meta.state.as_str()
                            );
                            backend.apply(&actor, &doc.meta.id, &command, &event_id)?;
                            sent += 1;
                        }
                        Decision::Stuck(why) => stuck.push(format!("{}: {why}", doc.meta.id)),
                    }
                }
            }
            if json {
                println!(
                    "{}",
                    json!({ "sent": sent, "settled": settled, "stuck": stuck })
                );
            } else {
                println!("pushed {sent} cards, {settled} already settled");
            }
            if !stuck.is_empty() {
                return Err(CliError::Rejected(stuck.join("\n")));
            }
        }

        Cmd::Add { id, title, body } => {
            let title = title.unwrap_or_else(|| id.clone());
            let view = backend.create(&id, &title, body.as_deref())?;
            emit(json, &view, || render::card(&view, now))?;
        }

        Cmd::Claim {
            id,
            agent,
            lease,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome =
                backend.apply(&actor, &id, &Command::claim(lease, expected), &event_id)?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Renew {
            id,
            agent,
            lease,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome =
                backend.apply(&actor, &id, &Command::renew(lease, expected), &event_id)?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Release {
            id,
            agent,
            reason,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome = backend.apply(
                &actor,
                &id,
                &Command::release(reason.as_deref(), expected),
                &event_id,
            )?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Block {
            id,
            agent,
            on,
            reason,
            depends_on,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let on = match on {
                BlockReason::Human => BlockedOn::Human,
                BlockReason::Dependency => BlockedOn::Dependency,
                BlockReason::SelfPause => BlockedOn::SelfPause,
            };
            let depends_on = match depends_on {
                Some(dep) => Some(
                    CardId::parse(dep)
                        .map_err(|e| CliError::Invalid(format!("--depends-on: {e}")))?,
                ),
                None => None,
            };
            let outcome = backend.apply(
                &actor,
                &id,
                &Command::block(on, &reason, depends_on, expected),
                &event_id,
            )?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Unblock { id, agent, version } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome = backend.apply(&actor, &id, &Command::unblock(expected), &event_id)?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::HumanDone {
            id,
            reason,
            version,
        } => {
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome = backend.apply(
                &Actor::Human,
                &id,
                &Command::human_done(&reason, expected),
                &event_id,
            )?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Done {
            id,
            agent,
            reason,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome = backend.apply(
                &actor,
                &id,
                &Command::done(reason.as_deref(), expected),
                &event_id,
            )?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Reopen {
            id,
            agent,
            reason,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome =
                backend.apply(&actor, &id, &Command::reopen(&reason, expected), &event_id)?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Review {
            id,
            agent,
            evidence,
            reject,
            reason,
            version,
        } => {
            let actor = util::actor(&agent)?;
            let reviewer = match actor {
                Actor::Agent(id) => id,
                _ => {
                    return Err(CliError::Invalid(
                        "review is an agent verb: pass --as <agent>; a human accepts work with `tt verify`"
                            .to_owned(),
                    ));
                }
            };
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome = if reject {
                let reason = reason.unwrap_or_default();
                if reason.trim().is_empty() {
                    return Err(CliError::Invalid(
                        "review --reject requires a non-empty --reason".to_owned(),
                    ));
                }
                backend.reject_review(&reviewer, &id, expected, &reason, &event_id)?
            } else {
                let evidence = evidence.unwrap_or_default();
                if evidence.trim().is_empty() {
                    return Err(CliError::Invalid(
                        "review requires a non-empty --evidence (what was run, what was read, what was not checked)"
                            .to_owned(),
                    ));
                }
                backend.review(&reviewer, &id, expected, &evidence, &event_id)?
            };
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Verify { id, version } => {
            let expected = expected_version(&mut *backend, &id, version)?;
            let outcome =
                backend.apply(&Actor::Human, &id, &Command::verify(expected), &event_id)?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Audit => {
            let mut by_reviewer: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            for view in backend.all()? {
                let Some(who) = view.reviewed_by.as_deref() else {
                    continue;
                };
                // Provenance, not currency: an accepted card keeps the reviewer who was
                // leaned on, and that is the number worth counting.
                let entry = by_reviewer.entry(who.to_owned()).or_default();
                entry.0 += 1;
                if view.verified_at.is_some() {
                    entry.1 += 1;
                }
            }
            if json {
                let rows: Vec<_> = by_reviewer
                    .iter()
                    .map(|(who, (reviewed, accepted))| {
                        json!({ "reviewer": who, "reviewed": reviewed, "accepted": accepted,
                                "pending": reviewed - accepted })
                    })
                    .collect();
                println!("{}", json!({ "reviewers": rows }));
            } else if by_reviewer.is_empty() {
                println!("no card carries a current review");
            } else {
                for (who, (reviewed, accepted)) in &by_reviewer {
                    println!(
                        "{who:24} {reviewed:>3} reviewed  {accepted:>3} accepted  {:>3} pending",
                        reviewed - accepted
                    );
                }
                println!(
                    "a snapshot, not a rate: a review a later transition voided left no \
                     trace on the card, so agreement needs the event log (db or server)"
                );
            }
        }

        Cmd::Accept {
            older_than,
            reviewed_by,
            yes,
        } => {
            let cutoff = match older_than.as_deref() {
                Some(text) => Some(util::since(text, now)?),
                None => None,
            };
            // A review that is not current is not a review: the card moved after it was
            // read, so accepting it would accept something nobody looked at.
            let chosen: Vec<CardView> = backend
                .all()?
                .into_iter()
                .filter(|view| view.state == "done" && view.is_review_current())
                .filter(|view| match &reviewed_by {
                    Some(who) => view.reviewed_by.as_deref() == Some(who.as_str()),
                    None => true,
                })
                .filter(|view| match cutoff {
                    Some(cut) => view.updated_at <= cut,
                    None => true,
                })
                .collect();
            if !yes {
                for view in &chosen {
                    println!(
                        "{}  reviewed by {}  {}",
                        view.id,
                        view.reviewed_by.as_deref().unwrap_or("-"),
                        view.title
                    );
                }
                println!(
                    "{} card(s) would be accepted; re-run with --yes",
                    chosen.len()
                );
                return Ok(());
            }
            let mut accepted = 0;
            for view in chosen {
                let command = Command::verify(view.version);
                backend.apply(&Actor::Human, &view.id, &command, &event_id)?;
                accepted += 1;
            }
            println!("accepted {accepted} card(s)");
        }

        Cmd::ForceRelease { id, reason } => {
            let expected = expected_version(&mut *backend, &id, None)?;
            let outcome = backend.apply(
                &Actor::Human,
                &id,
                &Command::force_release(&reason, expected),
                &event_id,
            )?;
            emit(json, &outcome, || render::outcome(&outcome, now))?;
        }

        Cmd::Take {
            agent,
            lease,
            reclaim,
            reason,
        } => {
            if reason.is_some() && reclaim.is_none() {
                return Err(CliError::Invalid(
                    "--reason only means something with --reclaim: it is the text recorded for each claim cleared"
                        .to_owned(),
                ));
            }
            // `--reclaim` is the act a file board needs, because no clock
            // expires a claim there. It sweeps and claims nothing, so the two
            // halves stay separable: an agent takes work, and a referee clears
            // what an agent that died left behind.
            if let Some(age) = &reclaim {
                if agent.is_some() {
                    return Err(CliError::Invalid(
                        "--reclaim sweeps stale claims and claims nothing; run `tt take --as <agent>` to take work after it".to_owned(),
                    ));
                }
                let before = util::since(age, now).map_err(|_| {
                    CliError::Invalid(format!(
                        "--reclaim {age}: expected an age like 30m, 12h, 7d or 2026-12-01"
                    ))
                })?;
                let why = reason.unwrap_or_else(|| format!("reclaim: claim older than {age}"));
                let cleared = backend.reclaim_stale(before, &why)?;
                if json {
                    println!(
                        "{}",
                        json!({
                            "before": crate::protocol::format_stamp(before),
                            "reason": why,
                            "reclaimed": cleared,
                        })
                    );
                } else if cleared.is_empty() {
                    println!("no claim older than {age}");
                } else {
                    for card in &cleared {
                        println!(
                            "{} reclaimed (claimed {} ago): {why}",
                            card.id,
                            util::age(card.claimed_at, now)
                        );
                    }
                }
                return Ok(());
            }
            let agent = agent.ok_or_else(|| {
                CliError::Invalid(
                    "take needs --as <agent>; `tt take --reclaim <age>` clears stale claims and claims nothing"
                        .to_owned(),
                )
            })?;
            let actor = util::actor(&agent)?;
            // A file board has no leases, so there is nothing to reclaim; the
            // cards it can take are the ones that are `idle` right now.
            let settled = if backend.is_file_board() {
                Vec::new()
            } else {
                backend.settle()?
            };
            let mut candidates: Vec<_> = backend
                .all()?
                .into_iter()
                .filter(|card| card.state == "idle")
                .collect();
            // Longest untouched first: the fair thing to pick up.
            candidates.reverse();

            let mut claimed = None;
            for card in candidates {
                match backend.apply(
                    &actor,
                    &card.id,
                    &Command::claim(lease, card.version),
                    &event_id,
                ) {
                    Ok(outcome) => {
                        claimed = Some(outcome);
                        break;
                    }
                    Err(CliError::Conflict { .. }) => continue,
                    Err(err) => return Err(err),
                }
            }

            match claimed {
                Some(outcome) => emit(json, &outcome, || render::outcome(&outcome, now))?,
                None => {
                    if json {
                        println!("null");
                    } else {
                        println!(
                            "nothing to claim ({} lapsed lease(s) reclaimed)",
                            settled.len()
                        );
                    }
                }
            }
        }

        Cmd::Settle => {
            let settled = backend.settle()?;
            let wire: Vec<crate::protocol::EventWire> = settled
                .iter()
                .map(crate::protocol::EventWire::from)
                .collect();
            emit(json, &wire, || render::settled(&settled, now))?;
        }

        Cmd::Show { id, events } => {
            let card = backend
                .get(&id)?
                .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
            // One extra row tells us whether the history was cut short, so the
            // output can say so instead of quietly showing the last ten forever.
            let mut history = backend.events(Some(&id), None, None, events.saturating_add(1))?;
            let truncated = history.len() > events as usize;
            history = with_created(&card, history)?;
            // The limit counts transitions; creation is only shown when the whole
            // story fits, because `show` is the recent end of the log.
            history.truncate(events as usize);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "card": card, "events": events_json(&history) })
                    )
                    .map_err(|e| CliError::Invalid(e.to_string()))?
                );
            } else {
                println!("{}", render::card(&card, now));
                println!();
                println!("{}", render::events(&history, now));
                if truncated {
                    println!("... older transitions: tt log {id}");
                }
            }
        }

        Cmd::List { state, owner } => {
            let mut views = backend.all()?;
            if let Some(state) = &state {
                CardState::parse(state)
                    .ok_or_else(|| CliError::Invalid(format!("unknown state '{state}'")))?;
                views.retain(|view| &view.state == state);
            }
            if let Some(owner) = &owner {
                views.retain(|view| view.owner.as_deref() == Some(owner.as_str()));
            }
            emit(json, &views, || render::list(&views, now))?;
        }

        Cmd::Status => {
            let board = backend.board()?;
            emit(json, &board, || render::board(&board, now))?;
        }

        Cmd::Events {
            card,
            actor,
            since,
            limit,
        } => {
            if backend.is_file_board() {
                return Err(CliError::Rejected(
                    "file mode keeps no event log: the card is the state and git is the history, so `tt log <id>` is the record here; --db or --server keeps one"
                        .to_owned(),
                ));
            }
            let since = since.map(|text| util::since(&text, now)).transpose()?;
            let events = backend.events(card.as_deref(), actor.as_deref(), since, limit)?;
            emit(json, &events_json(&events), || render::events(&events, now))?;
        }

        Cmd::Log { id } => {
            let card = backend
                .get(&id)?
                .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
            if let Some(lines) = backend.history(&id)? {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&lines)
                            .map_err(|e| CliError::Invalid(e.to_string()))?
                    );
                } else {
                    println!("{}", lines.join("\n"));
                }
            } else {
                // Zero is "every row": a log that ends without saying so is a lie.
                let events = with_created(&card, backend.events(Some(&id), None, None, 0)?)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&events_json(&events))
                            .map_err(|e| CliError::Invalid(e.to_string()))?
                    );
                } else {
                    println!("{}", render::history(&events, now));
                }
            }
        }

        Cmd::Token { cmd } => match cmd {
            TokenCmd::Add {
                agent,
                scope,
                project,
            } => {
                let scope = match scope {
                    ScopeChoice::Agent => Scope::Agent,
                    ScopeChoice::Human => Scope::Human,
                };
                let token = backend.add_token(&agent, scope, project.as_deref())?;
                if json {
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
                    let revoked = backend.revoke_tokens(TokenTarget::Handle(&handle))?;
                    if json {
                        println!("{}", json!({ "id": handle, "revoked": revoked }));
                    } else if revoked == 0 {
                        println!("token {handle} was already revoked");
                    } else {
                        println!("revoked token {handle}");
                    }
                }
                (None, Some(agent)) => {
                    let revoked = backend.revoke_tokens(TokenTarget::Agent(&agent))?;
                    if json {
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
                let rows = backend.tokens()?;
                emit(json, &rows, || render::tokens(&rows, now))?;
            }
        },

        Cmd::Doctor => {
            let all = backend.all()?;
            let file_board = backend.is_file_board();
            let mut counts: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            for card in &all {
                *counts.entry(card.state.clone()).or_default() += 1;
            }
            if json {
                println!(
                    "{}",
                    json!({
                        "target": backend.describe(),
                        // A file board has no database; printing the default
                        // path would suggest one was opened.
                        "db": if file_board { serde_json::Value::Null } else { json!(db.display().to_string()) },
                        "cards": all.len(),
                        "by_state": counts,
                    })
                );
            } else {
                println!("target: {}", backend.describe());
                if !file_board {
                    println!("db:     {}", db.display());
                }
                println!("cards:  {}", all.len());
                for (state, count) in counts {
                    println!("  {state}: {count}");
                }
            }
        }
    }

    Ok(())
}

fn expected_version(
    backend: &mut dyn Backend,
    id: &str,
    version: Option<u64>,
) -> Result<u64, CliError> {
    if let Some(version) = version {
        return Ok(version);
    }
    backend
        .get(id)?
        .map(|card| card.version)
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))
}

fn emit<T: Serialize>(
    json: bool,
    value: &T,
    human: impl FnOnce() -> String,
) -> Result<(), CliError> {
    if json {
        let text =
            serde_json::to_string_pretty(value).map_err(|e| CliError::Invalid(e.to_string()))?;
        println!("{text}");
    } else {
        println!("{}", human());
    }
    Ok(())
}
