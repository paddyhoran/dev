use anyhow::Result;

/// An issue as `dev tickets` needs to see it: enough to show in the epic
/// picker and to spot a ticket that already exists under an epic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub key: String,
    pub summary: String,
    /// Where the issue can be opened.
    pub url: String,
}

/// What a tracker hands back once it has created something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedIssue {
    pub key: String,
    pub url: String,
}

/// The kinds of ticket `dev tickets` creates. Epics have their own method, so
/// they are not listed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    Task,
    Bug,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTicket {
    pub summary: String,
    pub description: String,
    pub kind: IssueKind,
    pub assign_to_me: bool,
}

/// Abstraction over the issue tracker `dev tickets` creates tickets in. Jira
/// (through `acli`) is the only implementation today, but the command talks
/// only to this trait so another tracker can be added later, and so tests can
/// supply a scripted implementation instead of calling a real service.
pub trait IssueTracker {
    /// Check the tracker can be used at all (tool installed, signed in).
    /// Fails with a message telling the user how to fix it.
    fn preflight(&self) -> Result<()>;

    /// The newest open epics in `project`, at most `limit`, newest first.
    fn list_open_epics(&self, project: &str, limit: usize) -> Result<Vec<Issue>>;

    /// Create an epic in `project`, assigned to the current user when
    /// `assign_to_me` is set.
    fn create_epic(&self, project: &str, summary: &str, assign_to_me: bool)
    -> Result<CreatedIssue>;

    /// The tickets already under `epic_key`.
    fn list_children(&self, epic_key: &str) -> Result<Vec<Issue>>;

    /// Create `ticket` in `project` as a child of `epic_key`.
    fn create_ticket(
        &self,
        project: &str,
        epic_key: &str,
        ticket: &NewTicket,
    ) -> Result<CreatedIssue>;
}
