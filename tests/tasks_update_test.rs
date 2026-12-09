mod common;

use common::{Fixture, stderr, stdout};
use dev::commands::tasks::apply_urls;
use dev::tickets_log;
use std::path::PathBuf;

const EXAMPLE_LOG: &str = include_str!("example_tickets_out_files/Tasks Tickets.md");

/// A tasks file with `(phase heading, task summaries)`, numbered per phase.
fn tasks_file(phases: &[(&str, &[&str])]) -> String {
    let mut text = String::from("# Tasks\n");
    for (phase, tasks) in phases {
        text.push_str(&format!("\n## {phase}\n"));
        for (index, summary) in tasks.iter().enumerate() {
            text.push_str(&format!(
                "\n### Task {}: {summary}\n\nCommit-Type: feat\nCommit-Scope: cli\n\nBody of {summary}.\n",
                index + 1
            ));
        }
    }
    text
}

/// The tasks file the example log was written for.
fn example_tasks() -> String {
    tasks_file(&[
        ("Phase 1 - Find events by name", &["a", "b"]),
        (
            "Phase 2 - Add, update and delete events with flags",
            &["c", "d", "e", "f", "g"],
        ),
        ("Phase 3 - See events as flags", &["h", "i"]),
        ("Phase 4 - Teach agents about events", &["j", "k"]),
    ])
}

fn rows(log: &str) -> Vec<tickets_log::LogRow> {
    tickets_log::parse(log)
}

/// `text` with every `Ticket:` line taken back out.
fn without_ticket_lines(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| !line.starts_with("Ticket: "))
        .collect()
}

#[test]
fn every_created_task_in_the_example_log_gets_its_url_after_commit_scope() {
    let text = example_tasks();

    let updated = apply_urls(&text, &rows(EXAMPLE_LOG)).unwrap();

    assert_eq!(updated.changed.len(), 11);
    assert!(updated.skipped.is_empty());
    assert!(updated.text.contains(
        "Commit-Scope: cli\nTicket: https://assuredallies.atlassian.net/browse/ACT-4856\n\nBody of a."
    ));
    assert!(updated.text.contains("browse/ACT-4866\n\nBody of k."));
    // Nothing else changed.
    assert_eq!(without_ticket_lines(&updated.text), text);
}

#[test]
fn running_it_again_changes_nothing() {
    let first = apply_urls(&example_tasks(), &rows(EXAMPLE_LOG)).unwrap();

    let second = apply_urls(&first.text, &rows(EXAMPLE_LOG)).unwrap();

    assert!(second.changed.is_empty());
    assert_eq!(second.text, first.text);
}

#[test]
fn the_line_goes_after_the_last_metadata_line_whatever_the_order() {
    let text = "## P\n\n### Task 1: A\n\nCommit-Scope: cli\nCommit-Type: feat\n\nBody.\n";

    let updated = apply_urls(
        text,
        &rows("## P\n\n| 1 | A | created | K-1 | https://x/K-1 |\n"),
    )
    .unwrap();

    assert_eq!(
        updated.text,
        "## P\n\n### Task 1: A\n\nCommit-Scope: cli\nCommit-Type: feat\nTicket: https://x/K-1\n\nBody.\n"
    );
}

#[test]
fn windows_line_endings_and_a_missing_final_newline_are_kept() {
    let log = rows(
        "## P\n\n| 1 | A | created | K-1 | https://x/K-1 |\n| 2 | B | created | K-2 | https://x/K-2 |\n",
    );
    let crlf = "## P\r\n\r\n### Task 1: A\r\n\r\nCommit-Type: feat\r\nCommit-Scope: cli\r\n\r\nBody.\r\n\r\n### Task 2: B\r\n\r\nCommit-Type: feat\r\nCommit-Scope: cli\r\n\r\nBody.\r\n";

    let updated = apply_urls(crlf, &log).unwrap();

    assert!(
        updated
            .text
            .contains("Commit-Scope: cli\r\nTicket: https://x/K-1\r\n\r\n")
    );
    assert!(
        updated
            .text
            .contains("Commit-Scope: cli\r\nTicket: https://x/K-2\r\n\r\n")
    );
    assert!(!updated.text.replace("\r\n", "").contains('\n'));

    // A file that ends on its metadata, with no newline after it.
    let bare = "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli";
    let updated = apply_urls(bare, &log[..1]).unwrap();
    assert_eq!(
        updated.text,
        "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\nTicket: https://x/K-1"
    );
}

#[test]
fn a_different_existing_ticket_line_is_an_error_and_nothing_is_written() {
    let text = tasks_file(&[("P", &["A", "B"])]).replace(
        "Commit-Scope: cli\n\nBody of A.",
        "Commit-Scope: cli\nTicket: https://x/OLD-1\n\nBody of A.",
    );
    let log = rows(
        "## P\n\n| 1 | A | created | K-1 | https://x/K-1 |\n| 2 | B | created | K-2 | https://x/K-2 |\n",
    );

    let errors = apply_urls(&text, &log).expect_err("should refuse");

    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("already has `Ticket: https://x/OLD-1`"),
        "{errors:?}"
    );
}

