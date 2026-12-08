use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, Output};

/// If running inside a Rex terminal (`REX_BLOCK` is set), create a Rex
/// session called `label` whose terminal starts in `cwd`, and switch the
/// Rex app(s) showing this session over to it. Strictly best-effort: the
/// worktree already exists by now, so a Rex failure is a warning on stderr,
/// never an error — and stdout stays just the worktree path.
///
/// With a `command`, the session's terminal runs it instead of a shell, and
/// stays open afterwards so its final output can be read.
pub fn open_session(label: &str, cwd: &Path, command: Option<&[String]>) {
    let Ok(origin) = std::env::var("REX_BLOCK") else {
        return;
    };

    let args = new_session_args(label, cwd, command);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let created = match run(&args) {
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
    let mut switched = 0;
    let mut last_error = None;
    for client in &clients {
        match run(&["-C", client, "do", "session.select", &session_arg]) {
            Ok(out) if out.status.success() => switched += 1,
            Ok(out) => last_error = Some(error_text(&out)),
            Err(err) => last_error = Some(err.to_string()),
        }
    }
    if switched == 0 {
        let reason = match last_error {
            Some(reason) => format!(": {reason}"),
            None if clients.is_empty() => ": no Rex app is attached to this session".to_string(),
            None => String::new(),
        };
        eprintln!(
            "dev new: created Rex session `{label}` but could not switch to it{reason}; pick it in Rex"
        );
    }
}

/// The Rex operations `dev done` needs, behind a trait so tests can supply a
/// scripted stand-in instead of driving a real Rex server.
pub trait Sessions {
    /// Label of the session `dev` is running in; `None` outside Rex.
    fn current_label(&self) -> Result<Option<String>>;

    /// ID of the session labelled `label`, if there is one.
    fn find(&self, label: &str) -> Result<Option<String>>;

    /// End the session with this ID and everything running in it.
    fn kill(&self, session_id: &str) -> Result<()>;
}

/// Sessions on the real server, via the `rex` CLI. Outside a Rex terminal
/// (`REX_BLOCK` unset) it behaves as if there were no sessions at all.
pub struct RexCli;

impl Sessions for RexCli {
    fn current_label(&self) -> Result<Option<String>> {
        if std::env::var("REX_BLOCK").is_err() {
            return Ok(None);
        }
        let json = rex_stdout(&["session", "inspect", "--json"])?;
        let value: Value =
            serde_json::from_str(&json).context("could not read `rex session inspect`")?;
        Ok(value["label"].as_str().map(str::to_string))
    }

    fn find(&self, label: &str) -> Result<Option<String>> {
        if std::env::var("REX_BLOCK").is_err() {
            return Ok(None);
        }
        let json = rex_stdout(&["ls", "--json"])?;
        Ok(parse_session_ids(&json, label)?.into_iter().next())
    }

    fn kill(&self, session_id: &str) -> Result<()> {
        rex_stdout(&["kill", session_id]).map(|_| ())
    }
}

/// How `dev new` opens its Rex session, behind a trait so tests can record
/// the request instead of running `rex`.
pub trait Launcher {
    /// Whether `dev new` can offer to start Claude in the new session: only
    /// from a Rex terminal, and only where a picker can actually be shown.
    fn can_start_command(&self) -> bool;

    /// Create the session and switch to it, running `command` in it if given.
    fn open(&self, label: &str, cwd: &Path, command: Option<&[String]>);
}

impl Launcher for RexCli {
    fn can_start_command(&self) -> bool {
        std::env::var("REX_BLOCK").is_ok()
            && std::io::stdin().is_terminal()
            && std::io::stderr().is_terminal()
    }

    fn open(&self, label: &str, cwd: &Path, command: Option<&[String]>) {
        open_session(label, cwd, command);
    }
}

/// The `rex new` arguments for a session called `label` in `cwd`.
fn new_session_args(label: &str, cwd: &Path, command: Option<&[String]>) -> Vec<String> {
    let mut args: Vec<String> = ["new", label, "-c", &cwd.to_string_lossy(), "--json"]
        .map(String::from)
        .to_vec();
    if let Some(command) = command {
        args.push("--keep-open".to_string());
        args.push("--".to_string());
        args.extend(command.iter().cloned());
    }
    args
}

/// Stdout of a `rex` call that must succeed, with Rex's own message as the error.
fn rex_stdout(args: &[&str]) -> Result<String> {
    let out = run(args).context("could not run rex")?;
    if !out.status.success() {
        bail!("`rex {}` failed: {}", args[0], error_text(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// IDs of the sessions labelled `label` in `rex ls --json`.
fn parse_session_ids(json: &str, label: &str) -> Result<Vec<String>> {
    let value: Value = serde_json::from_str(json).context("could not read `rex ls`")?;
    Ok(value["sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["label"].as_str() == Some(label))
        .filter_map(|s| s["session_id"].as_str().map(str::to_string))
        .collect())
}

fn run(args: &[&str]) -> std::io::Result<Output> {
    Command::new("rex").args(args).output()
}

/// The message a failed `rex` call printed, trimmed to its last line.
fn error_text(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stderr.lines().rev().map(str::trim).find(|l| !l.is_empty());
    match line {
        Some(line) => line.strip_prefix("Error: ").unwrap_or(line).to_string(),
        None => format!("rex exited with {}", out.status),
    }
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
    fn sessions_are_found_by_label() {
        let json = r#"{"sessions": [
            {"session_id": "session:1", "label": "Home"},
            {"session_id": "session:2", "label": "feat"}]}"#;
        assert_eq!(parse_session_ids(json, "feat").unwrap(), ["session:2"]);
        assert!(parse_session_ids(json, "nope").unwrap().is_empty());
        assert!(parse_session_ids("not json", "feat").is_err());
    }

    #[test]
    fn a_plain_session_has_no_command() {
        let args = new_session_args("feat", Path::new("/w/feat"), None);
        assert_eq!(args, ["new", "feat", "-c", "/w/feat", "--json"]);
    }

    #[test]
    fn a_command_follows_a_double_dash_and_keeps_the_terminal_open() {
        let command = ["claude".to_string(), "do the\nthing".to_string()];
        let args = new_session_args("feat", Path::new("/w/feat"), Some(&command));
        assert_eq!(
            args,
            [
                "new",
                "feat",
                "-c",
                "/w/feat",
                "--json",
                "--keep-open",
                "--",
                "claude",
                "do the\nthing"
            ]
        );
    }

    #[test]
    fn client_ids_are_one_per_line() {
        assert_eq!(parse_ids("ea50a3\n\n  3232e3 \n"), ["ea50a3", "3232e3"]);
        assert!(parse_ids("").is_empty());
    }

    #[test]
    fn error_text_is_the_last_stderr_line_without_its_prefix() {
        use std::os::unix::process::ExitStatusExt;
        let out = |stderr: &str| Output {
            status: std::process::ExitStatus::from_raw(256),
            stdout: Vec::new(),
            stderr: stderr.as_bytes().to_vec(),
        };
        assert_eq!(
            error_text(&out("Error: Rex.app is not accepting actions.\n")),
            "Rex.app is not accepting actions."
        );
        assert!(error_text(&out("")).starts_with("rex exited with"));
    }
}
