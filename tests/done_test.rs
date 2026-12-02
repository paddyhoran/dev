mod common;

use common::{Fixture, ScriptedPrompter};

fn branch_exists(fx: &Fixture, name: &str) -> bool {
    std::process::Command::new("git")
        .args([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ])
        .current_dir(&fx.work)
        .status()
        .unwrap()
        .success()
}

#[test]
fn no_features_is_a_clean_noop() {
    let fx = Fixture::new();
    let repo = fx.repo();
    let prompter = ScriptedPrompter::new(None, &[]);

    dev::commands::done::run_with_editor(&repo, &prompter, "true").expect("done should succeed");
}

#[test]
fn merges_everything_then_removes_worktree_and_branches() {
    let fx = Fixture::new();

    let a = fx.add_feature_worktree("feature-a");
    for (file, msg) in [
        ("a1.txt", "feat(cli): add a1"),
        ("a2.txt", "feat(cli): add a2"),
    ] {
        std::fs::write(a.join(file), "x\n").unwrap();
        fx.git_in(&a, &["add", file]);
        fx.git_in(&a, &["commit", "-m", msg]);
    }
    fx.git_in(&a, &["push", "origin", "feature-a:feature-a"]);

    let repo = fx.repo();
    let prompter = ScriptedPrompter::new(None, &["feature-a"]);

    dev::commands::done::run_with_editor(&repo, &prompter, "true").expect("done should succeed");

    assert!(!a.exists(), "worktree should be removed");
    assert!(
        !branch_exists(&fx, "feature-a"),
        "local branch should be gone"
    );
    let remote = std::process::Command::new("git")
        .args(["ls-remote", "--heads", "origin", "feature-a"])
        .current_dir(&fx.work)
        .output()
        .unwrap();
    assert!(remote.stdout.is_empty(), "remote branch should be gone");

    let log = std::process::Command::new("git")
        .args(["log", "origin/main", "--format=%s"])
        .current_dir(&fx.work)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&log.stdout);
    assert!(log.contains("feat(cli): add a1") && log.contains("feat(cli): add a2"));
}

#[test]
fn unpushed_feature_branch_is_removed_without_remote_error() {
    let fx = Fixture::new();
    let a = fx.add_feature_worktree("feature-a");
    std::fs::write(a.join("a.txt"), "a\n").unwrap();
    fx.git_in(&a, &["add", "a.txt"]);
    fx.git_in(&a, &["commit", "-m", "feat(cli): add a"]);

    let repo = fx.repo();
    let prompter = ScriptedPrompter::new(None, &["feature-a"]);

    dev::commands::done::run_with_editor(&repo, &prompter, "true").expect("done should succeed");
    assert!(!a.exists());
    assert!(!branch_exists(&fx, "feature-a"));
}

#[test]
fn refuses_from_a_feature_worktree() {
    let fx = Fixture::new();
    let a = fx.add_feature_worktree("feature-a");
    let repo = dev::git::Repo::discover_from(&a).unwrap();
    let prompter = ScriptedPrompter::new(None, &[]);

    assert!(dev::commands::done::run_with_editor(&repo, &prompter, "true").is_err());
}
