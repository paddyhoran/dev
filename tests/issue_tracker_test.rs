mod common;

use common::{FakeIssueTracker, TrackerCall};
use dev::issue_tracker::{CreatedIssue, IssueKind, IssueTracker, NewTicket};

fn ticket(summary: &str) -> NewTicket {
    NewTicket {
        summary: summary.to_string(),
        description: "body".to_string(),
        kind: IssueKind::Task,
        assign_to_me: true,
    }
}

fn created(key: &str) -> CreatedIssue {
    CreatedIssue {
        key: key.to_string(),
        url: format!("https://example.atlassian.net/browse/{key}"),
    }
}

#[test]
fn trait_is_usable_as_a_trait_object() {
    let fake = FakeIssueTracker::new();
    let tracker: &dyn IssueTracker = &fake;
    tracker.preflight().unwrap();
}

#[test]
fn records_every_call_in_order() {
    let fake = FakeIssueTracker::new();

    fake.preflight().unwrap();
    fake.list_open_epics("PROJ", 50).unwrap();
    let epic = fake.create_epic("PROJ", "New epic", true).unwrap();
    fake.list_children(&epic.key).unwrap();
    fake.create_ticket("PROJ", &epic.key, &ticket("A")).unwrap();

    assert_eq!(
        *fake.calls.borrow(),
        [
            TrackerCall::Preflight,
            TrackerCall::ListOpenEpics {
                project: "PROJ".into(),
                limit: 50
            },
            TrackerCall::CreateEpic {
                project: "PROJ".into(),
                summary: "New epic".into(),
                assign_to_me: true
            },
            TrackerCall::ListChildren {
                epic_key: "PROJ-1".into()
            },
            TrackerCall::CreateTicket {
                project: "PROJ".into(),
                epic_key: "PROJ-1".into(),
                ticket: ticket("A")
            },
        ]
    );
}

#[test]
fn unscripted_creates_succeed_with_sequential_keys() {
    let fake = FakeIssueTracker::new();

    let first = fake.create_ticket("PROJ", "PROJ-9", &ticket("A")).unwrap();
    let second = fake.create_ticket("PROJ", "PROJ-9", &ticket("B")).unwrap();

    assert_eq!(first.key, "PROJ-1");
    assert_eq!(second.key, "PROJ-2");
    assert_eq!(second.url, "https://example.atlassian.net/browse/PROJ-2");
}

#[test]
fn create_ticket_can_be_scripted_to_fail_then_succeed() {
    let fake = FakeIssueTracker::new();
    fake.script_create_ticket(Ok(created("PROJ-40")));
    fake.script_create_ticket(Err("boom"));

    assert_eq!(
        fake.create_ticket("PROJ", "PROJ-9", &ticket("A"))
            .unwrap()
            .key,
        "PROJ-40"
    );
    let err = fake
        .create_ticket("PROJ", "PROJ-9", &ticket("B"))
        .unwrap_err();
    assert_eq!(err.to_string(), "boom");
    // The script is spent, so the next call falls back to the default.
    assert_eq!(
        fake.create_ticket("PROJ", "PROJ-9", &ticket("B"))
            .unwrap()
            .key,
        "PROJ-1"
    );
    // Failed attempts are recorded too, so retries can be asserted.
    assert_eq!(fake.created_tickets().len(), 3);
}

#[test]
fn create_epic_can_be_scripted() {
    let fake = FakeIssueTracker::new();
    fake.script_create_epic(Err("no permission"));
    fake.script_create_epic(Ok(created("PROJ-7")));

    assert!(fake.create_epic("PROJ", "E", true).is_err());
    assert_eq!(fake.create_epic("PROJ", "E", true).unwrap().key, "PROJ-7");
}

#[test]
fn reads_return_what_was_set_up() {
    let fake = FakeIssueTracker::new()
        .with_epics(&[("PROJ-2", "Newer"), ("PROJ-1", "Older")])
        .with_children(&[("PROJ-3", "Existing ticket")]);

    let epics = fake.list_open_epics("PROJ", 50).unwrap();
    assert_eq!(epics[0].key, "PROJ-2");
    assert_eq!(epics[1].summary, "Older");
    assert_eq!(
        fake.list_children("PROJ-2").unwrap()[0].summary,
        "Existing ticket"
    );
}

#[test]
fn reads_and_preflight_can_fail() {
    let fake = FakeIssueTracker::new()
        .failing_preflight("run `acli jira auth login`")
        .failing_list_epics("search failed")
        .failing_list_children("children failed");

    assert!(
        fake.preflight()
            .unwrap_err()
            .to_string()
            .contains("auth login")
    );
    assert!(fake.list_open_epics("PROJ", 50).is_err());
    assert!(fake.list_children("PROJ-1").is_err());
}