#[test]
fn a_row_that_matches_no_task_stops_everything() {
    let text = tasks_file(&[("P", &["A"])]);
    let log = rows(
        "## P\n\n| 1 | A | created | K-1 | https://x/K-1 |\n\n## Gone\n\n| 1 | Z | created | K-9 | https://x/K-9 |\n\n## P\n\n| 7 | Y | created | K-8 | https://x/K-8 |\n",
    );

    let errors = apply_urls(&text, &log).expect_err("should refuse");

    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].contains("\"Gone\"") && errors[0].contains("no phase"));
    assert!(errors[1].contains("Task 7") && errors[1].contains("no such task"));
}

#[test]
fn a_phase_name_that_appears_twice_is_ambiguous() {
    let text = format!(
        "{}{}",
        tasks_file(&[("P", &["A"])]),
        tasks_file(&[("P", &["B"])])
    );

    let errors = apply_urls(
        &text,
        &rows("## P\n\n| 1 | A | created | K-1 | https://x/K-1 |\n"),
    )
    .expect_err("should refuse");

    assert!(errors[0].contains("more than once"), "{errors:?}");
}

#[test]
fn rows_without_a_ticket_are_skipped_with_a_note() {
    let text = tasks_file(&[("P", &["A", "B", "C", "D"])]);
    let log = rows(
        "## P\n\n| 1 | A | failed |  | bad field |\n| 2 | B | skipped |  |  |\n| 3 | C | not reached |  |  |\n| 4 | D | existing | K-4 |  |\n",
    );

    let updated = apply_urls(&text, &log).unwrap();

    assert_eq!(updated.text, text);
    assert!(updated.changed.is_empty());
    assert_eq!(updated.skipped.len(), 4);
    assert!(updated.skipped[0].contains("Task 1") && updated.skipped[0].contains("failed"));
}

#[test]
fn a_task_with_no_log_row_is_left_alone() {
    let text = tasks_file(&[("P", &["A", "B"])]);

    let updated = apply_urls(
        &text,
        &rows("## P\n\n| 2 | B | created | K-2 | https://x/K-2 |\n"),
    )
    .unwrap();

    assert!(updated.text.contains("Body of A.\n"));
    assert_eq!(updated.changed.len(), 1);
    assert!(!updated.text.contains("K-1"));
}

// The command itself.

fn write(fx: &Fixture, name: &str, text: &str) -> PathBuf {
    let path = fx.work.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn the_command_updates_the_file_from_the_log_beside_it() {
    let fx = Fixture::new();
    let tasks = write(&fx, "Tasks.md", &example_tasks());
    write(&fx, "Tasks Tickets.md", EXAMPLE_LOG);

    let output = fx.dev(&["tasks", "update", tasks.to_str().unwrap()]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Updated 11 task(s)"),
        "{}",
        stdout(&output)
    );
    let text = std::fs::read_to_string(&tasks).unwrap();
    assert_eq!(text.matches("\nTicket: https://").count(), 11);
    // The log is left where it was.
    assert!(fx.work.join("Tasks Tickets.md").exists());

    // A second run has nothing left to do.
    let again = fx.dev(&["tasks", "update", tasks.to_str().unwrap()]);
    assert!(again.status.success());
    assert!(
        stdout(&again).contains("Nothing to update"),
        "{}",
        stdout(&again)
    );
    assert_eq!(std::fs::read_to_string(&tasks).unwrap(), text);
}

#[test]
fn a_missing_log_says_to_run_dev_tickets_first() {
    let fx = Fixture::new();
    let tasks = write(&fx, "Tasks.md", &example_tasks());

    let output = fx.dev(&["tasks", "update", tasks.to_str().unwrap()]);

    assert!(!output.status.success());
    let err = stderr(&output);
    assert!(
        err.contains("Tasks Tickets.md") && err.contains("dev tickets"),
        "{err}"
    );
}

#[test]
fn a_problem_leaves_the_file_untouched_and_fails() {
    let fx = Fixture::new();
    let original = tasks_file(&[("Other phase", &["a"])]);
    let tasks = write(&fx, "Tasks.md", &original);
    write(&fx, "Tasks Tickets.md", EXAMPLE_LOG);

    let output = fx.dev(&["tasks", "update", tasks.to_str().unwrap()]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no phase with that name"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read_to_string(&tasks).unwrap(), original);
}

#[test]
fn dev_tickets_refuses_a_file_that_already_has_ticket_lines() {
    let fx = Fixture::new();
    let tasks = write(&fx, "Tasks.md", &example_tasks());
    write(&fx, "Tasks Tickets.md", EXAMPLE_LOG);
    assert!(
        fx.dev(&["tasks", "update", tasks.to_str().unwrap()])
            .status
            .success()
    );

    let output = fx.dev(&["tickets", tasks.to_str().unwrap(), "--dry-run"]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("unknown metadata key `Ticket`"),
        "{}",
        stderr(&output)
    );
}
