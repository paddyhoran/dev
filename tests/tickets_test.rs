mod common;

use common::{FakeIssueTracker, ScriptedPrompter, TrackerCall};
use dev::commands::tickets::{self, EpicChoice, Report};
use dev::issue_tracker::{CreatedIssue, IssueKind};
use dev::tickets_file::{TicketFile, parse_and_validate};

/// A valid one-phase file with a ticket per `(summary, commit_type)`.
fn file(tickets: &[(&str, &str)]) -> TicketFile {
    let mut text = String::from("# Tickets\n\n## Phase 1\n");
    for (index, (summary, commit_type)) in tickets.iter().enumerate() {
        text.push_str(&format!(
            "\n### Task {}: {summary}\n\nCommit-Type: {commit_type}\nCommit-Scope: cli\n\nBody of {summary}.\n",
            index + 1
        ));
    }
    parse_and_validate(&text).expect("valid test file")
}

fn run(
    file: &TicketFile,
    tracker: &FakeIssueTracker,
    prompter: &ScriptedPrompter,
) -> anyhow::Result<Report> {
    tickets::run("PROJ", file, tracker, prompter)
}

fn texts(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}

#[test]
fn selecting_an_existing_epic_creates_tickets_under_it() {
    let tracker = FakeIssueTracker::new().with_epics(&[("PROJ-2", "Newer"), ("PROJ-1", "Older")]);
    let prompter = ScriptedPrompter::new(None, &["PROJ-1  Older", "Create", "Create"]);

    let report = run(&file(&[("A", "feat"), ("B", "feat")]), &tracker, &prompter).unwrap();

    let (label, options) = prompter.seen.borrow()[0].clone();
    assert_eq!(label, "Epic to create tickets under");
    assert_eq!(
        texts(&options),
        ["➕ Create new epic", "PROJ-2  Newer", "PROJ-1  Older"]
    );
    let calls = tracker.calls.borrow();
    assert_eq!(calls[0], TrackerCall::Preflight);
    assert_eq!(
        calls[1],
        TrackerCall::ListOpenEpics {
            project: "PROJ".into(),
            limit: 50
        }
    );
    assert_eq!(
        calls[2],
        TrackerCall::ListChildren {
            epic_key: "PROJ-1".into()
        }
    );
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, TrackerCall::CreateEpic { .. }))
    );
    assert_eq!(report.epic_key, "PROJ-1");
    assert_eq!(report.created.len(), 2);
    for call in calls.iter().skip(3) {
        let TrackerCall::CreateTicket {
            project, epic_key, ..
        } = call
        else {
            panic!("unexpected call {call:?}");
        };
        assert_eq!((project.as_str(), epic_key.as_str()), ("PROJ", "PROJ-1"));
    }
}

#[test]
fn creating_a_new_epic_uses_its_key_as_the_parent() {
    let tracker = FakeIssueTracker::new().with_epics(&[("PROJ-2", "Newer")]);
    let prompter = ScriptedPrompter::new(None, &["➕ Create new epic", "Create"])
        .with_inputs(&["Brand new epic"]);

    let report = run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap();

    let calls = tracker.calls.borrow();
    assert!(calls.contains(&TrackerCall::CreateEpic {
        project: "PROJ".into(),
        summary: "Brand new epic".into(),
        assign_to_me: true
    }));
    // A brand new epic has no children to look up.
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, TrackerCall::ListChildren { .. }))
    );
    assert_eq!(report.epic_key, "PROJ-1");
    assert!(matches!(
        calls.last().unwrap(),
        TrackerCall::CreateTicket { epic_key, .. } if epic_key == "PROJ-1"
    ));
}

#[test]
fn a_project_with_no_open_epics_goes_straight_to_creating_one() {
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["Create"]).with_inputs(&["First epic"]);

    run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap();

    // The only select() is the ticket approval; no epic picker was shown.
    assert_eq!(prompter.seen.borrow().len(), 1);
    assert!(
        tracker.calls.borrow().iter().any(
            |c| matches!(c, TrackerCall::CreateEpic { summary, .. } if summary == "First epic")
        )
    );
}

