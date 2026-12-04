mod common;

use common::{Fixture, stderr, stdout};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

/// A shell script standing in for `rex`. It logs each call's arguments (one
/// per line, then `--`) and answers the way the real CLI does.
struct FakeRex {
    dir: TempDir,
}

impl FakeRex {
    fn new(new_behaviour: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let log = dir.path().join("rex.log");
        let script = format!(
            r#"#!/bin/sh
printf '%s\n' "$@" >> "{log}"
echo "--" >> "{log}"
case "$1" in
  new) {new_behaviour} ;;
  client) printf 'c1\nc2\n' ;;
esac
"#,
            log = log.display()
        );
        let path = dir.path().join("rex");
        std::fs::write(&path, script).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        Self { dir }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        let log = std::fs::read_to_string(self.dir.path().join("rex.log")).unwrap_or_default();
        log.split("\n--\n")
            .filter(|chunk| !chunk.trim().is_empty())
            .map(|chunk| chunk.lines().map(str::to_string).collect())
            .collect()
    }

    fn path(&self) -> String {
        format!("{}:/usr/bin:/bin", self.dir.path().display())
    }
}

fn dev_new(fx: &Fixture, name: &str, path: &str, rex_block: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dev"));
    command
        .args(["new", name])
        .current_dir(&fx.work)
        .env("PATH", path)
        .env_remove("HERDR_ENV")
        .env_remove("REX_BLOCK");
    if let Some(block) = rex_block {
        command.env("REX_BLOCK", block);
    }
    command.output().expect("run dev binary")
}

fn canonical(path: &str) -> String {
    std::fs::canonicalize(Path::new(path))
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn creates_a_rex_session_named_after_the_branch_and_switches_to_it() {
    let fx = Fixture::new();
    let rex = FakeRex::new(r#"echo '{"session_id": "sess-9"}'"#);

    let output = dev_new(&fx, "test", &rex.path(), Some("blk-1"));

    assert!(output.status.success(), "{}", stderr(&output));
    let worktree = stdout(&output);
    let calls = rex.calls();
    assert_eq!(calls[0][..3], ["new", "test", "-c"], "{calls:?}");
    assert_eq!(canonical(&calls[0][3]), canonical(&worktree));
    assert_eq!(calls[0][4], "--json");
    // The apps attached to the invoking session are asked to switch.
    assert_eq!(calls[1], ["client", "ls", "-s", "blk-1", "--quiet"]);
    assert_eq!(
        calls[2],
        ["-C", "c1", "do", "session.select", "session_id=sess-9"]
    );
    assert_eq!(
        calls[3],
        ["-C", "c2", "do", "session.select", "session_id=sess-9"]
    );
    // stdout stays just the worktree path, for scripts to capture.
    assert_eq!(worktree.lines().count(), 1);
}

#[test]
fn rex_is_not_touched_outside_a_rex_terminal() {
    let fx = Fixture::new();
    let rex = FakeRex::new(r#"echo '{"session_id": "sess-9"}'"#);

    let output = dev_new(&fx, "test", &rex.path(), None);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(rex.calls().is_empty());
}

#[test]
fn a_rex_failure_warns_but_the_worktree_is_still_created() {
    let fx = Fixture::new();
    let rex = FakeRex::new("exit 1");

    let output = dev_new(&fx, "test", &rex.path(), Some("blk-1"));

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("`rex new` failed"),
        "{}",
        stderr(&output)
    );
    assert!(Path::new(&stdout(&output)).join("README.md").exists());
}

#[test]
fn a_missing_rex_binary_warns_but_the_worktree_is_still_created() {
    let fx = Fixture::new();

    let output = dev_new(&fx, "test", "/usr/bin:/bin", Some("blk-1"));

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("could not run rex"),
        "{}",
        stderr(&output)
    );
    assert!(Path::new(&stdout(&output)).join("README.md").exists());
}
