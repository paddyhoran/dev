//! Read-only checks against the real `acli` and a real Jira project. Ignored
//! by default; run with
//! `DEV_JIRA_PROJECT=KEY cargo test --test jira_live_test -- --ignored`.
//! Nothing here creates or changes an issue.

use dev::issue_tracker::IssueTracker;
use dev::jira::JiraTracker;

fn project() -> String {
    std::env::var("DEV_JIRA_PROJECT").expect("set DEV_JIRA_PROJECT to a Jira project key")
}

#[test]
#[ignore = "needs a signed-in acli and DEV_JIRA_PROJECT"]
fn preflight_and_reads_work_against_real_jira() {
    let tracker = JiraTracker::new();
    tracker.preflight().unwrap();

    let epics = tracker.list_open_epics(&project(), 3).unwrap();
    assert!(epics.len() <= 3);
    for epic in &epics {
        assert!(epic.key.starts_with(&format!("{}-", project())), "{epic:?}");
        assert!(!epic.summary.is_empty());
        tracker.list_children(&epic.key).unwrap();
    }
}
