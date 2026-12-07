//! Reads the Markdown file `dev tickets` consumes into phases and tickets.
//!
//! ```text
//! # Title                       <- ignored
//! ## Phase 1                    <- starts a phase
//! ### Task 1: Summary text      <- starts a ticket
//!
//! Commit-Type: feat             <- metadata block, ends at the first blank line
//! Commit-Scope: cli
//!
//! Body, up to the next `##` or `###` heading.
//! ```
//!
//! `parse` only recovers the structure and keeps the raw facts validation
//! needs: every metadata line as written, and every line number. `validate`
//! then checks the rules (required metadata, numbering, empty bodies) and
//! reports every problem at once rather than stopping at the first.

use thiserror::Error;

#[derive(Debug, PartialEq, Eq)]
pub struct TicketFile {
    /// Tickets that appear before any `##` phase heading.
    pub unphased: Vec<Ticket>,
    pub phases: Vec<Phase>,
    /// `###` headings that are not `Task N: <summary>`. Their sections are
    /// skipped, and `validate` reports them with the other problems.
    pub malformed: Vec<ParseError>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Phase {
    pub name: String,
    pub line: usize,
    pub tickets: Vec<Ticket>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ticket {
    /// The `N` of `### Task N: ...`.
    pub number: u32,
    pub summary: String,
    pub metadata: Vec<MetaLine>,
    pub body: String,
    /// 1-based line of the `###` heading.
    pub line: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MetaLine {
    pub key: String,
    pub value: String,
    pub line: usize,
}

impl Ticket {
    pub fn meta(&self, key: &str) -> Option<&str> {
        self.metadata
            .iter()
            .find(|m| m.key == key)
            .map(|m| m.value.as_str())
    }
}

#[derive(Debug, Clone, Error, PartialEq, Eq)]
#[error("line {line}: {message}")]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

const REQUIRED_META: [&str; 2] = ["Commit-Type", "Commit-Scope"];

/// Parse `text` and check it, returning every problem found (sorted by line)
/// if there is any.
pub fn parse_and_validate(text: &str) -> Result<TicketFile, Vec<ParseError>> {
    let file = parse(text);
    let errors = validate(&file);
    if errors.is_empty() {
        Ok(file)
    } else {
        Err(errors)
    }
}

pub fn parse(text: &str) -> TicketFile {
    let lines: Vec<&str> = text.lines().collect();
    let mut file = TicketFile {
        unphased: Vec::new(),
        phases: Vec::new(),
        malformed: Vec::new(),
    };
    let mut fence: Option<&str> = None;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        fence = track_fence(fence, line);
        if fence.is_some() {
            i += 1;
            continue;
        }

        if let Some(name) = line.strip_prefix("## ") {
            file.phases.push(Phase {
                name: name.trim().to_string(),
                line: i + 1,
                tickets: Vec::new(),
            });
            i += 1;
        } else if let Some(heading) = line.strip_prefix("### ") {
            match parse_task_heading(heading) {
                Some((number, summary)) => {
                    let (ticket, next) = parse_ticket(&lines, i, number, summary);
                    match file.phases.last_mut() {
                        Some(phase) => phase.tickets.push(ticket),
                        None => file.unphased.push(ticket),
                    }
                    i = next;
                }
                None => {
                    file.malformed.push(ParseError {
                        line: i + 1,
                        message: format!("expected `### Task N: <summary>`, found `### {heading}`"),
                    });
                    i = section_end(&lines, i + 1);
                }
            }
        } else {
            i += 1;
        }
    }

    file
}

/// Parse the ticket whose `###` heading is `lines[start]`. Returns the ticket
/// and the index of the line that ended it (the next heading, or the end).
fn parse_ticket(lines: &[&str], start: usize, number: u32, summary: String) -> (Ticket, usize) {
    let mut i = start + 1;
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }

    let mut metadata = Vec::new();
    while i < lines.len() {
        match parse_meta_line(lines[i]) {
            Some((key, value)) => metadata.push(MetaLine {
                key,
                value,
                line: i + 1,
            }),
            None => break,
        }
        i += 1;
    }

    let body_start = i;
    let end = section_end(lines, body_start);
    let body = lines[body_start..end].join("\n").trim().to_string();
    let ticket = Ticket {
        number,
        summary,
        metadata,
        body,
        line: start + 1,
    };
    (ticket, end)
}

/// Index of the next `##` or `###` heading at or after `from`, outside any
/// fenced code block, or the end of the file.
fn section_end(lines: &[&str], from: usize) -> usize {
    let mut fence: Option<&str> = None;
    for (i, line) in lines.iter().enumerate().skip(from) {
        fence = track_fence(fence, line);
        if fence.is_none() && (line.starts_with("## ") || line.starts_with("### ")) {
            return i;
        }
    }
    lines.len()
}

/// Check the rules `dev tickets` relies on, returning every problem sorted by
/// line. Duplicate summaries are allowed.
pub fn validate(file: &TicketFile) -> Vec<ParseError> {
    let mut errors = file.malformed.clone();

    for ticket in &file.unphased {
        errors.push(ParseError {
            line: ticket.line,
            message: "task appears before any `## Phase` heading".to_string(),
        });
        check_ticket(ticket, &mut errors);
    }

    for phase in &file.phases {
        // `## Task 1: ...` is a task written one heading level too high, so
        // it parses as an empty phase. Say so rather than silently skipping it.
        if parse_task_heading(&phase.name).is_some() {
            errors.push(ParseError {
                line: phase.line,
                message: format!(
                    "`## {}` looks like a task; tasks use `### Task N: <summary>` under a `## Phase` heading",
                    phase.name
                ),
            });
        }
        for (index, ticket) in phase.tickets.iter().enumerate() {
            let expected = index as u32 + 1;
            if ticket.number != expected {
                errors.push(ParseError {
                    line: ticket.line,
                    message: format!(
                        "expected Task {expected} in `{}`, found Task {}",
                        phase.name, ticket.number
                    ),
                });
            }
            check_ticket(ticket, &mut errors);
        }
    }

    let task_count =
        file.unphased.len() + file.phases.iter().map(|p| p.tickets.len()).sum::<usize>();
    if task_count == 0 && file.malformed.is_empty() {
        errors.push(ParseError {
            line: 1,
            message: "no tasks found; expected `### Task N: <summary>` under `## Phase` headings"
                .to_string(),
        });
    }

    errors.sort_by_key(|e| e.line);
    errors
}

fn check_ticket(ticket: &Ticket, errors: &mut Vec<ParseError>) {
    let mut error = |line: usize, message: String| errors.push(ParseError { line, message });

    if ticket.summary.is_empty() {
        error(ticket.line, "task has an empty summary".to_string());
    }

    let mut seen: Vec<&str> = Vec::new();
    for meta in &ticket.metadata {
        if !REQUIRED_META.contains(&meta.key.as_str()) {
            error(
                meta.line,
                format!(
                    "unknown metadata key `{}` (allowed: {})",
                    meta.key,
                    REQUIRED_META.join(", ")
                ),
            );
        } else if seen.contains(&meta.key.as_str()) {
            error(meta.line, format!("duplicate metadata key `{}`", meta.key));
        } else if meta.value.is_empty() {
            error(meta.line, format!("`{}` has no value", meta.key));
        }
        seen.push(&meta.key);
    }
    for key in REQUIRED_META {
        if !seen.contains(&key) {
            error(
                ticket.line,
                format!("task is missing required `{key}` metadata"),
            );
        }
    }

    if ticket.body.is_empty() {
        error(ticket.line, "task has an empty body".to_string());
    }
}

fn parse_task_heading(heading: &str) -> Option<(u32, String)> {
    let rest = heading.strip_prefix("Task ")?;
    let (number, summary) = rest.split_once(':')?;
    Some((number.trim().parse().ok()?, summary.trim().to_string()))
}

/// `Key: value`, where the key is letters and hyphens. A lone `Key:` with no
/// value counts, so a metadata line with a missing value is still seen.
fn parse_meta_line(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once(':')?;
    let is_key = key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    (is_key && (value.is_empty() || value.starts_with(' ')))
        .then(|| (key.to_string(), value.trim().to_string()))
}

/// Update the fenced-code-block state for `line`. A fence opens with three or
/// more backticks or tildes and closes on the same marker.
fn track_fence<'a>(open: Option<&'a str>, line: &'a str) -> Option<&'a str> {
    let trimmed = line.trim_start();
    let marker = if trimmed.starts_with("```") {
        "```"
    } else if trimmed.starts_with("~~~") {
        "~~~"
    } else {
        return open;
    };
    match open {
        Some(current) if current == marker => None,
        Some(current) => Some(current),
        None => Some(marker),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n";

    /// Messages of every error `text` produces, as `(line, message)`.
    fn errors(text: &str) -> Vec<(usize, String)> {
        validate(&parse(text))
            .into_iter()
            .map(|e| (e.line, e.message))
            .collect()
    }

    fn only_error(text: &str) -> (usize, String) {
        let mut found = errors(text);
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    }

    #[test]
    fn parses_phases_tickets_metadata_and_body() {
        let file = parse(
            "# Title\n\nignored\n\n## Phase 1\n\n### Task 1: First\n\nCommit-Type: feat\nCommit-Scope: cli\n\nBody one.\n\nMore.\n\n### Task 2: Second\n\nCommit-Type: fix\nCommit-Scope: git\n\nBody two.\n\n## Phase 2\n\n### Task 1: Third\n\nCommit-Type: docs\nCommit-Scope: cli\n\nBody three.\n",
        );

        assert!(file.unphased.is_empty());
        assert_eq!(file.phases.len(), 2);
        assert_eq!(file.phases[0].name, "Phase 1");
        assert_eq!(file.phases[0].line, 5);
        let first = &file.phases[0].tickets[0];
        assert_eq!((first.number, first.summary.as_str()), (1, "First"));
        assert_eq!(first.line, 7);
        assert_eq!(first.meta("Commit-Type"), Some("feat"));
        assert_eq!(first.meta("Commit-Scope"), Some("cli"));
        assert_eq!(first.metadata[0].line, 9);
        assert_eq!(first.body, "Body one.\n\nMore.");
        assert_eq!(file.phases[0].tickets[1].body, "Body two.");
        assert_eq!(file.phases[1].tickets[0].number, 1);
        assert!(validate(&file).is_empty());
    }

    #[test]
    fn headings_inside_code_fences_do_not_split() {
        let file = parse(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\n```\n## not a phase\n### Task 2: not a ticket\n```\n\nafter\n",
        );
        assert_eq!(file.phases.len(), 1);
        assert_eq!(file.phases[0].tickets.len(), 1);
        assert!(file.phases[0].tickets[0].body.contains("### Task 2"));
        assert!(file.phases[0].tickets[0].body.ends_with("after"));
        assert!(validate(&file).is_empty());
    }

    #[test]
    fn four_hash_headings_stay_in_the_body() {
        let file = parse(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\n#### Sub\n\ntext\n",
        );
        assert_eq!(file.phases[0].tickets[0].body, "#### Sub\n\ntext");
    }

    #[test]
    fn prose_with_a_colon_is_not_metadata() {
        let file = parse("## P\n\n### Task 1: A\n\nSee http://x and: this.\n");
        assert!(file.phases[0].tickets[0].metadata.is_empty());
    }

    #[test]
    fn windows_line_endings_parse() {
        let file = parse(
            "## P\r\n\r\n### Task 1: A\r\n\r\nCommit-Type: feat\r\nCommit-Scope: cli\r\n\r\nbody\r\n",
        );
        let ticket = &file.phases[0].tickets[0];
        assert_eq!(ticket.meta("Commit-Scope"), Some("cli"));
        assert_eq!(ticket.body, "body");
        assert!(validate(&file).is_empty());
    }

    #[test]
    fn good_file_has_no_errors() {
        assert!(parse_and_validate(GOOD).is_ok());
    }

    #[test]
    fn ticket_before_any_phase_is_an_error() {
        let (line, message) =
            only_error("### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n");
        assert_eq!(line, 1);
        assert!(message.contains("before any `## Phase`"), "{message}");
    }

    #[test]
    fn heading_that_is_not_a_task_is_an_error() {
        let (line, message) = only_error("## P\n\n### Notes\n\nsome text\n");
        assert_eq!(line, 3);
        assert!(message.contains("Task N"), "{message}");
    }

    #[test]
    fn non_sequential_numbers_are_errors() {
        let text = "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n\n### Task 3: B\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n\n## Q\n\n### Task 2: C\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n";
        let found = errors(text);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].0, 10);
        assert!(found[0].1.contains("expected Task 2"), "{}", found[0].1);
        assert_eq!(found[1].0, 19);
        assert!(found[1].1.contains("expected Task 1"), "{}", found[1].1);
    }