#[test]
fn tickets_are_offered_in_order_and_quit_stops_the_run() {
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["Create", "Skip", "Quit"]).with_inputs(&["Epic"]);

    let report = run(
        &file(&[("A", "feat"), ("B", "feat"), ("C", "feat"), ("D", "feat")]),
        &tracker,
        &prompter,
    )
    .unwrap();

    let offered: Vec<String> = prompter
        .seen
        .borrow()
        .iter()
        .map(|(l, _)| l.clone())
        .collect();
    assert_eq!(offered, ["A?", "B?", "C?"]);
    assert_eq!(
        prompter.seen.borrow()[0].1,
        ["Create", "Skip", "Quit"].map(String::from)
    );
    assert_eq!(report.created.len(), 1);
    assert_eq!(report.created[0].0, "A");
    assert_eq!(report.skipped, ["B"]);
    assert_eq!(report.not_reached, ["C", "D"]);
    assert_eq!(tracker.created_tickets().len(), 1);
}

#[test]
fn ticket_fields_are_mapped_for_the_tracker() {
    let tracker = FakeIssueTracker::new();
    let prompter = ScriptedPrompter::new(None, &["Create", "Create"]).with_inputs(&["Epic"]);

    run(
        &file(&[("Crash on save", "fix"), ("Add export", "feat")]),
        &tracker,
        &prompter,
    )
    .unwrap();

    let created = tracker.created_tickets();
    assert_eq!(created[0].summary, "Crash on save");
    assert_eq!(created[0].kind, IssueKind::Bug);
    assert_eq!(created[1].kind, IssueKind::Task);
    assert!(created.iter().all(|t| t.assign_to_me));
    assert_eq!(
        created[0].description,
        "Body of Crash on save.\n\nCommit-Type: fix\nCommit-Scope: cli"
    );
}

#[test]
fn tickets_already_under_the_epic_default_to_skip() {
    let tracker = FakeIssueTracker::new()
        .with_epics(&[("PROJ-1", "Epic")])
        .with_children(&[("PROJ-9", "B")]);
    let prompter =
        ScriptedPrompter::new(None, &["PROJ-1  Epic", "Create", "Skip", "Create anyway"]);

    let report = run(
        &file(&[("A", "feat"), ("B", "feat"), ("B", "feat")]),
        &tracker,
        &prompter,
    )
    .unwrap();

    let seen = prompter.seen.borrow();
    assert_eq!(texts(&seen[1].1), ["Create", "Skip", "Quit"]);
    // The first B matches the existing child, so Skip is offered first.
    assert_eq!(texts(&seen[2].1), ["Skip", "Create anyway", "Quit"]);
    // Only one B exists, so the repeated B in the file is not flagged.
    assert_eq!(texts(&seen[3].1), ["Create", "Skip", "Quit"]);
    assert_eq!(report.existing, [("B".to_string(), "PROJ-9".to_string())]);
    assert_eq!(
        report
            .created
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>(),
        ["A", "B"]
    );
}

#[test]
fn create_anyway_creates_a_ticket_that_already_exists() {
    let tracker = FakeIssueTracker::new()
        .with_epics(&[("PROJ-1", "Epic")])
        .with_children(&[("PROJ-9", "A")]);
    let prompter = ScriptedPrompter::new(None, &["PROJ-1  Epic", "Create anyway"]);

    let report = run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap();

    assert_eq!(report.created.len(), 1);
    assert!(report.existing.is_empty());
}

#[test]
fn a_failed_create_can_be_retried() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_ticket(Err("rate limited"));
    let prompter = ScriptedPrompter::new(None, &["Create", "Retry"]).with_inputs(&["Epic"]);

    let report = run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap();

    assert_eq!(tracker.created_tickets().len(), 2);
    assert_eq!(report.created.len(), 1);
    assert!(report.failed.is_empty());
}

