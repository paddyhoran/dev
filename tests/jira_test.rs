mod common;

use dev::issue_tracker::{IssueKind, IssueTracker, NewTicket};
use dev::jira::JiraTracker;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// A shell script standing in for `acli`. It appends each invocation's
/// arguments (one per line, then `--`) to `acli.log`, copies the description
/// file's contents into the log so the test can read it after the tracker
/// has deleted it, and answers like the real tool would.
struct FakeAcli {
    dir: TempDir,
}

impl FakeAcli {
    fn new(extra: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let log = dir.path().join("acli.log");
        let script = format!(
            r#"#!/bin/sh
printf '%s\n' "$@" >> "{log}"
prev=""
for arg in "$@"; do
  if [ "$prev" = "--description-file" ]; then
    printf 'DESCRIPTION<<%s>>\n' "$(cat "$arg")" >> "{log}"
  fi
  prev="$arg"
done
echo "--" >> "{log}"
{extra}
case "$*" in
  "--version") echo "acli version 1.3.42-stable" ;;
  "jira auth status") printf '✓ Authenticated\n  Site: example.atlassian.net\n' ;;
  *"workitem search"*) echo '[{{"key":"PROJ-2","fields":{{"summary":"Newer"}}}},{{"key":"PROJ-1","fields":{{"summary":"Older"}}}}]' ;;
  *"workitem create"*) echo '{{"key":"PROJ-9"}}' ;;
esac
"#,
            log = log.display(),
        );
        let path = dir.path().join("acli");
        std::fs::write(&path, script).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        Self { dir }
    }

    fn tracker(&self) -> JiraTracker {
        JiraTracker::with_binary(self.dir.path().join("acli").to_str().unwrap())
    }

    /// Each invocation as its list of lines.
    fn invocations(&self) -> Vec<Vec<String>> {
        let log = std::fs::read_to_string(self.dir.path().join("acli.log")).unwrap_or_default();
        log.split("\n--\n")
            .filter(|chunk| !chunk.trim().is_empty())
            .map(|chunk| chunk.lines().map(str::to_string).collect())
            .collect()
    }
}

fn ticket(kind: IssueKind, assign_to_me: bool) -> NewTicket {
    NewTicket {
        summary: "Fix the thing".into(),
        description: "Line one.\n\nCommit-Type: fix\nCommit-Scope: cli".into(),
        kind,
        assign_to_me,
    }
}

fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
    args.windows(2).any(|w| w[0] == flag && w[1] == value)
}

#[test]
fn preflight_checks_the_binary_and_the_login() {
    let acli = FakeAcli::new("");
    acli.tracker().preflight().unwrap();
    assert_eq!(acli.invocations()[0], ["--version"]);
    assert_eq!(acli.invocations()[1], ["jira", "auth", "status"]);
}

#[test]
fn preflight_says_how_to_log_in() {
    let acli = FakeAcli::new(
        r#"case "$*" in "jira auth status") echo "not logged in" >&2; exit 1;; esac"#,
    );
    let err = acli.tracker().preflight().unwrap_err();
    assert!(
        format!("{err:#}").contains("acli jira auth login"),
        "{err:#}"
    );
}

#[test]
fn a_missing_binary_says_how_to_install_it() {
    let err = JiraTracker::with_binary("/nonexistent/acli")
        .preflight()
        .unwrap_err();
    assert!(format!("{err:#}").contains("brew install acli"), "{err:#}");
}

#[test]
fn open_epics_are_searched_newest_first_with_a_limit() {
    let acli = FakeAcli::new("");
    let epics = acli.tracker().list_open_epics("PROJ", 50).unwrap();

    assert_eq!(epics[0].key, "PROJ-2");
    assert_eq!(epics[1].summary, "Older");
    let args = &acli.invocations()[0];
    assert_eq!(&args[..3], ["jira", "workitem", "search"]);
    assert!(has_pair(
        args,
        "--jql",
        "project = \"PROJ\" AND issuetype = Epic AND statusCategory != Done ORDER BY created DESC"
    ));
    assert!(has_pair(args, "--limit", "50"));
    assert!(args.contains(&"--json".to_string()));
}

