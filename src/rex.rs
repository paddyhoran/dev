use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

/// If running inside a Rex terminal (`REX_BLOCK` is set), create a Rex
/// session called `label` whose terminal starts in `cwd`, and switch the
/// Rex app(s) showing this session over to it. Strictly best-effort, like
/// `herdr::open_workspace`: the worktree already exists by now, so a Rex
/// failure is a warning on stderr, never an error — and stdout stays just the
/// worktree path.
pub fn open_session(label: &str, cwd: &Path) {
    let Ok(origin) = std::env::var("REX_BLOCK") else {
        return;
    };

    let created = match run(&["new", label, "-c", &cwd.to_string_lossy(), "--json"]) {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
        Ok(out) => {
            eprintln!("dev new: `rex new` failed ({})", out.status);
            return;
        }
        Err(err) => {
            eprintln!("dev new: could not run rex: {err}");
            return;
        }
    };
    let Some(session_id) = parse_session_id(&created) else {
        eprintln!("dev new: could not read the new Rex session's ID from `rex new`");
        return;
    };

    // `rex new` only creates the session; showing it is a client action. Ask
    // the app(s) attached to the session `dev` was run from, since that is
    // what the user is looking at.
    let clients = match run(&["client", "ls", "-s", &origin, "--quiet"]) {
        Ok(out) if out.status.success() => parse_ids(&String::from_utf8_lossy(&out.stdout)),
        _ => Vec::new(),
    };
    let session_arg = format!("session_id={session_id}");
    // Every attached app follows, not just the first one that works.
    let switched = clients
        .iter()
        .filter(|client| {
            matches!(
                run(&["-C", client, "do", "session.select", &session_arg]),
                Ok(out) if out.status.success()
            )
        })
        .count();
    if switched == 0 {
        eprintln!(
            "dev new: created Rex session `{label}` but could not switch to it; pick it in Rex"
        );
    }
}

fn run(args: &[&str]) -> std::io::Result<Output> {
    Command::new("rex").args(args).output()
}

/// `rex new --json` prints the created session; its ID is `session_id`.
fn parse_session_id(json: &str) -> Option<String> {
    let value: Value = serde_json::from_str(json).ok()?;
    value["session_id"].as_str().map(str::to_string)
}

/// `rex client ls --quiet`: one client ID per line.
fn parse_ids(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_id_is_read_from_rex_new_output() {
        let json = r#"{"session_id": "abc123", "initial_windows": [{"block_ids": ["b1"]}]}"#;
        assert_eq!(parse_session_id(json).as_deref(), Some("abc123"));
    }

    #[test]
    fn output_without_a_session_id_is_rejected() {
        assert_eq!(parse_session_id(r#"{"ok": true}"#), None);
        assert_eq!(parse_session_id("not json"), None);
    }

    #[test]
    fn client_ids_are_one_per_line() {
        assert_eq!(parse_ids("ea50a3\n\n  3232e3 \n"), ["ea50a3", "3232e3"]);
        assert!(parse_ids("").is_empty());
    }
}
