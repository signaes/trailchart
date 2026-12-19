//! `tt why` and `tt explain`: the read side of the Card trailer, over real git.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const CARD: &str = "+++
id = \"demo-0001\"
title = \"Explain rounding\"
state = \"idle\"
created = \"2026-12-10T11:00:00Z\"
+++

Prose the reader never sees.

## Decisions

1. round half up - because the invoice rounds that way

## Review - other

read it

## Done evidence

check.sh 0
";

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

fn commit(dir: &Path, message: &str) -> String {
    let file = dir.join("MSG");
    std::fs::write(&file, message).unwrap();
    let out = git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-F",
            file.to_str().unwrap(),
        ],
    );
    assert!(
        out.status.success(),
        "commit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sha = git(dir, &["rev-parse", "HEAD"]);
    String::from_utf8_lossy(&sha.stdout).trim().to_owned()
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

/// A repository with one card and four commits: the second names the card,
/// the third has no trailer, the fourth names a card that does not exist.
fn fixture(label: &str) -> (PathBuf, String, String) {
    let root = temp_dir(label);
    assert!(git(&root, &["init", "-q"]).status.success());
    std::fs::create_dir_all(root.join("trailchart/demo/cards")).unwrap();
    std::fs::write(
        root.join("trailchart/demo/board.toml"),
        "version = 1\nslug = \"demo\"\ntitle = \"Demo\"\n",
    )
    .unwrap();
    std::fs::write(root.join("trailchart/demo/cards/demo-0001.md"), CARD).unwrap();
    let src = root.join("src/lib.rs");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    std::fs::write(&src, "fn a() {}\n").unwrap();
    assert!(git(&root, &["add", "-A"]).status.success());
    commit(&root, "first\n");

    std::fs::write(&src, "fn a() {}\nfn b() {}\n").unwrap();
    assert!(git(&root, &["add", "-A"]).status.success());
    let linking = commit(&root, "feat: b\n\nWhy b exists.\n\nCard: demo-0001\n");

    std::fs::write(&src, "fn a() {}\nfn b() {}\nfn c() {}\n").unwrap();
    assert!(git(&root, &["add", "-A"]).status.success());
    commit(&root, "chore: c without a trailer\n");

    std::fs::write(&src, "fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\n").unwrap();
    assert!(git(&root, &["add", "-A"]).status.success());
    commit(&root, "fix: d names a ghost\n\nCard: demo-9999\n");

    let head = git(&root, &["rev-parse", "HEAD"]);
    let head = String::from_utf8_lossy(&head.stdout).trim().to_owned();
    (root, linking, head)
}

#[test]
fn why_and_explain_print_the_card_and_only_its_why_sections() {
    let (root, linking, _) = fixture("why-sections");
    for args in [
        vec!["why", "src/lib.rs:2"],
        vec!["explain", linking.as_str()],
    ] {
        let out = tt(&root, &args);
        assert!(out.status.success(), "{:?}: {}", args, stderr(&out));
        let said = stdout(&out);
        assert!(said.contains("demo-0001  (idle)"), "{said}");
        assert!(said.contains("Explain rounding"), "{said}");
        assert!(said.contains("## Decisions"), "{said}");
        assert!(
            said.contains("round half up - because the invoice rounds that way"),
            "{said}"
        );
        assert!(said.contains("## Done evidence"), "{said}");
        assert!(said.contains("check.sh 0"), "{said}");
        assert!(!said.contains("Review"), "a review is not why: {said}");
        assert!(!said.contains("Prose the reader never sees"), "{said}");
    }
}

#[test]
fn a_line_without_a_trailer_says_so_and_exits_zero() {
    let (root, _, _) = fixture("why-untrailered");
    let out = tt(&root, &["why", "src/lib.rs:3"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with("no Card: trailer on "),
        "{}",
        stdout(&out)
    );
    // A bare path blames the first line, which belongs to the first commit.
    let bare = tt(&root, &["why", "src/lib.rs"]);
    assert!(bare.status.success(), "{}", stderr(&bare));
    assert!(stdout(&bare).starts_with("no Card: trailer on "));
}

#[test]
fn a_missing_card_file_a_bad_rev_and_a_missing_path_all_exit_three() {
    let (root, _, _) = fixture("why-missing");
    let ghost = tt(&root, &["explain", "HEAD"]);
    assert_eq!(ghost.status.code(), Some(3));
    let said = stderr(&ghost);
    assert!(said.contains("demo-9999"), "{said}");
    assert!(said.contains("names no card file"), "{said}");

    let bad_rev = tt(&root, &["explain", "deadbeef"]);
    assert_eq!(bad_rev.status.code(), Some(3));
    assert!(
        stderr(&bad_rev).contains("no commit 'deadbeef'"),
        "{}",
        stderr(&bad_rev)
    );

    let no_path = tt(&root, &["why", "src/nope.rs:1"]);
    assert_eq!(no_path.status.code(), Some(3), "{}", stderr(&no_path));
}

#[test]
fn why_works_outside_a_board_when_the_card_is_somewhere_else() {
    let (root, _, _) = fixture("why-other");
    // A second checkout of the same history with no trailchart/ directory:
    // the trailer names a card, and this tree has no card file for it.
    let other = temp_dir("why-other-copy");
    assert!(git(&other, &["init", "-q"]).status.success());
    let src = other.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("lib.rs"), "fn a() {}\n").unwrap();
    assert!(git(&other, &["add", "-A"]).status.success());
    let first = commit(&other, "first\n");
    std::fs::write(src.join("lib.rs"), "fn a() {}\nfn b() {}\n").unwrap();
    assert!(git(&other, &["add", "-A"]).status.success());
    let linking = commit(&other, "feat: b\n\nCard: demo-0001\n");
    let out = tt(&other, &["explain", linking.as_str()]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    assert!(stderr(&out).contains("demo-0001"), "{}", stderr(&out));
    let plain = tt(&other, &["explain", first.as_str()]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    assert!(stdout(&plain).contains("no Card: trailer"));
    let _ = root;
}
