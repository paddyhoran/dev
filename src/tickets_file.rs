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
//! This module only recovers the structure. Whether the file is *valid*
//! (required metadata, numbering, empty bodies) is checked separately, so the
//! parsed model keeps the raw facts that check needs: every metadata line as
//! written, and every line number.

use thiserror::Error;

#[derive(Debug, PartialEq, Eq)]
pub struct TicketFile {
    /// Tickets that appear before any `##` phase heading.
    pub unphased: Vec<Ticket>,
    pub phases: Vec<Phase>,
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

#[derive(Debug, Error, PartialEq, Eq)]
#[error("line {line}: {message}")]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

pub fn parse(text: &str) -> Result<TicketFile, ParseError> {
    let lines: Vec<&str> = text.lines().collect();
    let mut file = TicketFile {
        unphased: Vec::new(),
        phases: Vec::new(),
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
            let (ticket, next) = parse_ticket(&lines, i, heading)?;
            match file.phases.last_mut() {
                Some(phase) => phase.tickets.push(ticket),
                None => file.unphased.push(ticket),
            }
            i = next;
        } else {
            i += 1;
        }
    }

    Ok(file)
}

/// Parse the ticket whose `###` heading is `lines[start]`. Returns the ticket
/// and the index of the line that ended it (the next heading, or the end).
fn parse_ticket(
    lines: &[&str],
    start: usize,
    heading: &str,
) -> Result<(Ticket, usize), ParseError> {
    let (number, summary) = parse_task_heading(heading).ok_or_else(|| ParseError {
        line: start + 1,
        message: format!("expected `### Task N: <summary>`, found `### {heading}`"),
    })?;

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
    let mut fence: Option<&str> = None;
    while i < lines.len() {
        fence = track_fence(fence, lines[i]);
        if fence.is_none() && (lines[i].starts_with("## ") || lines[i].starts_with("### ")) {
            break;
        }
        i += 1;
    }

    let body = lines[body_start..i].join("\n").trim().to_string();
    let ticket = Ticket {
        number,
        summary,
        metadata,
        body,
        line: start + 1,
    };
    Ok((ticket, i))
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

    #[test]
    fn parses_phases_tickets_metadata_and_body() {
        let file = parse(
            "# Title\n\nignored\n\n## Phase 1\n\n### Task 1: First\n\nCommit-Type: feat\nCommit-Scope: cli\n\nBody one.\n\nMore.\n\n### Task 2: Second\n\nCommit-Type: fix\nCommit-Scope: git\n\nBody two.\n\n## Phase 2\n\n### Task 1: Third\n\nCommit-Type: docs\nCommit-Scope: cli\n\nBody three.\n",
        )
        .unwrap();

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
    }

    #[test]
    fn headings_inside_code_fences_do_not_split() {
        let file = parse(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\n```\n## not a phase\n### Task 2: not a ticket\n```\n\nafter\n",
        )
        .unwrap();
        assert_eq!(file.phases.len(), 1);
        assert_eq!(file.phases[0].tickets.len(), 1);
        assert!(file.phases[0].tickets[0].body.contains("### Task 2"));
        assert!(file.phases[0].tickets[0].body.ends_with("after"));
    }

    #[test]
    fn four_hash_headings_stay_in_the_body() {
        let file = parse(
            "## P\n\n### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\n#### Sub\n\ntext\n",
        )
        .unwrap();
        assert_eq!(file.phases[0].tickets[0].body, "#### Sub\n\ntext");
    }

    #[test]
    fn ticket_before_any_phase_is_kept_apart() {
        let file =
            parse("### Task 1: A\n\nCommit-Type: feat\nCommit-Scope: cli\n\nbody\n").unwrap();
        assert!(file.phases.is_empty());
        assert_eq!(file.unphased.len(), 1);
    }

    #[test]
    fn missing_metadata_is_left_for_validation() {
        let file = parse("## P\n\n### Task 1: A\n\nJust a body.\n").unwrap();
        let ticket = &file.phases[0].tickets[0];
        assert!(ticket.metadata.is_empty());
        assert_eq!(ticket.body, "Just a body.");
    }

    #[test]
    fn unknown_metadata_keys_are_kept() {
        let file =
            parse("## P\n\n### Task 1: A\n\nCommit-Type: feat\nPriority: high\n\nbody\n").unwrap();
        let ticket = &file.phases[0].tickets[0];
        assert_eq!(ticket.meta("Priority"), Some("high"));
        assert_eq!(ticket.body, "body");
    }

    #[test]
    fn prose_with_a_colon_is_not_metadata() {
        let file = parse("## P\n\n### Task 1: A\n\nSee http://x and: this.\n").unwrap();
        assert!(file.phases[0].tickets[0].metadata.is_empty());
    }

    #[test]
    fn windows_line_endings_parse() {
        let file = parse("## P\r\n\r\n### Task 1: A\r\n\r\nCommit-Type: feat\r\nCommit-Scope: cli\r\n\r\nbody\r\n")
            .unwrap();
        let ticket = &file.phases[0].tickets[0];
        assert_eq!(ticket.meta("Commit-Scope"), Some("cli"));
        assert_eq!(ticket.body, "body");
    }

    #[test]
    fn heading_that_is_not_a_task_is_an_error() {
        let err = parse("## P\n\n### Notes\n").unwrap_err();
        assert_eq!(err.line, 3);
        assert!(err.message.contains("Task N"), "{err}");
    }
}
