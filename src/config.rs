use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::Path;

/// `.dev-config.toml`, read from the repo root. Supplies the option lists
/// `dev commit`'s pickers offer and the ticket-footer template.
#[derive(Debug, Deserialize)]
pub struct Config {
    pub commit: CommitConfig,
    #[serde(default)]
    pub ticket: TicketConfig,
    pub jira: Option<JiraConfig>,
    pub version_file: Option<VersionFileConfig>,
}

#[derive(Debug, Deserialize)]
pub struct CommitConfig {
    pub types: Vec<String>,
    pub scopes: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TicketConfig {
    #[serde(default = "default_footer_template")]
    pub footer_template: String,
}

impl Default for TicketConfig {
    fn default() -> Self {
        Self {
            footer_template: default_footer_template(),
        }
    }
}

fn default_footer_template() -> String {
    "Fixes: #{number}".to_string()
}

/// Where `dev tickets` creates Jira tickets. Kept apart from `[ticket]`,
/// which only templates the commit footer.
#[derive(Debug, Deserialize)]
pub struct JiraConfig {
    pub project: String,
}

/// Where `dev bump` should write the post-bump version, for manifests cog
/// itself doesn't know how to update (it only manages the changelog, tag,
/// and its own bump commit). `pattern` is a regex with exactly one capture
/// group wrapping the version text to replace — language-agnostic by
/// design, so it works for Cargo.toml, package.json, a bare VERSION file,
/// or anything else, at the cost of the user anchoring the pattern
/// precisely enough not to match an unrelated `version = "..."` elsewhere
/// in the file (e.g. a pinned dependency).
#[derive(Debug, Deserialize)]
pub struct VersionFileConfig {
    pub path: String,
    pub pattern: String,
}

impl Config {
    pub fn load(repo_root: &Path) -> Result<Self> {
        let path = repo_root.join(".dev-config.toml");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| format!("missing config file: {}", path.display()))?;
        let config: Config =
            toml::from_str(&raw).with_context(|| format!("failed to parse {}", path.display()))?;

        if config.commit.types.is_empty() {
            bail!("{}: [commit] types must not be empty", path.display());
        }
        if config.commit.scopes.is_empty() {
            bail!("{}: [commit] scopes must not be empty", path.display());
        }

        Ok(config)
    }

    /// The Jira project key `dev tickets` targets. Only commands that talk to
    /// Jira call this, so a config without `[jira]` stays valid for everyone
    /// else.
    pub fn jira_project(&self) -> Result<&str> {
        match self.jira.as_ref().map(|jira| jira.project.trim()) {
            Some(project) if !project.is_empty() => Ok(project),
            Some(_) => bail!(".dev-config.toml: [jira] project must not be empty"),
            None => bail!(".dev-config.toml: add a [jira] section with a `project` key"),
        }
    }

    pub fn render_ticket_footer(&self, issue_number: u64) -> String {
        self.ticket
            .footer_template
            .replace("{number}", &issue_number.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const BASE: &str = "[commit]\ntypes = [\"feat\"]\nscopes = [\"cli\"]\n";

    fn load(extra: &str) -> Config {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(".dev-config.toml"),
            format!("{BASE}{extra}"),
        )
        .unwrap();
        Config::load(dir.path()).unwrap()
    }

    #[test]
    fn missing_jira_section_still_loads() {
        let config = load("");
        assert!(config.jira.is_none());
        let err = config.jira_project().unwrap_err().to_string();
        assert!(err.contains("[jira]"), "{err}");
    }

    #[test]
    fn missing_project_key_fails_to_load() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(".dev-config.toml"),
            format!("{BASE}\n[jira]\n"),
        )
        .unwrap();
        assert!(Config::load(dir.path()).is_err());
    }

    #[test]
    fn blank_project_is_rejected_on_use() {
        let config = load("\n[jira]\nproject = \"  \"\n");
        let err = config.jira_project().unwrap_err().to_string();
        assert!(err.contains("must not be empty"), "{err}");
    }

    #[test]
    fn valid_project_is_returned() {
        let config = load("\n[jira]\nproject = \"PROJ\"\n");
        assert_eq!(config.jira_project().unwrap(), "PROJ");
    }
}
