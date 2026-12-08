mod common;

use common::{Fixture, stderr, stdout};
use std::path::PathBuf;
use std::process::{Command, Output};

const VALID: &str = "# Tickets\n\n## Phase 1\n\n### Task 1: Add export\n\nCommit-Type: feat\nCommit-Scope: cli\n\nExport results.\n\n### Task 2: Crash on save\n\nCommit-Type: fix\nCommit-Scope: cli\n\nIt crashes.\n";

const CONFIG: &str = "[commit]\ntypes = [\"feat\", \"fix\"]\nscopes = [\"cli\"]\n";

fn write_tickets(fx: &Fixture, text: &str) -> PathBuf {
    let path = fx.work.join("tickets.md");
    std::fs::write(&path, text).unwrap();
    path
}

/// Run `dev` with a PATH that cannot find `acli`, proving the command did not
/// need it.
fn dev_without_acli(fx: &Fixture, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dev"))
        .args(args)
        .current_dir(&fx.work)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("run dev binary")
}

#[test]
fn dry_run_shows_every_ticket_without_needing_acli_or_a_login() {
    let fx = Fixture::new();
    fx.write_config(&format!("{CONFIG}\n[jira]\nproject = \"PROJ\"\n"));
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap(), "--dry-run"]);

    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("Project: PROJ"), "{out}");
    assert!(out.contains("Phase 1"), "{out}");
    assert!(out.contains("Task 1 (Task): Add export"), "{out}");
    assert!(out.contains("Task 2 (Bug): Crash on save"), "{out}");
    assert!(
        out.contains("Export results.\n\nCommit-Type: feat\nCommit-Scope: cli"),
        "{out}"
    );
    assert!(out.contains("2 ticket(s) would be created"), "{out}");
    // A dry run sends nothing, so it leaves no log behind either.
    assert!(!fx.work.join("tickets Tickets.md").exists());
}

#[test]
fn dry_run_works_without_a_jira_section_and_says_so() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap(), "--dry-run"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Project: (not configured"));
}

#[test]
fn the_t_alias_works() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(&fx, &["t", path.to_str().unwrap(), "--dry-run"]);

    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn a_bad_file_reports_every_problem_and_fails_before_any_jira_work() {
    let fx = Fixture::new();
    // No [jira] section and no acli on PATH: if the command got past
    // validation it would fail for those reasons instead.
    fx.write_config(CONFIG);
    let path = write_tickets(
        &fx,
        "## P\n\n### Task 1: A\n\nJust a body.\n\n### Task 3: B\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n",
    );

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap()]);

    assert!(!output.status.success());
    let err = stderr(&output);
    let name = path.display();
    assert!(
        err.contains(&format!("{name}:3: task is missing required `Commit-Type`")),
        "{err}"
    );
    assert!(
        err.contains(&format!(
            "{name}:3: task is missing required `Commit-Scope`"
        )),
        "{err}"
    );
    assert!(err.contains(&format!("{name}:7: expected Task 2")), "{err}");
    assert!(err.contains("3 problem(s) found"), "{err}");
    assert!(!err.contains("[jira]"), "{err}");
}

#[test]
fn a_bad_file_also_fails_a_dry_run() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);
    let path = write_tickets(&fx, "## P\n\n### Notes\n\ntext\n");

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap(), "--dry-run"]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("expected `### Task N:"),
        "{}",
        stderr(&output)
    );
    assert!(stdout(&output).is_empty());
}

#[test]
fn a_missing_file_is_a_clear_error() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);

    let output = dev_without_acli(&fx, &["tickets", "nope.md"]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("could not read nope.md"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_real_run_needs_the_jira_section_and_fails_before_contacting_jira() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap()]);

    assert!(!output.status.success());
    assert!(stderr(&output).contains("[jira]"), "{}", stderr(&output));
}

#[test]
fn a_real_run_without_acli_says_how_to_install_it() {
    let fx = Fixture::new();
    fx.write_config(&format!("{CONFIG}\n[jira]\nproject = \"PROJ\"\n"));
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(&fx, &["tickets", path.to_str().unwrap()]);

    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("brew install acli"),
        "{}",
        stderr(&output)
    );
}

fn rejected_before_anything_runs(args: &[&str]) {
    let fx = Fixture::new();
    fx.write_config(&format!("{CONFIG}\n[jira]\nproject = \"PROJ\"\n"));
    let path = write_tickets(&fx, VALID);
    let mut full = vec!["tickets", path.to_str().unwrap()];
    full.extend_from_slice(args);

    let output = dev_without_acli(&fx, &full);

    assert!(!output.status.success());
    let err = stderr(&output);
    // A usage error from clap, not a failure to find `acli`.
    assert!(err.contains("Usage:"), "{err}");
    assert!(stdout(&output).is_empty());
}

#[test]
fn create_all_needs_an_epic() {
    rejected_before_anything_runs(&["--create-all"]);
}

#[test]
fn create_all_takes_only_one_epic_flag() {
    rejected_before_anything_runs(&[
        "--create-all",
        "--epic-key",
        "PROJ-1",
        "--epic-summary",
        "X",
    ]);
}

#[test]
fn the_epic_flags_need_create_all() {
    rejected_before_anything_runs(&["--epic-key", "PROJ-1"]);
    rejected_before_anything_runs(&["--epic-summary", "X"]);
}

#[test]
fn dry_run_wins_over_create_all() {
    let fx = Fixture::new();
    fx.write_config(CONFIG);
    let path = write_tickets(&fx, VALID);

    let output = dev_without_acli(
        &fx,
        &[
            "tickets",
            path.to_str().unwrap(),
            "--create-all",
            "--epic-key",
            "PROJ-1",
            "--dry-run",
        ],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("2 ticket(s) would be created"));
}