#[test]
fn a_failed_create_can_be_skipped_and_the_run_continues() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_ticket(Err("bad field"));
    let prompter =
        ScriptedPrompter::new(None, &["Create", "Skip", "Create"]).with_inputs(&["Epic"]);

    let report = run(&file(&[("A", "feat"), ("B", "feat")]), &tracker, &prompter).unwrap();

    assert_eq!(
        texts(&prompter.seen.borrow()[1].1),
        ["Retry", "Skip", "Quit"]
    );
    assert_eq!(report.failed, [("A".to_string(), "bad field".to_string())]);
    assert_eq!(report.created.len(), 1);
    assert_eq!(report.created[0].0, "B");
}

#[test]
fn quitting_after_a_failure_stops_the_run() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_ticket(Err("down"));
    let prompter = ScriptedPrompter::new(None, &["Create", "Quit"]).with_inputs(&["Epic"]);

    let report = run(&file(&[("A", "feat"), ("B", "feat")]), &tracker, &prompter).unwrap();

    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.not_reached, ["B"]);
    assert_eq!(tracker.created_tickets().len(), 1);
}

#[test]
fn a_failing_preflight_stops_before_anything_else() {
    let tracker = FakeIssueTracker::new().failing_preflight("run `acli jira auth login`");
    let prompter = ScriptedPrompter::new(None, &[]);

    let err = run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap_err();

    assert!(err.to_string().contains("auth login"));
    assert_eq!(*tracker.calls.borrow(), [TrackerCall::Preflight]);
}

#[test]
fn created_issues_are_reported_with_their_keys() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_epic(Ok(CreatedIssue {
        key: "PROJ-50".into(),
        url: "https://example.atlassian.net/browse/PROJ-50".into(),
    }));
    let prompter = ScriptedPrompter::new(None, &["Create"]).with_inputs(&["Epic"]);

    let report = run(&file(&[("A", "feat")]), &tracker, &prompter).unwrap();

    assert_eq!(report.epic_key, "PROJ-50");
    assert_eq!(report.created[0].1.key, "PROJ-1");
}

fn create_all(
    file: &TicketFile,
    tracker: &FakeIssueTracker,
    epic: EpicChoice,
) -> anyhow::Result<Report> {
    tickets::run_create_all("PROJ", file, tracker, &epic)
}

#[test]
fn create_all_with_an_epic_key_creates_every_ticket_under_it() {
    let tracker = FakeIssueTracker::new();

    let report = create_all(
        &file(&[("A", "feat"), ("B", "fix")]),
        &tracker,
        EpicChoice::Key("PROJ-9".into()),
    )
    .unwrap();

    let calls = tracker.calls.borrow();
    assert_eq!(calls[0], TrackerCall::Preflight);
    assert_eq!(
        calls[1],
        TrackerCall::ListChildren {
            epic_key: "PROJ-9".into()
        }
    );
    // No epic is listed or created, and every ticket goes under the key.
    assert_eq!(calls.len(), 4, "{calls:?}");
    for call in calls.iter().skip(2) {
        let TrackerCall::CreateTicket { epic_key, .. } = call else {
            panic!("unexpected call {call:?}");
        };
        assert_eq!(epic_key, "PROJ-9");
    }
    assert_eq!(report.epic_key, "PROJ-9");
    assert_eq!(report.created.len(), 2);
    assert_eq!(tracker.created_tickets()[1].kind, IssueKind::Bug);
}

