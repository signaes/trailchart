//! The commit-msg hook: `tt hook commit-msg`, `tt hooks *`, and their two
//! callers, `tt init` and `tt doctor`. Real git in real temp directories,
//! because `core.hooksPath` and `rev-parse` are the behaviour under test.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "trailchart-{label}-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("home")).unwrap();
    root
}

fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git must run")
}

fn init_repo(root: &Path) {
    assert!(git(root, &["init", "-q"]).status.success());
}

fn tt(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tt"))
        .current_dir(root)
        .args(args)
        .env("HOME", root.join("home"))
        .env_remove("XDG_DATA_HOME")
        .env_remove("TT_DB")
        .env_remove("TT_SERVER")
        .env_remove("TT_TOKEN")
        .env_remove("TT_PROJECT")
        .env_remove("TT_SOURCE")
        .env_remove("TT_AGENT")
        .output()
        .expect("tt must run")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A repository with a board and one card, `demo-0001`.
fn board_repo(label: &str) -> PathBuf {
    let root = temp_dir(label);
    init_repo(&root);
    let created = tt(&root, &["--project", "demo", "new", "--title", "first"]);
    assert!(created.status.success(), "{}", stderr(&created));
    root
}

fn message_file(root: &Path, text: &str) -> PathBuf {
    let path = root.join("COMMIT_EDITMSG");
    std::fs::write(&path, text).unwrap();
    path
}

fn commit_msg(root: &Path, text: &str) -> Output {
    let file = message_file(root, text);
    tt(root, &["hook", "commit-msg", file.to_str().unwrap()])
}

#[test]
fn hook_requires_a_card_trailer_naming_a_real_card() {
    let root = board_repo("hook-trailer");
    let good = commit_msg(&root, "subject\n\nbody\n\nCard: demo-0001\n");
    assert!(good.status.success(), "{}", stderr(&good));

    let none = commit_msg(
        &root,
        "subject\n\nCard: none\nWhy-not: a typo in a README\n",
    );
    assert!(none.status.success(), "{}", stderr(&none));

    let missing = commit_msg(&root, "subject\n\nbody with no trailer\n\nsome paragraph\n");
    assert_eq!(missing.status.code(), Some(4));
    assert!(
        stderr(&missing).contains("no `Card:` trailer"),
        "{}",
        stderr(&missing)
    );

    let unknown = commit_msg(&root, "subject\n\nCard: demo-0404\nCard: demo-0405\n");
    assert_eq!(unknown.status.code(), Some(4));
    let said = stderr(&unknown);
    assert!(
        said.contains("demo-0404") && said.contains("demo-0405"),
        "{said}"
    );

    let bare_none = commit_msg(&root, "subject\n\nCard: none\n");
    assert_eq!(bare_none.status.code(), Some(4));
    assert!(
        stderr(&bare_none).contains("Why-not"),
        "{}",
        stderr(&bare_none)
    );

    // A Card trailer in an earlier paragraph is prose, not a trailer.
    let early = commit_msg(&root, "subject\n\nCard: demo-0001\n\nbody paragraph\n");
    assert_eq!(early.status.code(), Some(4), "{}", stderr(&early));
}

#[test]
fn hook_is_silent_outside_a_board() {
    let root = temp_dir("hook-noboard");
    let out = commit_msg(&root, "subject\n\nno trailer anywhere\n");
    assert!(
        out.status.success(),
        "an unrelated repository must not be blocked: {}",
        stderr(&out)
    );
}

#[test]
fn hooks_install_status_uninstall_round_trip() {
    let root = temp_dir("hooks-roundtrip");
    init_repo(&root);

    let status = tt(&root, &["hooks", "status"]);
    assert_eq!(stdout(&status).trim(), "not installed");

    let install = tt(&root, &["hooks", "install"]);
    assert!(install.status.success(), "{}", stderr(&install));
    assert_eq!(stdout(&install).trim(), "installed (.githooks/commit-msg)");
    let shim = root.join(".githooks/commit-msg");
    assert!(shim.is_file(), "the shim is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&shim).unwrap().permissions().mode();
        assert!(mode & 0o111 != 0, "the shim is executable: {mode:o}");
    }
    let configured = git(&root, &["config", "--get", "core.hooksPath"]);
    assert_eq!(
        String::from_utf8_lossy(&configured.stdout).trim(),
        ".githooks"
    );

    let again = tt(&root, &["hooks", "install"]);
    assert!(again.status.success());
    assert_eq!(
        stdout(&again).trim(),
        "already installed (.githooks/commit-msg)"
    );
    let status = tt(&root, &["hooks", "status"]);
    assert_eq!(stdout(&status).trim(), "installed (.githooks/commit-msg)");

    let removed = tt(&root, &["hooks", "uninstall"]);
    assert!(removed.status.success(), "{}", stderr(&removed));
    assert!(!shim.exists(), "the shim is removed");
    assert!(
        !git(&root, &["config", "--get", "core.hooksPath"])
            .status
            .success()
    );
    let status = tt(&root, &["hooks", "status"]);
    assert_eq!(stdout(&status).trim(), "not installed");
    let again = tt(&root, &["hooks", "uninstall"]);
    assert!(again.status.success());
    assert!(stdout(&again).contains("nothing installed"));
}

#[test]
fn hooks_outside_a_repository_say_so() {
    let root = temp_dir("hooks-nogit");
    let status = tt(&root, &["hooks", "status"]);
    assert!(status.status.success());
    assert_eq!(stdout(&status).trim(), "not a git repository");
    let install = tt(&root, &["hooks", "install"]);
    assert!(stdout(&install).contains("not a git repository"));
    assert!(!root.join(".githooks").exists());
    let uninstall = tt(&root, &["hooks", "uninstall"]);
    assert_eq!(uninstall.status.code(), Some(4));
}

#[test]
fn install_refuses_when_another_manager_owns_the_commit_hook() {
    let root = temp_dir("hooks-conflict");
    init_repo(&root);
    assert!(
        git(&root, &["config", "core.hooksPath", ".husky"])
            .status
            .success()
    );

    let status = tt(&root, &["hooks", "status"]);
    assert_eq!(
        stdout(&status).trim(),
        "conflict: core.hooksPath is '.husky'"
    );
    let install = tt(&root, &["hooks", "install"]);
    assert_eq!(install.status.code(), Some(4));
    assert!(stderr(&install).contains(".husky"), "{}", stderr(&install));
    assert!(
        !root.join(".githooks").exists(),
        "nothing is written on a conflict"
    );

    let uninstall = tt(&root, &["hooks", "uninstall"]);
    assert_eq!(uninstall.status.code(), Some(4));
    assert!(stderr(&uninstall).contains(".husky"));

    // A foreign `.git/hooks/commit-msg` beside an unset core.hooksPath is the
    // same refusal, and names the file.
    let other = temp_dir("hooks-foreign-file");
    init_repo(&other);
    let foreign = other.join(".git/hooks/commit-msg");
    std::fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    std::fs::write(&foreign, "#!/bin/sh\necho someone else\n").unwrap();
    let status = tt(&other, &["hooks", "status"]);
    assert!(
        stdout(&status).contains("conflict:") && stdout(&status).contains("commit-msg"),
        "{}",
        stdout(&status)
    );
    let install = tt(&other, &["hooks", "install"]);
    assert_eq!(install.status.code(), Some(4));
    assert!(!other.join(".githooks").exists());
}

#[test]
fn init_installs_the_hook_only_in_a_git_work_tree() {
    let repo = temp_dir("init-git");
    init_repo(&repo);
    let out = tt(&repo, &["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(repo.join("trailchart/main/board.toml").is_file());
    assert!(repo.join(".githooks/commit-msg").is_file());
    assert!(
        stdout(&out).contains("hooks:  installed (.githooks/commit-msg)"),
        "{}",
        stdout(&out)
    );

    let skipped = temp_dir("init-no-hooks");
    init_repo(&skipped);
    let out = tt(&skipped, &["init", "--no-hooks"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!skipped.join(".githooks").exists());
    assert!(!stdout(&out).contains("hooks:"), "{}", stdout(&out));
    assert!(
        !git(&skipped, &["config", "--get", "core.hooksPath"])
            .status
            .success()
    );

    let plain = temp_dir("init-nogit");
    let out = tt(&plain, &["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out).trim(),
        "board at trailchart/main/ (board.toml + cards/)",
        "a non-git directory's output is unchanged"
    );

    let conflicted = temp_dir("init-conflict");
    init_repo(&conflicted);
    assert!(
        git(&conflicted, &["config", "core.hooksPath", ".husky"])
            .status
            .success()
    );
    let out = tt(&conflicted, &["init"]);
    assert!(
        out.status.success(),
        "the board is created either way: {}",
        stderr(&out)
    );
    assert!(conflicted.join("trailchart/main/board.toml").is_file());
    assert!(
        stderr(&out).contains("hooks:  conflict:"),
        "{}",
        stderr(&out)
    );
    assert!(stderr(&out).contains(".husky"), "{}", stderr(&out));
}

#[test]
fn doctor_prints_the_hook_state_on_a_file_board() {
    let root = board_repo("doctor-hooks");
    let before = tt(&root, &["doctor"]);
    assert!(before.status.success(), "{}", stderr(&before));
    assert!(
        stdout(&before).contains("hooks:  not installed"),
        "{}",
        stdout(&before)
    );
    assert!(tt(&root, &["hooks", "install"]).status.success());
    let after = tt(&root, &["doctor"]);
    assert!(
        stdout(&after).contains("hooks:  installed (.githooks/commit-msg)"),
        "{}",
        stdout(&after)
    );
    let json = tt(&root, &["doctor", "--json"]);
    assert!(
        stdout(&json).contains("\"hooks\":\"installed\""),
        "{}",
        stdout(&json)
    );

    let nogit = temp_dir("doctor-nogit");
    assert!(tt(&nogit, &["init"]).status.success());
    let out = tt(&nogit, &["doctor"]);
    assert!(
        stdout(&out).contains("hooks:  not a git repository"),
        "{}",
        stdout(&out)
    );
}
