use crate::issue_tracker::{CreatedIssue, Issue, IssueKind, IssueTracker, NewTicket};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use std::cell::RefCell;
use std::io::Write;
use std::process::Command;

/// `IssueTracker` backed by Atlassian's official CLI, `acli`. Shells out the
/// way `rex` and `cog` are driven, so there is no Jira client library and
/// `acli` keeps owning authentication.
pub struct JiraTracker {
    binary: String,
    /// Host of the Jira site (`example.atlassian.net`), learned from `acli`
    /// so created issues can be linked to.
    site: RefCell<Option<String>>,
}

impl JiraTracker {
    pub fn new() -> Self {
        Self::with_binary("acli")
    }

    /// Use a different executable, e.g. a script standing in for `acli`.
    pub fn with_binary(binary: &str) -> Self {
        Self {
            binary: binary.to_string(),
            site: RefCell::new(None),
        }
    }

    fn acli(&self, args: &[&str]) -> Result<String> {
        let output = Command::new(&self.binary)
            .args(args)
            .output()
            .with_context(|| {
                format!(
                    "could not run `{}`; install it with `brew install acli`",
                    self.binary
                )
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let message = if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            };
            bail!("acli {} failed: {message}", args.join(" "));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn search(&self, jql: &str, limit: Option<usize>) -> Result<Vec<Issue>> {
        let mut args = vec![
            "jira",
            "workitem",
            "search",
            "--jql",
            jql,
            "--fields",
            "key,summary",
            "--json",
        ];
        let limit = limit.map(|n| n.to_string());
        match &limit {
            Some(n) => args.extend(["--limit", n]),
            None => args.push("--paginate"),
        }
        let output = self.acli(&args)?;
        parse_search(&output, &self.site()?)
    }

    fn site(&self) -> Result<String> {
        if let Some(site) = self.site.borrow().as_ref() {
            return Ok(site.clone());
        }
        let site = parse_site(&self.acli(&["jira", "auth", "status"])?)
            .ok_or_else(|| anyhow!("could not find the Jira site in `acli jira auth status`"))?;
        *self.site.borrow_mut() = Some(site.clone());
        Ok(site)
    }

    fn create(&self, args: &[&str]) -> Result<CreatedIssue> {
        let mut full = vec!["jira", "workitem", "create", "--json"];
        full.extend(args);
        let key = parse_created_key(&self.acli(&full)?)?;
        Ok(CreatedIssue {
            url: format!("https://{}/browse/{key}", self.site()?),
            key,
        })
    }
}

impl Default for JiraTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl IssueTracker for JiraTracker {
    fn preflight(&self) -> Result<()> {
        self.acli(&["--version"])?;
        self.acli(&["jira", "auth", "status"])
            .context("not signed in to Jira; run `acli jira auth login`")?;
        Ok(())
    }

    fn list_open_epics(&self, project: &str, limit: usize) -> Result<Vec<Issue>> {
        check_identifier(project)?;
        self.search(
            &format!(
                "project = \"{project}\" AND issuetype = Epic AND statusCategory != Done \
                 ORDER BY created DESC"
            ),
            Some(limit),
        )
    }

    fn create_epic(
        &self,
        project: &str,
        summary: &str,
        assign_to_me: bool,
    ) -> Result<CreatedIssue> {
        let mut args = vec!["--project", project, "--type", "Epic", "--summary", summary];
        if assign_to_me {
            args.extend(["--assignee", "@me"]);
        }
        self.create(&args)
    }

    fn list_children(&self, epic_key: &str) -> Result<Vec<Issue>> {
        check_identifier(epic_key)?;
        self.search(&format!("parent = \"{epic_key}\""), None)
    }

    fn create_ticket(
        &self,
        project: &str,
        epic_key: &str,
        ticket: &NewTicket,
    ) -> Result<CreatedIssue> {
        let kind = match ticket.kind {
            IssueKind::Task => "Task",
            IssueKind::Bug => "Bug",
        };

        // Descriptions can be long and multi-line, so hand them over as a
        // file rather than an argument.
        let mut description = tempfile::NamedTempFile::new().context("create description file")?;
        description
            .write_all(ticket.description.as_bytes())
            .context("write description file")?;
        let path = description.path().to_string_lossy().into_owned();

        let mut args = vec![
            "--project",
            project,
            "--type",
            kind,
            "--summary",
            &ticket.summary,
            "--description-file",
            &path,
            "--parent",
            epic_key,
        ];
        if ticket.assign_to_me {
            args.extend(["--assignee", "@me"]);
        }
        self.create(&args)
    }
}

/// Keys go into JQL, so refuse anything that is not a plain project or issue
/// key rather than trying to escape it.
fn check_identifier(value: &str) -> Result<()> {
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if valid {
        Ok(())
    } else {
        bail!("`{value}` is not a valid Jira project or issue key")
    }
}

/// `acli jira workitem search --json`: an array of `{ key, fields: { summary } }`.
/// `site` is the Jira host, which turns each key into its URL.
fn parse_search(json: &str, site: &str) -> Result<Vec<Issue>> {
    let items: Vec<Value> =
        serde_json::from_str(json).context("unexpected output from `acli jira workitem search`")?;
    items
        .iter()
        .map(|item| {
            let key = item["key"]
                .as_str()
                .context("search result without a key")?;
            Ok(Issue {
                url: format!("https://{site}/browse/{key}"),
                key: key.to_string(),
                summary: item["fields"]["summary"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect()
}

/// `acli jira workitem create --json` reports the new issue's `key`, either
/// as one object or as a one-element array.
fn parse_created_key(json: &str) -> Result<String> {
    let value: Value = serde_json::from_str(json)
        .with_context(|| format!("unexpected output from `acli jira workitem create`: {json}"))?;
    let object = value.get(0).unwrap_or(&value);
    object["key"]
        .as_str()
        .map(str::to_string)
        .with_context(|| format!("no issue key in `acli jira workitem create` output: {json}"))
}

/// The `Site:` line of `acli jira auth status`.
fn parse_site(status: &str) -> Option<String> {
    status
        .lines()
        .find_map(|line| line.trim().strip_prefix("Site:"))
        .map(|site| site.trim().to_string())
        .filter(|site| !site.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_output_is_read_into_issues() {
        let json = r#"[
            {"changelog": null, "fields": {"summary": "First"}, "id": "1", "key": "PROJ-2"},
            {"fields": {"summary": "Second"}, "key": "PROJ-1"}
        ]"#;
        let issues = parse_search(json, "example.atlassian.net").unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].key, "PROJ-2");
        assert_eq!(issues[1].summary, "Second");
    }

    #[test]
    fn empty_search_is_no_issues() {
        assert!(
            parse_search("[]", "example.atlassian.net")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn search_output_that_is_not_json_is_an_error() {
        assert!(parse_search("No work items found", "example.atlassian.net").is_err());
    }

    #[test]
    fn created_key_is_read_from_an_object_or_an_array() {
        assert_eq!(
            parse_created_key(r#"{"id": "1", "key": "PROJ-7", "self": "x"}"#).unwrap(),
            "PROJ-7"
        );
        assert_eq!(
            parse_created_key(r#"[{"key": "PROJ-8"}]"#).unwrap(),
            "PROJ-8"
        );
    }

    #[test]
    fn created_output_without_a_key_is_an_error() {
        assert!(parse_created_key(r#"{"id": "1"}"#).is_err());
        assert!(parse_created_key("created").is_err());
    }

    #[test]
    fn site_is_read_from_auth_status() {
        let status = "✓ Authenticated\n  Site: example.atlassian.net\n  Email: a@b.c\n";
        assert_eq!(parse_site(status).as_deref(), Some("example.atlassian.net"));
        assert_eq!(parse_site("✓ Authenticated\n"), None);
    }

    #[test]
    fn identifiers_with_jql_syntax_are_refused() {
        assert!(check_identifier("PROJ").is_ok());
        assert!(check_identifier("PROJ-12").is_ok());
        assert!(check_identifier("PROJ\" OR 1=1").is_err());
        assert!(check_identifier("").is_err());
    }
}