#[test]
fn create_all_with_an_epic_summary_creates_the_epic_then_the_tickets() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_epic(Ok(CreatedIssue {
        key: "PROJ-50".into(),
        url: "https://jira/PROJ-50".into(),
    }));

    let report = create_all(
        &file(&[("A", "feat"), ("B", "feat")]),
        &tracker,
        EpicChoice::Summary("Big epic".into()),
    )
    .unwrap();

    let calls = tracker.calls.borrow();
    assert_eq!(
        calls[1],
        TrackerCall::CreateEpic {
            project: "PROJ".into(),
            summary: "Big epic".into(),
            assign_to_me: true
        }
    );
    assert_eq!(report.epic_key, "PROJ-50");
    for call in calls.iter().skip(2) {
        let TrackerCall::CreateTicket { epic_key, .. } = call else {
            panic!("unexpected call {call:?}");
        };
        assert_eq!(epic_key, "PROJ-50");
    }
    assert_eq!(report.created.len(), 2);
}

#[test]
fn create_all_skips_tickets_that_already_exist_under_the_epic() {
    let tracker = FakeIssueTracker::new().with_children(&[("PROJ-3", "A")]);

    let report = create_all(
        &file(&[("A", "feat"), ("B", "feat")]),
        &tracker,
        EpicChoice::Key("PROJ-9".into()),
    )
    .unwrap();

    assert_eq!(report.existing, [("A".to_string(), "PROJ-3".to_string())]);
    assert_eq!(report.created.len(), 1);
    assert_eq!(report.created[0].0, "B");
    assert_eq!(tracker.created_tickets().len(), 1);
}

#[test]
fn create_all_records_a_failure_and_carries_on() {
    let tracker = FakeIssueTracker::new();
    tracker.script_create_ticket(Err("bad field"));

    let report = create_all(
        &file(&[("A", "feat"), ("B", "feat"), ("C", "feat")]),
        &tracker,
        EpicChoice::Key("PROJ-9".into()),
    )
    .unwrap();

    assert_eq!(report.failed, [("A".to_string(), "bad field".to_string())]);
    let created: Vec<&str> = report.created.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(created, ["B", "C"]);
    // No automatic retry: A was only tried once.
    assert_eq!(tracker.created_tickets().len(), 3);
}

#[test]
fn create_all_aborts_before_creating_anything_when_the_epic_cannot_be_read() {
    let tracker = FakeIssueTracker::new().failing_list_children("no such issue");

    let err = create_all(
        &file(&[("A", "feat")]),
        &tracker,
        EpicChoice::Key("PROJ-404".into()),
    )
    .expect_err("should abort");

    assert!(format!("{err:#}").contains("no such issue"), "{err:#}");
    assert!(tracker.created_tickets().is_empty());
}

use dev::issue_tracker::CreatedIssue as Issue;
use std::path::Path;

fn write_file(fx: &common::Fixture, name: &str, tickets: &[(&str, &str)]) -> std::path::PathBuf {
    let mut text = String::from("# Tickets\n\n## Phase 1\n");
    for (index, (summary, commit_type)) in tickets.iter().enumerate() {
        text.push_str(&format!(
            "\n### Task {}: {summary}\n\nCommit-Type: {commit_type}\nCommit-Scope: cli\n\nBody.\n",
            index + 1
        ));
    }
    let path = fx.work.join("temp").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    fx.write_config(
        "[commit]\ntypes = [\"feat\", \"fix\"]\nscopes = [\"cli\"]\n\n[jira]\nproject = \"PROJ\"\n",
    );
    path
}

#[test]
fn the_log_goes_beside_the_tickets_file_named_after_it() {
    assert_eq!(
        tickets::log_path(Path::new("temp/Tasks.md")),
        Path::new("temp/Tasks Tickets.md")
    );
    assert_eq!(
        tickets::log_path(Path::new("Follow Ups.md")),
        Path::new("Follow Ups Tickets.md")
    );
}

