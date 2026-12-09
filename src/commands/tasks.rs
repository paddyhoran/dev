use crate::commands::tickets::log_path;
use crate::tickets_file::{self, Ticket};
use crate::tickets_log::{self, LogRow};
use anyhow::{Context, Result, bail};
use std::path::Path;

/// The metadata key `dev tasks update` adds to a task.
const TICKET_KEY: &str = "Ticket";

/// `dev tasks update <path>`: record each ticket's URL in the tasks file, from
/// the `<name> Tickets.md` log `dev tickets` left beside it.
pub fn update(path: &Path) -> Result<()> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("could not read {}", path.display()))?;
    let log_file = log_path(path);
    let log = std::fs::read_to_string(&log_file).with_context(|| {
        format!(
            "could not read {}; run `dev tickets {}` first",
            log_file.display(),
            path.display()
        )
    })?;

    let updated = match apply_urls(&text, &tickets_log::parse(&log)) {
        Ok(updated) => updated,
        Err(errors) => {
            for error in &errors {
                eprintln!("{}: {error}", path.display());
            }
            bail!(
                "{} problem(s) found; {} was not changed",
                errors.len(),
                path.display()
            );
        }
    };

    for note in &updated.skipped {
        println!("Skipped {note}");
    }
    for label in &updated.changed {
        println!("Updated {label}");
    }
    if updated.changed.is_empty() {
        println!("Nothing to update in {}", path.display());
        return Ok(());
    }
    std::fs::write(path, &updated.text)
        .with_context(|| format!("could not write {}", path.display()))?;
    println!(
        "Updated {} task(s) in {}",
        updated.changed.len(),
        path.display()
    );
    Ok(())
}

/// What `apply_urls` did to a tasks file.
#[derive(Debug, PartialEq, Eq)]
pub struct Updated {
    /// The new text of the file.
    pub text: String,
    /// `Task N in "<phase>": Ticket: <url>` for each task given a line.
    pub changed: Vec<String>,
    /// `Task N in "<phase>": <why>` for each log row with no ticket to record.
    pub skipped: Vec<String>,
}

/// Add a `Ticket: <url>` line to every task of `text` that the log gives a URL
/// for, right after the task's last metadata line. Everything else in the text
/// is kept exactly as written. If any row cannot be applied, nothing is
/// returned but the problems, so a file is never left half updated.
pub fn apply_urls(text: &str, rows: &[LogRow]) -> Result<Updated, Vec<String>> {
    // `parse`, not `parse_and_validate`: a file that already has `Ticket:`
    // lines is rejected by validation, but is exactly what a re-run reads.
    let file = tickets_file::parse(text);
    let mut errors = Vec::new();
    let mut skipped = Vec::new();
    let mut changed = Vec::new();
    // `(index of the line to insert after, new line)`.
    let mut insertions: Vec<(usize, String)> = Vec::new();

    for row in rows {
        let label = format!("Task {} in \"{}\"", row.number, row.phase);
        let Some(url) = &row.url else {
            skipped.push(format!("{label}: no ticket in the log ({})", row.status));
            continue;
        };

        let phases: Vec<_> = file.phases.iter().filter(|p| p.name == row.phase).collect();
        let ticket = match phases.as_slice() {
            [] => {
                errors.push(format!("{label}: no phase with that name in the file"));
                continue;
            }
            [phase] => phase.tickets.iter().find(|t| t.number == row.number),
            _ => {
                errors.push(format!("{label}: the phase name appears more than once"));
                continue;
            }
        };
        let Some(ticket) = ticket else {
            errors.push(format!("{label}: no such task in the phase"));
            continue;
        };

        match ticket.meta(TICKET_KEY) {
            Some(existing) if existing == url => continue,
            Some(existing) => errors.push(format!(
                "{label}: already has `{TICKET_KEY}: {existing}`, but the log says {url}"
            )),
            None => match last_metadata_line(ticket) {
                Some(line) => {
                    insertions.push((line, format!("{TICKET_KEY}: {url}")));
                    changed.push(format!("{label}: {TICKET_KEY}: {url}"));
                }
                None => errors.push(format!("{label}: the task has no metadata to add to")),
            },
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Updated {
        text: insert_lines(text, insertions),
        changed,
        skipped,
    })
}

/// The 1-based line number of the task's last metadata line.
fn last_metadata_line(ticket: &Ticket) -> Option<usize> {
    ticket.metadata.iter().map(|m| m.line).max()
}

/// Insert each `(after line, text)` into `text`, matching the line ending of
/// the line it follows. Lines are kept with their own endings, so the rest of
/// the file, including a missing final newline, is untouched.
fn insert_lines(text: &str, mut insertions: Vec<(usize, String)>) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    // From the bottom up, so earlier line numbers stay valid.
    insertions.sort_by_key(|(line, _)| std::cmp::Reverse(*line));
    for (after, new) in insertions {
        let previous = &mut lines[after - 1];
        let eol = if previous.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        if previous.ends_with('\n') {
            lines.insert(after, format!("{new}{eol}"));
        } else {
            // The last line of a file with no final newline.
            previous.push_str(eol);
            lines.insert(after, new);
        }
    }
    lines.concat()
}