    #[test]
    fn numbering_restarts_in_each_phase() {
        let text = format!(
            "{GOOD}\n## Q\n\n### Task 1: B\n\nCommit-Type: fix\nCommit-Scope: cli\n\nbody\n"
        );
        assert!(parse_and_validate(&text).is_ok());
    }

    #[test]
    fn missing_metadata_is_reported_per_key() {
        let found = errors("## P\n\n### Task 1: A\n\nJust a body.\n");
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|(line, _)| *line == 3));
        assert!(found[0].1.contains("Commit-Type"), "{}", found[0].1);
        assert!(found[1].1.contains("Commit-Scope"), "{}", found[1].1);
    }

    #[test]
    fn one_missing_key_is_reported() {
        let (line, message) = only_error("## P\n\n### Task 1: A\n\nCommit-Type: feat\n\nbody\n");
        assert_eq!(line, 3);
        assert!(message.contains("Commit-Scope"), "{message}");
    }

    #[test]
    fn unknown_metadata_key_is_an_error_on_its_own_line() {
        let (line, message) = only_error(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\nPriority: high\n\nbody\n",
        );
        assert_eq!(line, 7);
        assert!(
            message.contains("unknown metadata key `Priority`"),
            "{message}"
        );
    }

    #[test]
    fn misspelled_key_is_unknown_and_leaves_the_real_one_missing() {
        let found =
            errors("## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scop: cli\n\nbody\n");
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0].1.contains("missing required `Commit-Scope`"),
            "{}",
            found[0].1
        );
        assert!(
            found[1].1.contains("unknown metadata key `Commit-Scop`"),
            "{}",
            found[1].1
        );
    }

    #[test]
    fn duplicate_and_blank_metadata_are_errors() {
        let found = errors(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Type: fix\nCommit-Scope:\n\nbody\n",
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].0, 6);
        assert!(found[0].1.contains("duplicate"), "{}", found[0].1);
        assert_eq!(found[1].0, 7);
        assert!(found[1].1.contains("no value"), "{}", found[1].1);
    }

    #[test]
    fn empty_summary_is_an_error() {
        let (line, message) =
            only_error("## P\n\n### Task 1:\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n");
        assert_eq!(line, 3);
        assert!(message.contains("empty summary"), "{message}");
    }

    #[test]
    fn empty_body_is_an_error() {
        let (line, message) =
            only_error("## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n");
        assert_eq!(line, 3);
        assert!(message.contains("empty body"), "{message}");
    }

    #[test]
    fn duplicate_summaries_are_allowed() {
        let text =
            format!("{GOOD}\n### Task 2: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n");
        assert!(parse_and_validate(&text).is_ok());
    }

    #[test]
    fn several_errors_are_reported_together_in_line_order() {
        let text = "### Task 1: Early\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n\n## P\n\n### Notes\n\nx\n\n### Task 2: B\n\nCommit-Type: feat\n\n";
        let errors = parse_and_validate(text).unwrap_err();
        let lines: Vec<usize> = errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, [1, 10, 14, 14, 14], "{errors:?}");
    }

    #[test]
    fn a_task_written_as_a_phase_heading_is_an_error_not_silently_skipped() {
        let text = "# Follow Ups\n\n## Phase 1\n\n## Task 1: Broken\n\nCommit-Type: fix\nCommit-Scope: cli\n\nbody\n";
        let found = errors(text);
        assert!(
            found
                .iter()
                .any(|(line, m)| *line == 5 && m.contains("looks like a task")),
            "{found:?}"
        );
        assert!(
            found.iter().any(|(_, m)| m.contains("no tasks found")),
            "{found:?}"
        );
    }

    #[test]
    fn a_file_with_no_tasks_is_an_error() {
        assert_eq!(
            errors("# Title\n\n## Phase 1\n"),
            [(
                1,
                "no tasks found; expected `### Task N: <summary>` under `## Phase` headings"
                    .to_string()
            )]
        );
        assert!(errors("").iter().any(|(_, m)| m.contains("no tasks found")));
    }

    #[test]
    fn a_file_with_only_malformed_headings_reports_those_not_no_tasks() {
        let found = errors("## P\n\n### Notes\n\ntext\n");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].1.contains("expected `### Task N:"));
    }
}