#[test]
fn a_run_leaves_a_log_mapping_every_task_to_its_ticket() {
    let fx = common::Fixture::new();
    let path = write_file(
        &fx,
        "Tasks.md",
        &[("A", "feat"), ("B", "feat"), ("C", "fix")],
    );
    let tracker = FakeIssueTracker::new().with_children(&[("PROJ-3", "B")]);
    tracker.script_create_ticket(Ok(Issue {
        key: "PROJ-10".into(),
        url: "https://jira/PROJ-10".into(),
    }));
    tracker.script_create_ticket(Err("bad field"));
    let prompter = ScriptedPrompter::new(None, &[]);

    let err = tickets::process_file(
        &fx.repo(),
        &path,
        &tracker,
        Some(&EpicChoice::Key("PROJ-9".into())),
        &prompter,
    )
    .expect_err("one ticket failed");
    assert!(err.to_string().contains("1 ticket(s) could not be created"));

    let log = std::fs::read_to_string(fx.work.join("temp/Tasks Tickets.md")).unwrap();
    assert_eq!(
        log,
        "# Tickets for Tasks.md\n\nEpic: PROJ-9\n\n## Phase 1\n\n\
         | Task | Summary | Status | Ticket | URL / Error |\n\
         |------|---------|--------|--------|-------------|\n\
         | 1 | A | created | PROJ-10 | https://jira/PROJ-10 |\n\
         | 2 | B | existing | PROJ-3 | https://jira.example/browse/PROJ-3 |\n\
         | 3 | C | failed |  | bad field |\n"
    );
}

#[test]
fn the_log_names_the_epic_made_for_epic_summary_and_covers_unreached_tasks() {
    let fx = common::Fixture::new();
    let path = write_file(&fx, "Tasks.md", &[("A", "feat"), ("B", "feat")]);
    let tracker = FakeIssueTracker::new();
    // No open epics, so the epic summary is typed; then Quit at the first ticket.
    let prompter = ScriptedPrompter::new(None, &["Quit"]).with_inputs(&["New epic"]);

    tickets::process_file(&fx.repo(), &path, &tracker, None, &prompter).unwrap();

    let log = std::fs::read_to_string(fx.work.join("temp/Tasks Tickets.md")).unwrap();
    assert!(log.contains("Epic: PROJ-1\n"), "{log}");
    assert!(log.contains("| 1 | A | not reached |  |  |"), "{log}");
    assert!(log.contains("| 2 | B | not reached |  |  |"), "{log}");
}

#[test]
fn log_cells_stay_on_one_line_and_cannot_split_the_row() {
    let report = Report {
        epic_key: "PROJ-1".into(),
        entries: vec![dev::commands::tickets::Entry {
            phase: "P".into(),
            number: 1,
            summary: "a | b".into(),
            outcome: dev::commands::tickets::Outcome::Failed("line one\nline two | x".into()),
        }],
        ..Report::default()
    };

    let log = tickets::render_log(Path::new("t.md"), &report);

    assert!(
        log.contains("| 1 | a \\| b | failed |  | line one line two \\| x |"),
        "{log}"
    );
}

#[test]
fn the_log_reads_back_into_the_same_rows() {
    let fx = common::Fixture::new();
    let path = write_file(
        &fx,
        "Tasks.md",
        &[("A", "feat"), ("B", "feat"), ("C", "fix")],
    );
    let tracker = FakeIssueTracker::new().with_children(&[("PROJ-3", "B")]);
    tracker.script_create_ticket(Ok(Issue {
        key: "PROJ-10".into(),
        url: "https://jira/PROJ-10".into(),
    }));
    tracker.script_create_ticket(Err("bad field"));
    let _ = tickets::process_file(
        &fx.repo(),
        &path,
        &tracker,
        Some(&EpicChoice::Key("PROJ-9".into())),
        &ScriptedPrompter::new(None, &[]),
    );

    let log = std::fs::read_to_string(tickets::log_path(&path)).unwrap();
    let rows = dev::tickets_log::parse(&log);

    let summary: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.phase.as_str(),
                r.number,
                r.status.as_str(),
                r.url.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("Phase 1", 1, "created", Some("https://jira/PROJ-10")),
            (
                "Phase 1",
                2,
                "existing",
                Some("https://jira.example/browse/PROJ-3")
            ),
            ("Phase 1", 3, "failed", None),
        ]
    );
}
