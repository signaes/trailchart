//! `tt hooks install|status|uninstall`: the repository's commit-msg hook.
//!
//! The shim is tracked in the repository (`.githooks/commit-msg`) and delegates
//! to `tt hook commit-msg`, so the rules live in Rust and the shim holds no
//! logic to go stale. Installation is git's `core.hooksPath`, which is a single
//! key: another hook manager already holding it is a conflict, never something
//! to overwrite.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::json;

use crate::cli::args::HooksCmd;
use crate::cli::error::CliError;

/// The tracked directory, relative to the work tree root.
pub(crate) const SHIM_DIR: &str = ".githooks";
/// The shim itself, relative to the work tree root.
pub(crate) const SHIM: &str = ".githooks/commit-msg";

/// The shim runs `tt` from PATH, then from ~/.local/bin (a GUI editor often
/// has a minimal PATH), and never blocks a commit when neither resolves.
const SHIM_BODY: &str = "#!/bin/sh
# Installed by `tt hooks install`: validates this commit's message against the
# board. The rules live in `tt hook commit-msg`; nothing here is policy.
if command -v tt >/dev/null 2>&1; then exec tt hook commit-msg \"$1\"; fi
if [ -x \"$HOME/.local/bin/tt\" ]; then exec \"$HOME/.local/bin/tt\" hook commit-msg \"$1\"; fi
echo \"tt hooks: tt not found on PATH or in ~/.local/bin; this commit was not checked\" >&2
exit 0
";

/// What the hook looks like in a repository right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HookState {
    /// The shim exists and `core.hooksPath` points at it.
    Installed,
    /// No hook, and nothing in the way.
    NotInstalled,
    /// Something else owns the commit hook; the string names it.
    Conflict(String),
    /// The directory is not inside a git repository.
    NotAGitRepository,
}

/// What `install` did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Install {
    /// The shim was written and configured.
    Installed,
    /// It was already in place.
    Already,
    /// Something else owns the commit hook; the string names it.
    Conflict(String),
    /// The directory is not inside a git repository.
    NotAGitRepository,
}

impl HookState {
    /// One line for a person; `tt doctor` and `tt init` print the same words.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Installed => format!("installed ({SHIM})"),
            Self::NotInstalled => "not installed".to_owned(),
            Self::Conflict(where_) => format!("conflict: {where_}"),
            Self::NotAGitRepository => "not a git repository".to_owned(),
        }
    }

    /// The same state as one word for `--json` consumers.
    pub(crate) fn word(&self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::NotInstalled => "not installed",
            Self::Conflict(_) => "conflict",
            Self::NotAGitRepository => "not a git repository",
        }
    }
}

/// What git says about the repository, read once.
struct Facts {
    toplevel: PathBuf,
    hooks_path: Option<String>,
    shim: bool,
    foreign_hook: Option<PathBuf>,
}

/// The hook's state in `cwd`, without changing anything.
pub(crate) fn inspect(cwd: &Path) -> Result<HookState, CliError> {
    let Some(facts) = facts(cwd)? else {
        return Ok(HookState::NotAGitRepository);
    };
    Ok(state(&facts))
}

/// Write the shim and point `core.hooksPath` at it, or say why not.
pub(crate) fn install(cwd: &Path) -> Result<Install, CliError> {
    let Some(facts) = facts(cwd)? else {
        return Ok(Install::NotAGitRepository);
    };
    match state(&facts) {
        HookState::Installed => Ok(Install::Already),
        HookState::Conflict(where_) => Ok(Install::Conflict(where_)),
        HookState::NotInstalled => configure(&facts),
        HookState::NotAGitRepository => Ok(Install::NotAGitRepository),
    }
}

/// Remove only what tt installed: another manager's `core.hooksPath` is left
/// alone and named.
fn uninstall(cwd: &Path) -> Result<(&'static str, String), CliError> {
    let Some(facts) = facts(cwd)? else {
        return Err(CliError::Rejected(
            "not inside a git repository: there is no hook to uninstall".to_owned(),
        ));
    };
    match facts.hooks_path.as_deref() {
        Some(SHIM_DIR) => {
            let out = git(&facts.toplevel, &["config", "--unset", "core.hooksPath"])?;
            if !out.status.success() {
                let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                return Err(CliError::Db(format!(
                    "git config --unset core.hooksPath failed: {said}"
                )));
            }
            remove_shim(&facts.toplevel);
            Ok((
                "uninstalled",
                format!("uninstalled ({SHIM} removed, core.hooksPath cleared)"),
            ))
        }
        Some(other) => Err(CliError::Rejected(format!(
            "core.hooksPath is '{other}', not {SHIM_DIR}: tt did not install that hook and will not remove it"
        ))),
        None => Ok((
            "nothing installed",
            "nothing installed: core.hooksPath is unset".to_owned(),
        )),
    }
}

