mod common;

use common::{Fixture, ScriptedPrompter};
use dev::rex::Sessions;
use std::cell::RefCell;

/// A scripted stand-in for the Rex server: the session `dev` is running in,
/// the sessions that exist, and a record of which were killed.
struct FakeRex {
    current: Option<&'static str>,
    sessions: Vec<(&'static str, &'static str)>,
    killed: RefCell<Vec<String>>,
}

impl FakeRex {
    fn none() -> Self {
        Self::new(None, &[])
    }

    fn new(current: Option<&'static str>, sessions: &[(&'static str, &'static str)]) -> Self {
        Self {
            current,
            sessions: sessions.to_vec(),
            killed: RefCell::new(Vec::new()),
        }
    }
}

impl Sessions for FakeRex {
    fn current_label(&self) -> anyhow::Result<Option<String>> {
        Ok(self.current.map(str::to_string))
    }

    fn find(&self, label: &str) -> anyhow::Result<Option<String>> {
        Ok(self
            .sessions
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, id)| id.to_string()))
    }

    fn kill(&self, session_id: &str) -> anyhow::Result<()> {
        self.killed.borrow_mut().push(session_id.to_string());
        Ok(())
    }
}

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

    dev::commands::done::run_with_editor(&repo, &prompter, "true", &FakeRex::none())
        .expect("done should succeed");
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
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No"]);

    dev::commands::done::run_with_editor(&repo, &prompter, "true", &FakeRex::none())
        .expect("done should succeed");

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
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No"]);

    dev::commands::done::run_with_editor(&repo, &prompter, "true", &FakeRex::none())
        .expect("done should succeed");
    assert!(!a.exists());
    assert!(!branch_exists(&fx, "feature-a"));
}

#[test]
fn refuses_from_a_feature_worktree() {
    let fx = Fixture::new();
    let a = fx.add_feature_worktree("feature-a");
    let repo = dev::git::Repo::discover_from(&a).unwrap();
    let prompter = ScriptedPrompter::new(None, &[]);

    assert!(
        dev::commands::done::run_with_editor(&repo, &prompter, "true", &FakeRex::none()).is_err()
    );
}

/// A feature with one commit, pushed, ready for `done`.
fn feature_a(fx: &Fixture) -> std::path::PathBuf {
    let a = fx.add_feature_worktree("feature-a");
    std::fs::write(a.join("a.txt"), "a\n").unwrap();
    fx.git_in(&a, &["add", "a.txt"]);
    fx.git_in(&a, &["commit", "-m", "feat(cli): add a"]);
    a
}

#[test]
fn offers_to_close_the_rex_session_last_and_closes_it_on_yes() {
    let fx = Fixture::new();
    feature_a(&fx);
    let rex = FakeRex::new(Some("main-session"), &[("feature-a", "session:7")]);
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No", "Yes"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &rex).unwrap();

    assert_eq!(*rex.killed.borrow(), ["session:7"]);
    let seen = prompter.seen.borrow();
    let labels: Vec<&str> = seen.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Feature to finish",
            "Run `dev bump` now?",
            "Close Rex session `feature-a`?"
        ]
    );
    // Yes is the default (first) choice.
    assert_eq!(seen[2].1, ["Yes", "No"]);
}

#[test]
fn keeps_the_rex_session_on_no() {
    let fx = Fixture::new();
    feature_a(&fx);
    let rex = FakeRex::new(Some("main-session"), &[("feature-a", "session:7")]);
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No", "No"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &rex).unwrap();

    assert!(rex.killed.borrow().is_empty());
}

#[test]
fn no_rex_prompt_when_the_feature_has_no_session() {
    let fx = Fixture::new();
    feature_a(&fx);
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &FakeRex::none()).unwrap();

    assert_eq!(prompter.seen.borrow().len(), 2);
}

#[test]
fn refuses_from_the_features_own_rex_session_before_changing_anything() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    let rex = FakeRex::new(Some("feature-a"), &[("feature-a", "session:7")]);
    let prompter = ScriptedPrompter::new(None, &["feature-a"]);

    let err = dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &rex)
        .expect_err("should refuse");

    assert!(err.to_string().contains("feature-a"), "{err}");
    assert!(a.exists(), "nothing should have been removed");
    assert!(rex.killed.borrow().is_empty());
}
