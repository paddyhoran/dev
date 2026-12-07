mod common;

use common::{FakeIssueTracker, Fixture, ScriptedPrompter, TrackerCall};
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

    dev::commands::done::run_with_editor(
        &repo,
        &prompter,
        "true",
        &FakeRex::none(),
        &FakeIssueTracker::new(),
    )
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

    dev::commands::done::run_with_editor(
        &repo,
        &prompter,
        "true",
        &FakeRex::none(),
        &FakeIssueTracker::new(),
    )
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

    dev::commands::done::run_with_editor(
        &repo,
        &prompter,
        "true",
        &FakeRex::none(),
        &FakeIssueTracker::new(),
    )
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
        dev::commands::done::run_with_editor(
            &repo,
            &prompter,
            "true",
            &FakeRex::none(),
            &FakeIssueTracker::new()
        )
        .is_err()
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

    dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &rex,
        &FakeIssueTracker::new(),
    )
    .unwrap();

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

    dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &rex,
        &FakeIssueTracker::new(),
    )
    .unwrap();

    assert!(rex.killed.borrow().is_empty());
}

#[test]
fn no_rex_prompt_when_the_feature_has_no_session() {
    let fx = Fixture::new();
    feature_a(&fx);
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No"]);

    dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &FakeRex::none(),
        &FakeIssueTracker::new(),
    )
    .unwrap();

    assert_eq!(prompter.seen.borrow().len(), 2);
}

#[test]
fn refuses_from_the_features_own_rex_session_before_changing_anything() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    let rex = FakeRex::new(Some("feature-a"), &[("feature-a", "session:7")]);
    let prompter = ScriptedPrompter::new(None, &["feature-a"]);

    let err = dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &rex,
        &FakeIssueTracker::new(),
    )
    .expect_err("should refuse");

    assert!(err.to_string().contains("feature-a"), "{err}");
    assert!(a.exists(), "nothing should have been removed");
    assert!(rex.killed.borrow().is_empty());
}

const FOLLOW_UPS: &str = "# Follow Ups\n\n## Phase 1\n\n### Task 1: Export is slow\n\nCommit-Type: fix\nCommit-Scope: cli\n\nWhy it matters.\n";

/// `temp/` is gitignored in real projects, which is what lets `git worktree
/// remove` delete a worktree that still holds a follow-ups file.
fn ignore_temp(fx: &Fixture) {
    let exclude = fx.work.join(".git/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(exclude, "temp/\n").unwrap();
}

fn write_follow_ups(feature: &std::path::Path, text: &str) {
    std::fs::create_dir_all(feature.join("temp")).unwrap();
    std::fs::write(feature.join("temp/Follow Ups.md"), text).unwrap();
}

fn jira_config(fx: &Fixture) {
    fx.write_config(
        "[commit]\ntypes = [\"feat\", \"fix\"]\nscopes = [\"cli\"]\n\n[jira]\nproject = \"PROJ\"\n",
    );
}

#[test]
fn creates_tickets_from_the_features_follow_ups_file_before_landing() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    ignore_temp(&fx);
    write_follow_ups(&a, FOLLOW_UPS);
    jira_config(&fx);
    let tracker = FakeIssueTracker::new();
    // Feature, then (no open epics, so an epic summary is typed) the ticket, then bump.
    let prompter = ScriptedPrompter::new(None, &["feature-a", "Yes", "Create", "No"])
        .with_inputs(&["Follow ups"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &FakeRex::none(), &tracker)
        .unwrap();

    assert_eq!(tracker.created_tickets().len(), 1);
    assert_eq!(tracker.created_tickets()[0].summary, "Export is slow");
    assert!(!a.exists(), "the feature is still finished afterwards");
}

#[test]
fn does_not_touch_the_tracker_without_a_follow_ups_file() {
    let fx = Fixture::new();
    feature_a(&fx);
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &FakeRex::none(), &tracker)
        .unwrap();

    assert!(tracker.calls.borrow().is_empty(), "{:?}", tracker.calls);
}

#[test]
fn a_follow_ups_failure_stops_before_anything_is_landed_or_removed() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    write_follow_ups(&a, FOLLOW_UPS);
    jira_config(&fx);
    let tracker = FakeIssueTracker::new().failing_preflight("run `acli jira auth login`");
    let prompter = ScriptedPrompter::new(None, &["feature-a", "Yes"]);

    let err = dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &FakeRex::none(),
        &tracker,
    )
    .expect_err("should stop");

    assert!(
        format!("{err:#}").contains("acli jira auth login"),
        "{err:#}"
    );
    assert!(a.exists());
    assert!(branch_exists(&fx, "feature-a"));
    let log = std::process::Command::new("git")
        .args(["log", "main", "--format=%s"])
        .current_dir(&fx.work)
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&log.stdout).contains("add a"));
    assert!(matches!(tracker.calls.borrow()[0], TrackerCall::Preflight));
}

#[test]
fn a_follow_ups_file_in_the_wrong_format_stops_done_rather_than_being_skipped() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    // Tasks one heading level too high, as the add-to-follow-ups template writes them.
    write_follow_ups(
        &a,
        "# Follow Ups\n\n## Phase 1\n\n## Task 1: Broken\n\nCommit-Type: fix\nCommit-Scope: cli\n\nbody\n",
    );
    jira_config(&fx);
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["feature-a", "Yes"]);

    let err = dev::commands::done::run_with_editor(
        &fx.repo(),
        &prompter,
        "true",
        &FakeRex::none(),
        &tracker,
    )
    .expect_err("should stop");

    assert!(format!("{err:#}").contains("problem(s) found"), "{err:#}");
    assert!(a.exists());
    assert!(branch_exists(&fx, "feature-a"));
    assert!(tracker.calls.borrow().is_empty());
}

#[test]
fn declining_the_follow_ups_prompt_skips_the_tickets_and_carries_on() {
    let fx = Fixture::new();
    let a = feature_a(&fx);
    ignore_temp(&fx);
    write_follow_ups(&a, FOLLOW_UPS);
    jira_config(&fx);
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["feature-a", "No", "No"]);

    dev::commands::done::run_with_editor(&fx.repo(), &prompter, "true", &FakeRex::none(), &tracker)
        .unwrap();

    assert!(tracker.calls.borrow().is_empty());
    assert!(!a.exists(), "the feature is still finished");
    let seen = prompter.seen.borrow();
    assert!(seen[1].0.starts_with("Create tickets from "), "{seen:?}");
    // Yes is the default (first) choice.
    assert_eq!(seen[1].1, ["Yes", "No"]);
}
