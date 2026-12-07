use crate::config::Config;
use crate::git::Repo;
use crate::issue_tracker::{CreatedIssue, IssueKind, IssueTracker, NewTicket};
use crate::jira::JiraTracker;
use crate::picker::Prompter;
use crate::tickets_file::{Ticket, TicketFile, parse_and_validate};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::Path;

/// How many open epics the picker offers. There is no pagination, so a
/// project with more than this gets a note and can still create a new epic.
const EPIC_LIMIT: usize = 50;

const CREATE_EPIC: &str = "➕ Create new epic";
const CREATE: &str = "Create";
const CREATE_ANYWAY: &str = "Create anyway";
const SKIP: &str = "Skip";
const RETRY: &str = "Retry";
const QUIT: &str = "Quit";

/// What a `dev tickets` run did, in file order within each list.
#[derive(Debug, Default)]
pub struct Report {
    pub epic_key: String,
    /// `(summary, created issue)`.
    pub created: Vec<(String, CreatedIssue)>,
    /// Declined by the user.
    pub skipped: Vec<String>,
    /// Already under the epic and not recreated: `(summary, existing key)`.
    pub existing: Vec<(String, String)>,
    /// `(summary, error)` for tickets the tracker refused and the user gave up on.
    pub failed: Vec<(String, String)>,
    /// Never offered, because the user quit first.
    pub not_reached: Vec<String>,
}

/// Which epic `--create-all` puts the tickets under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EpicChoice {
    /// An existing epic, by key.
    Key(String),
    /// A new epic with this summary.
    Summary(String),
}

/// `dev tickets <path> [--dry-run] [--create-all --epic-key K | --epic-summary S]`. The file is read and checked first, so a
/// malformed file fails fast without needing the config, `acli` or a login.
pub fn execute(
    repo: &Repo,
    path: &Path,
    dry_run: bool,
    create_all: Option<EpicChoice>,
    prompter: &dyn Prompter,
) -> Result<()> {
    if dry_run {
        let file = load(path)?;
        // Dry-run must work offline and without Jira set up, so a missing
        // project is reported rather than fatal.
        let config = Config::load(&repo.root).and_then(|c| c.jira_project().map(str::to_string));
        print_dry_run(&file, config.as_deref().map_err(|e| e.to_string()));
        return Ok(());
    }

    process_file(
        repo,
        path,
        &JiraTracker::new(),
        create_all.as_ref(),
        prompter,
    )
}

/// Create the tickets in the file at `path` for real: interactively, or
/// without prompting when `create_all` names the epic. Fails if the file is
/// invalid or any ticket could not be created. Shared with `dev done`, which
/// runs it over the follow-ups file.
pub fn process_file(
    repo: &Repo,
    path: &Path,
    tracker: &dyn IssueTracker,
    create_all: Option<&EpicChoice>,
    prompter: &dyn Prompter,
) -> Result<()> {
    let file = load(path)?;
    let config = Config::load(&repo.root)?;
    let project = config.jira_project()?;
    let report = match create_all {
        Some(epic) => run_create_all(project, &file, tracker, epic)?,
        None => run(project, &file, tracker, prompter)?,
    };
    if !report.failed.is_empty() {
        bail!("{} ticket(s) could not be created", report.failed.len());
    }
    Ok(())
}

/// Read and validate the tickets file. Every problem is printed with its
/// line number before failing, so the file can be fixed in one pass.
fn load(path: &Path) -> Result<TicketFile> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("could not read {}", path.display()))?;
    parse_and_validate(&text).map_err(|errors| {
        for error in &errors {
            eprintln!("{}:{}: {}", path.display(), error.line, error.message);
        }
        anyhow::anyhow!("{} problem(s) found in {}", errors.len(), path.display())
    })
}

/// What `dev tickets` would create, without touching Jira. `project` is the
/// configured project, or why there isn't one.
fn print_dry_run(file: &TicketFile, project: Result<&str, String>) {
    match project {
        Ok(project) => println!("Project: {project}"),
        Err(reason) => println!("Project: (not configured: {reason})"),
    }
    let mut count = 0;
    for phase in &file.phases {
        println!("\n{}", phase.name);
        for ticket in &phase.tickets {
            let new_ticket = new_ticket(ticket).expect("validated file");
            print_ticket(ticket, &new_ticket);
            count += 1;
        }
    }
    println!("\n{count} ticket(s) would be created (dry run, nothing sent to Jira)");
}