/// Run one hooks verb.
pub(super) fn run(cmd: &HooksCmd, as_json: bool) -> Result<(), CliError> {
    let cwd = Path::new(".");
    match cmd {
        HooksCmd::Install => install_verb(cwd, as_json),
        HooksCmd::Status => {
            let state = inspect(cwd)?;
            emit(as_json, state.word(), &state.describe());
            Ok(())
        }
        HooksCmd::Uninstall => {
            let (word, text) = uninstall(cwd)?;
            emit(as_json, word, &text);
            Ok(())
        }
    }
}

fn install_verb(cwd: &Path, as_json: bool) -> Result<(), CliError> {
    match install(cwd)? {
        Install::Installed => {
            emit(as_json, "installed", &format!("installed ({SHIM})"));
            Ok(())
        }
        Install::Already => {
            emit(as_json, "already", &format!("already installed ({SHIM})"));
            Ok(())
        }
        Install::NotAGitRepository => {
            emit(
                as_json,
                "not a git repository",
                "not a git repository: write trailchart/<project>/ first, or run this inside the repository",
            );
            Ok(())
        }
        Install::Conflict(where_) => Err(CliError::Rejected(format!(
            "cannot install: {where_} already owns the commit hook; chain `tt hook commit-msg \"$1\"` into it by hand, or clear it first"
        ))),
    }
}

/// Write the shim, then point `core.hooksPath` at it when that is not already
/// the case.
fn configure(facts: &Facts) -> Result<Install, CliError> {
    write_shim(&facts.toplevel)?;
    let configured = facts.hooks_path.as_deref() == Some(SHIM_DIR);
    if configured {
        return Ok(Install::Installed);
    }
    let out = git(&facts.toplevel, &["config", "core.hooksPath", SHIM_DIR])?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(CliError::Db(format!(
            "git config core.hooksPath {SHIM_DIR} failed: {said}"
        )));
    }
    Ok(Install::Installed)
}

fn facts(cwd: &Path) -> Result<Option<Facts>, CliError> {
    let Some(toplevel) = toplevel(cwd)? else {
        return Ok(None);
    };
    let hooks_path = git_line(cwd, &["config", "--get", "core.hooksPath"])?;
    let foreign_hook = git_line(cwd, &["rev-parse", "--git-path", "hooks/commit-msg"])?
        .map(|line| {
            let path = PathBuf::from(&line);
            if path.is_absolute() {
                path
            } else {
                toplevel.join(path)
            }
        })
        .filter(|path| path.is_file());
    let shim = toplevel.join(SHIM).is_file();
    Ok(Some(Facts {
        toplevel,
        hooks_path,
        shim,
        foreign_hook,
    }))
}

/// The state `facts` add up to. `NotAGitRepository` is decided before the facts
/// exist and is never produced here.
fn state(facts: &Facts) -> HookState {
    match facts.hooks_path.as_deref() {
        Some(SHIM_DIR) if facts.shim => HookState::Installed,
        Some(SHIM_DIR) => HookState::NotInstalled,
        Some(other) => HookState::Conflict(format!("core.hooksPath is '{other}'")),
        None => facts
            .foreign_hook
            .as_ref()
            .map_or(HookState::NotInstalled, |path| {
                HookState::Conflict(path.display().to_string())
            }),
    }
}

/// The work tree root, or `None` when the directory is not inside a repository
/// (a bare repository has none, and owns no working tree to hook).
fn toplevel(cwd: &Path) -> Result<Option<PathBuf>, CliError> {
    let out = git(cwd, &["rev-parse", "--show-toplevel"])?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((!text.is_empty()).then(|| PathBuf::from(text)))
}

/// One line of git output; `None` when git answered nothing.
fn git_line(cwd: &Path, args: &[&str]) -> Result<Option<String>, CliError> {
    let out = git(cwd, args)?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((!text.is_empty()).then_some(text))
}

fn git(cwd: &Path, args: &[&str]) -> Result<Output, CliError> {
    Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .output()
        .map_err(|err| CliError::Invalid(format!("cannot run git in {}: {err}", cwd.display())))
}

fn write_shim(toplevel: &Path) -> Result<(), CliError> {
    let dir = toplevel.join(SHIM_DIR);
    std::fs::create_dir_all(&dir)
        .map_err(|err| CliError::Db(format!("cannot create {}: {err}", dir.display())))?;
    let path = toplevel.join(SHIM);
    std::fs::write(&path, SHIM_BODY)
        .map_err(|err| CliError::Db(format!("cannot write {}: {err}", path.display())))?;
    executable(&path)
        .map_err(|err| CliError::Db(format!("cannot make {} executable: {err}", path.display())))
}

fn remove_shim(toplevel: &Path) {
    let path = toplevel.join(SHIM);
    // Best effort: the config is the part that selects the hook, and a stale
    // file left in a directory git no longer looks at cannot run.
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(toplevel.join(SHIM_DIR));
}

#[cfg(unix)]
fn executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

fn emit(as_json: bool, word: &str, text: &str) {
    if as_json {
        println!("{}", json!({ "hooks": word }));
    } else {
        println!("{text}");
    }
}