#[test]
fn children_are_searched_by_parent_across_all_pages() {
    let acli = FakeAcli::new("");
    acli.tracker().list_children("PROJ-12").unwrap();

    let args = &acli.invocations()[0];
    assert!(has_pair(args, "--jql", "parent = \"PROJ-12\""));
    assert!(args.contains(&"--paginate".to_string()));
    assert!(!args.contains(&"--limit".to_string()));
}

#[test]
fn keys_that_could_alter_the_query_are_refused_before_calling_acli() {
    let acli = FakeAcli::new("");
    assert!(acli.tracker().list_children("PROJ-1\" OR 1=1").is_err());
    assert!(acli.tracker().list_open_epics("A B", 5).is_err());
    assert!(acli.invocations().is_empty());
}

#[test]
fn an_epic_is_created_with_a_summary_and_assigned_to_me() {
    let acli = FakeAcli::new("");
    let epic = acli
        .tracker()
        .create_epic("PROJ", "Big plan", true)
        .unwrap();

    assert_eq!(epic.key, "PROJ-9");
    assert_eq!(epic.url, "https://example.atlassian.net/browse/PROJ-9");
    let args = &acli.invocations()[0];
    assert_eq!(&args[..3], ["jira", "workitem", "create"]);
    assert!(has_pair(args, "--project", "PROJ"));
    assert!(has_pair(args, "--type", "Epic"));
    assert!(has_pair(args, "--summary", "Big plan"));
    assert!(has_pair(args, "--assignee", "@me"));
    assert!(!args.contains(&"--parent".to_string()));
}

#[test]
fn an_epic_without_self_assignment_omits_the_assignee() {
    let acli = FakeAcli::new("");
    acli.tracker()
        .create_epic("PROJ", "Big plan", false)
        .unwrap();

    assert!(!acli.invocations()[0].contains(&"--assignee".to_string()));
}

#[test]
fn a_ticket_is_created_under_the_epic_and_assigned_to_me() {
    let acli = FakeAcli::new("");
    let created = acli
        .tracker()
        .create_ticket("PROJ", "PROJ-3", &ticket(IssueKind::Bug, true))
        .unwrap();

    assert_eq!(created.key, "PROJ-9");
    let create = acli
        .invocations()
        .into_iter()
        .find(|args| args.contains(&"create".to_string()))
        .unwrap();
    assert!(has_pair(&create, "--project", "PROJ"));
    assert!(has_pair(&create, "--type", "Bug"));
    assert!(has_pair(&create, "--summary", "Fix the thing"));
    assert!(has_pair(&create, "--parent", "PROJ-3"));
    assert!(has_pair(&create, "--assignee", "@me"));
    // The multi-line description reaches acli intact, through a file.
    assert!(
        create
            .iter()
            .any(|l| l.starts_with("DESCRIPTION<<Line one."))
    );
    assert!(create.contains(&"Commit-Scope: cli>>".to_string()));
}

#[test]
fn a_task_without_self_assignment_omits_the_assignee() {
    let acli = FakeAcli::new("");
    acli.tracker()
        .create_ticket("PROJ", "PROJ-3", &ticket(IssueKind::Task, false))
        .unwrap();

    let create = acli
        .invocations()
        .into_iter()
        .find(|args| args.contains(&"create".to_string()))
        .unwrap();
    assert!(has_pair(&create, "--type", "Task"));
    assert!(!create.contains(&"--assignee".to_string()));
}

#[test]
fn acli_errors_surface_its_message() {
    let acli = FakeAcli::new(
        r#"case "$*" in *"workitem create"*) echo "✗ Error: No project could be found with key 'PROJ'." >&2; exit 1;; esac"#,
    );
    let err = acli
        .tracker()
        .create_ticket("PROJ", "PROJ-3", &ticket(IssueKind::Task, true))
        .unwrap_err();
    assert!(
        err.to_string().contains("No project could be found"),
        "{err}"
    );
}

#[test]
fn description_file_is_removed_after_the_call() {
    let acli = FakeAcli::new("");
    acli.tracker()
        .create_ticket("PROJ", "PROJ-3", &ticket(IssueKind::Task, true))
        .unwrap();

    let create = acli
        .invocations()
        .into_iter()
        .find(|args| args.contains(&"create".to_string()))
        .unwrap();
    let position = create
        .iter()
        .position(|a| a == "--description-file")
        .unwrap();
    let path: PathBuf = create[position + 1].clone().into();
    assert!(!Path::new(&path).exists());
}