/// Create the tickets in `file` (already validated) in `project`, under an
/// epic the user picks or creates, asking before each one.
pub fn run(
    project: &str,
    file: &TicketFile,
    tracker: &dyn IssueTracker,
    prompter: &dyn Prompter,
) -> Result<Report> {
    tracker.preflight()?;

    let (epic_key, mut existing) = choose_epic(project, tracker, prompter)?;
    let mut report = Report {
        epic_key,
        ..Report::default()
    };

    let mut quit = false;
    for phase in &file.phases {
        println!("\n{}", phase.name);
        for ticket in &phase.tickets {
            if quit {
                report.not_reached.push(ticket.summary.clone());
                continue;
            }
            let existing_key = take_existing(&mut existing, &ticket.summary);
            quit = process(
                project,
                tracker,
                prompter,
                ticket,
                existing_key,
                &mut report,
            )?;
        }
    }

    print_report(&report);
    Ok(report)
}

/// `--create-all`: create every ticket in `file` under `epic` without
/// prompting. A ticket whose summary already exists under the epic is left
/// alone, and one the tracker refuses is recorded in the report while the rest
/// are still created. The epic is checked before anything is created, so a
/// bad key aborts the run.
pub fn run_create_all(
    project: &str,
    file: &TicketFile,
    tracker: &dyn IssueTracker,
    epic: &EpicChoice,
) -> Result<Report> {
    tracker.preflight()?;

    let (epic_key, mut existing) = match epic {
        EpicChoice::Key(key) => (key.clone(), existing_children(tracker, key)?),
        EpicChoice::Summary(summary) => {
            let epic = tracker.create_epic(project, summary, true)?;
            println!("Created epic {} {}", epic.key, epic.url);
            (epic.key, HashMap::new())
        }
    };
    let mut report = Report {
        epic_key,
        ..Report::default()
    };

    for phase in &file.phases {
        println!("\n{}", phase.name);
        for ticket in &phase.tickets {
            if let Some(key) = take_existing(&mut existing, &ticket.summary) {
                println!("Exists {key} {}", ticket.summary);
                report.existing.push((ticket.summary.clone(), key));
                continue;
            }
            match tracker.create_ticket(project, &report.epic_key, &new_ticket(ticket)?) {
                Ok(created) => {
                    println!("Created {} {}", created.key, created.url);
                    report.created.push((ticket.summary.clone(), created));
                }
                Err(error) => {
                    let error = format!("{error:#}");
                    eprintln!("Could not create \"{}\":\n{error}", ticket.summary);
                    report.failed.push((ticket.summary.clone(), error));
                }
            }
        }
    }

    print_report(&report);
    Ok(report)
}

/// The tickets already under `epic_key`, as the keys found per summary, so a
/// summary repeated in the file only matches as many tickets as already exist.
fn existing_children(
    tracker: &dyn IssueTracker,
    epic_key: &str,
) -> Result<HashMap<String, Vec<String>>> {
    let mut existing: HashMap<String, Vec<String>> = HashMap::new();
    for child in tracker.list_children(epic_key)? {
        existing.entry(child.summary).or_default().push(child.key);
    }
    Ok(existing)
}

/// Returns the epic's key and its existing children, as a count per summary
/// so a summary repeated in the file only matches as many tickets as already
/// exist. Each entry is the keys of the children with that summary.
fn choose_epic(
    project: &str,
    tracker: &dyn IssueTracker,
    prompter: &dyn Prompter,
) -> Result<(String, HashMap<String, Vec<String>>)> {
    let epics = tracker.list_open_epics(project, EPIC_LIMIT)?;
    if epics.len() >= EPIC_LIMIT {
        println!("Showing the {EPIC_LIMIT} newest open epics; older ones are not listed.");
    }

    let labels: Vec<String> = epics
        .iter()
        .map(|epic| format!("{}  {}", epic.key, epic.summary))
        .collect();
    let chosen = if epics.is_empty() {
        println!("No open epics in {project}.");
        None
    } else {
        let mut options = vec![CREATE_EPIC.to_string()];
        options.extend(labels.iter().cloned());
        let answer = prompter.select("Epic to create tickets under", &options)?;
        labels.iter().position(|label| *label == answer)
    };

    match chosen {
        Some(index) => {
            let key = epics[index].key.clone();
            let existing = existing_children(tracker, &key)?;
            Ok((key, existing))
        }
        None => {
            let summary = prompter.input("Epic summary")?;
            let epic = tracker.create_epic(project, &summary, true)?;
            println!("Created epic {} {}", epic.key, epic.url);
            Ok((epic.key, HashMap::new()))
        }
    }
}

fn take_existing(existing: &mut HashMap<String, Vec<String>>, summary: &str) -> Option<String> {
    let keys = existing.get_mut(summary)?;
    (!keys.is_empty()).then(|| keys.remove(0))
}

