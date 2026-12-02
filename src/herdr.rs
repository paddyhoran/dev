use std::path::Path;
use std::process::{Command, Stdio};

/// If running inside a herdr pane (`HERDR_ENV=1`), create a workspace for the
/// new feature rooted at its worktree and focus it. Strictly best-effort: the
/// worktree already exists by now, so a herdr failure is a warning on stderr,
/// never an error — and stdout stays just the worktree path.
pub fn open_workspace(label: &str, cwd: &Path) {
    if std::env::var("HERDR_ENV").as_deref() != Ok("1") {
        return;
    }

    let result = Command::new("herdr")
        .args(["workspace", "create", "--focus", "--label", label, "--cwd"])
        .arg(cwd)
        // herdr replies with JSON on stdout, which would pollute the path
        // that `dev new` prints for scripts to capture.
        .stdout(Stdio::null())
        .status();

    match result {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("dev new: `herdr workspace create` failed ({status})"),
        Err(err) => eprintln!("dev new: could not run herdr: {err}"),
    }
}

/// If running inside herdr, close the workspace `open_workspace` created for
/// `label`. Found by label via `workspace list` rather than stored anywhere,
/// matching the tool's no-bookkeeping approach. Best-effort like
/// `open_workspace`: no matching workspace is silently fine.
pub fn close_workspace(label: &str) {
    if std::env::var("HERDR_ENV").as_deref() != Ok("1") {
        return;
    }

    let listing = match Command::new("herdr").args(["workspace", "list"]).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        Ok(out) => {
            eprintln!("dev done: `herdr workspace list` failed ({})", out.status);
            return;
        }
        Err(err) => {
            eprintln!("dev done: could not run herdr: {err}");
            return;
        }
    };

    for id in workspace_ids_with_label(&listing, label) {
        match Command::new("herdr")
            .args(["workspace", "close", &id])
            .stdout(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("dev done: `herdr workspace close {id}` failed ({status})"),
            Err(err) => eprintln!("dev done: could not run herdr: {err}"),
        }
    }
}

/// IDs of workspaces whose label equals `label`, from `herdr workspace list`
/// JSON output.
fn workspace_ids_with_label(listing: &str, label: &str) -> Vec<String> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(listing) else {
        return Vec::new();
    };
    json["result"]["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w["label"].as_str() == Some(label))
        .filter_map(|w| w["workspace_id"].as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[
        {"label":"feature-a","workspace_id":"w4"},
        {"label":"other","workspace_id":"w6"}]}}"#;

    #[test]
    fn finds_workspace_by_exact_label() {
        assert_eq!(workspace_ids_with_label(LISTING, "feature-a"), vec!["w4"]);
    }

    #[test]
    fn no_match_or_bad_json_is_empty() {
        assert!(workspace_ids_with_label(LISTING, "feature").is_empty());
        assert!(workspace_ids_with_label("not json", "feature-a").is_empty());
    }
}
