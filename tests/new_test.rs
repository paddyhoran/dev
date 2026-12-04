mod common;

use common::{Fixture, stderr, stdout};
use std::process::Command;

#[test]
fn creates_branch_and_worktree() {
    let fx = Fixture::new();

    let output = fx.dev(&["new", "my-feature"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let expected = fx.work.parent().unwrap().join("my-feature");
    let printed = std::path::PathBuf::from(stdout(&output));
    assert_eq!(
        std::fs::canonicalize(&printed).unwrap(),
        std::fs::canonicalize(&expected).unwrap()
    );
    assert!(expected.join("README.md").exists());

    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(&expected)
        .output()
        .unwrap();
    assert_eq!(stdout(&branch), "my-feature");
}

#[test]
fn worktree_is_created_beside_the_main_checkout_not_inside_it() {
    let fx = Fixture::new();

    let output = fx.dev(&["new", "side-by-side"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let printed = std::fs::canonicalize(stdout(&output)).unwrap();
    let main = std::fs::canonicalize(&fx.work).unwrap();
    assert_eq!(printed.parent(), main.parent());
    assert!(!printed.starts_with(&main));
    assert!(!main.join(".worktrees").exists());
    // Nothing untracked appears in the main checkout.
    let status = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&fx.work)
        .output()
        .unwrap();
    assert_eq!(stdout(&status), "");
}

#[test]
fn slashes_in_the_branch_name_become_dashes_in_the_folder() {
    let fx = Fixture::new();

    let output = fx.dev(&["new", "feat/login"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let expected = fx.work.parent().unwrap().join("feat-login");
    assert_eq!(
        std::fs::canonicalize(stdout(&output)).unwrap(),
        std::fs::canonicalize(&expected).unwrap()
    );
    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(&expected)
        .output()
        .unwrap();
    assert_eq!(stdout(&branch), "feat/login");
}

#[test]
fn refuses_when_the_folder_already_exists() {
    let fx = Fixture::new();
    std::fs::create_dir(fx.work.parent().unwrap().join("taken")).unwrap();

    let output = fx.dev(&["new", "taken"]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("already exists"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn refuses_duplicate_branch_name() {
    let fx = Fixture::new();
    assert!(fx.dev(&["new", "dup"]).status.success());

    let output = fx.dev(&["new", "dup"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("already exists"));
}

#[test]
fn refuses_from_inside_a_feature_worktree() {
    let fx = Fixture::new();
    let first = fx.dev(&["new", "first"]);
    assert!(first.status.success());
    let feature_path = std::path::PathBuf::from(stdout(&first));

    let output = fx.dev_in(&feature_path, &["new", "second"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("main worktree"));
}