/// Offer one ticket. Returns true when the user quit.
fn process(
    project: &str,
    tracker: &dyn IssueTracker,
    prompter: &dyn Prompter,
    ticket: &Ticket,
    existing_key: Option<String>,
    report: &mut Report,
) -> Result<bool> {
    let new_ticket = new_ticket(ticket)?;
    print_ticket(ticket, &new_ticket);

    // Something that already exists defaults to Skip, so the safe answer is
    // always the first one offered.
    let options: Vec<String> = match &existing_key {
        Some(key) => {
            println!("(already exists as {key})");
            [SKIP, CREATE_ANYWAY, QUIT]
        }
        None => [CREATE, SKIP, QUIT],
    }
    .iter()
    .map(|s| s.to_string())
    .collect();

    match prompter
        .select(&format!("{}?", ticket.summary), &options)?
        .as_str()
    {
        CREATE | CREATE_ANYWAY => {
            create_with_retry(project, tracker, prompter, ticket, &new_ticket, report)
        }
        SKIP => {
            match existing_key {
                Some(key) => report.existing.push((ticket.summary.clone(), key)),
                None => report.skipped.push(ticket.summary.clone()),
            }
            Ok(false)
        }
        _ => {
            report.not_reached.push(ticket.summary.clone());
            Ok(true)
        }
    }
}

/// Create the ticket, offering Retry / Skip / Quit whenever the tracker
/// refuses. Returns true when the user quit.
fn create_with_retry(
    project: &str,
    tracker: &dyn IssueTracker,
    prompter: &dyn Prompter,
    ticket: &Ticket,
    new_ticket: &NewTicket,
    report: &mut Report,
) -> Result<bool> {
    loop {
        let error = match tracker.create_ticket(project, &report.epic_key, new_ticket) {
            Ok(created) => {
                println!("Created {} {}", created.key, created.url);
                report.created.push((ticket.summary.clone(), created));
                return Ok(false);
            }
            Err(error) => format!("{error:#}"),
        };

        eprintln!("Could not create \"{}\":\n{error}", ticket.summary);
        let options = [RETRY, SKIP, QUIT].map(String::from);
        match prompter.select("What now?", &options)?.as_str() {
            RETRY => continue,
            SKIP => {
                report.failed.push((ticket.summary.clone(), error));
                return Ok(false);
            }
            _ => {
                report.failed.push((ticket.summary.clone(), error));
                return Ok(true);
            }
        }
    }
}

/// Map a validated ticket to what the tracker needs: `fix` is a Bug and
/// everything else a Task, and the commit metadata rides along as a footer so
/// it stays with the ticket.
pub fn new_ticket(ticket: &Ticket) -> Result<NewTicket> {
    let commit_type = ticket
        .meta("Commit-Type")
        .with_context(|| format!("line {}: missing Commit-Type", ticket.line))?;
    let commit_scope = ticket
        .meta("Commit-Scope")
        .with_context(|| format!("line {}: missing Commit-Scope", ticket.line))?;
    if ticket.summary.is_empty() {
        bail!("line {}: empty summary", ticket.line);
    }

    Ok(NewTicket {
        summary: ticket.summary.clone(),
        description: format!(
            "{}\n\nCommit-Type: {commit_type}\nCommit-Scope: {commit_scope}",
            ticket.body
        ),
        kind: if commit_type == "fix" {
            IssueKind::Bug
        } else {
            IssueKind::Task
        },
        assign_to_me: true,
    })
}

fn print_ticket(ticket: &Ticket, new_ticket: &NewTicket) {
    println!(
        "\nTask {} ({:?}): {}\n{}",
        ticket.number, new_ticket.kind, ticket.summary, new_ticket.description
    );
}

fn print_report(report: &Report) {
    println!("\nEpic {}", report.epic_key);
    println!("Created {}:", report.created.len());
    for (summary, created) in &report.created {
        println!("  {}  {}  {}", created.key, created.url, summary);
    }
    if !report.existing.is_empty() {
        println!("Already existed ({}):", report.existing.len());
        for (summary, key) in &report.existing {
            println!("  {key}  {summary}");
        }
    }
    if !report.skipped.is_empty() {
        println!("Skipped ({}):", report.skipped.len());
        for summary in &report.skipped {
            println!("  {summary}");
        }
    }
    if !report.failed.is_empty() {
        println!("Failed ({}):", report.failed.len());
        for (summary, error) in &report.failed {
            println!("  {summary}: {error}");
        }
    }
    if !report.not_reached.is_empty() {
        println!("Not reached ({}):", report.not_reached.len());
        for summary in &report.not_reached {
            println!("  {summary}");
        }
    }
}
