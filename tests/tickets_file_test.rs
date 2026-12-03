use dev::tickets_file::{parse, parse_and_validate};

fn example() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/example_tickets_files/Follow Ups.md"
    );
    std::fs::read_to_string(path).expect("read example tickets file")
}

#[test]
fn example_file_parses_into_expected_phases() {
    let file = parse(&example());

    assert!(file.unphased.is_empty());
    let shape: Vec<(&str, usize)> = file
        .phases
        .iter()
        .map(|p| (p.name.as_str(), p.tickets.len()))
        .collect();
    assert_eq!(
        shape,
        [
            ("Phase 1", 13),
            ("Phase 2", 8),
            ("Phase 3", 8),
            ("Phase 4", 14)
        ]
    );

    for phase in &file.phases {
        for (index, ticket) in phase.tickets.iter().enumerate() {
            assert_eq!(ticket.number as usize, index + 1, "{}", ticket.summary);
            assert!(!ticket.summary.is_empty());
            assert!(ticket.meta("Commit-Type").is_some(), "{}", ticket.summary);
            assert!(ticket.meta("Commit-Scope").is_some(), "{}", ticket.summary);
            assert_eq!(ticket.metadata.len(), 2, "{}", ticket.summary);
            assert!(!ticket.body.is_empty(), "{}", ticket.summary);
        }
    }
}

#[test]
fn example_file_first_ticket_is_read_correctly() {
    let file = parse(&example());
    let ticket = &file.phases[0].tickets[0];

    assert_eq!(
        ticket.summary,
        "Cannot upload results to Google Sheets from the CLI"
    );
    assert_eq!(ticket.meta("Commit-Type"), Some("feat"));
    assert_eq!(ticket.meta("Commit-Scope"), Some("cli"));
    assert!(ticket.body.starts_with("Add `results export-sheets`"));
    assert!(ticket.body.ends_with("because of the OAuth\ninteraction."));
}

#[test]
fn example_file_keeps_multiline_bodies_with_bullets() {
    let file = parse(&example());
    let ticket = &file.phases[2].tickets[3];

    assert_eq!(ticket.summary, "Validation has gaps");
    assert!(ticket.body.contains("\n- `sub_state_allocation`"));
}

#[test]
fn example_file_is_valid() {
    let file = parse_and_validate(&example()).unwrap();
    assert_eq!(file.phases.len(), 4);
}
