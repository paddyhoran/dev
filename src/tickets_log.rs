//! Reads back the `<name> Tickets.md` log that `dev tickets` leaves beside a
//! tickets file (see `commands::tickets::render_log`), so a later command can
//! match each task to its ticket by phase and task number.

/// One task's row in the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    /// The phase heading, as written in the tickets file.
    pub phase: String,
    /// The `N` of `### Task N: ...`.
    pub number: u32,
    /// `created`, `existing`, `skipped`, `failed` or `not reached`.
    pub status: String,
    /// Where the ticket can be opened. Only present for `created` and
    /// `existing` rows that have one: for `failed` the column holds the error.
    pub url: Option<String>,
}

/// Every task row in `text`, in log order. Anything that is not a phase
/// heading or a task row (the title, the `Epic:` line, table headers) is
/// ignored.
pub fn parse(text: &str) -> Vec<LogRow> {
    let mut rows = Vec::new();
    let mut phase: Option<&str> = None;

    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            phase = Some(name.trim());
        } else if line.starts_with('|')
            && let Some(phase) = phase
            && let Some(row) = parse_row(phase, line)
        {
            rows.push(row);
        }
    }
    rows
}

/// `| 1 | Summary | created | PROJ-10 | https://... |`. The header and
/// separator rows have no task number in the first cell, so they are skipped.
fn parse_row(phase: &str, line: &str) -> Option<LogRow> {
    let cells = split_cells(line);
    let [number, _summary, status, _key, url] = cells.as_slice() else {
        return None;
    };
    let number: u32 = number.parse().ok()?;
    let has_ticket = matches!(status.as_str(), "created" | "existing");
    Some(LogRow {
        phase: phase.to_string(),
        number,
        status: status.clone(),
        url: (has_ticket && !url.is_empty()).then(|| url.clone()),
    })
}

/// The trimmed cells of a table row. `\|` is an escaped pipe inside a cell.
fn split_cells(line: &str) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                cells.last_mut().unwrap().push('|');
            }
            '|' => cells.push(String::new()),
            _ => cells.last_mut().unwrap().push(c),
        }
    }
    // The row starts and ends with `|`, so the first and last pieces are empty.
    let inner = cells.len().saturating_sub(1);
    cells
        .into_iter()
        .take(inner)
        .skip(1)
        .map(|cell| cell.trim().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_read_with_their_phase_and_number() {
        let log = "# Tickets for Tasks.md\n\nEpic: PROJ-9\n\n## Phase 1 - First\n\n\
            | Task | Summary | Status | Ticket | URL / Error |\n\
            |------|---------|--------|--------|-------------|\n\
            | 1 | A | created | PROJ-10 | https://jira/PROJ-10 |\n\
            | 2 | B | existing | PROJ-3 | https://jira/PROJ-3 |\n\n\
            ## Phase 2\n\n| Task | Summary | Status | Ticket | URL / Error |\n\
            |---|---|---|---|---|\n| 1 | C | skipped |  |  |\n";

        let rows = parse(log);

        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0],
            LogRow {
                phase: "Phase 1 - First".into(),
                number: 1,
                status: "created".into(),
                url: Some("https://jira/PROJ-10".into())
            }
        );
        assert_eq!(rows[1].url.as_deref(), Some("https://jira/PROJ-3"));
        assert_eq!((rows[2].phase.as_str(), rows[2].number), ("Phase 2", 1));
        assert_eq!(rows[2].url, None);
    }

    #[test]
    fn a_failed_rows_error_text_is_not_a_url() {
        let rows = parse("## P\n\n| 1 | A | failed |  | bad field |\n");
        assert_eq!(rows[0].status, "failed");
        assert_eq!(rows[0].url, None);
    }

    #[test]
    fn a_created_row_without_a_url_has_none() {
        let rows = parse("## P\n\n| 1 | A | existing | PROJ-3 |  |\n");
        assert_eq!(rows[0].url, None);
    }

    #[test]
    fn an_escaped_pipe_does_not_split_a_cell() {
        let rows = parse("## P\n\n| 1 | a \\| b | created | K-1 | https://x/K-1 |\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].url.as_deref(), Some("https://x/K-1"));
    }

    #[test]
    fn rows_before_any_phase_are_ignored() {
        assert!(parse("| 1 | A | created | K-1 | https://x |\n").is_empty());
    }
}
