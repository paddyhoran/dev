mod common;

use common::{Fixture, ScriptedPrompter};
use dev::rex::Launcher;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// `(label, cwd, command)` for one `open` call.
type Opened = (String, PathBuf, Option<Vec<String>>);

/// Records what `dev new` asked Rex to open, instead of running `rex`.
struct FakeLauncher {
    can_start: bool,
    opened: RefCell<Vec<Opened>>,
}

impl FakeLauncher {
    fn new(can_start: bool) -> Self {
        Self {
            can_start,
            opened: RefCell::new(Vec::new()),
        }
    }

    fn only_open(&self) -> Opened {
        let opened = self.opened.borrow();
        assert_eq!(opened.len(), 1, "{opened:?}");
        opened[0].clone()
    }
}

impl Launcher for FakeLauncher {
    fn can_start_command(&self) -> bool {
        self.can_start
    }

    fn open(&self, label: &str, cwd: &Path, command: Option<&[String]>) {
        self.opened.borrow_mut().push((
            label.to_string(),
            cwd.to_path_buf(),
            command.map(<[String]>::to_vec),
        ));
    }
}

/// A fake editor that saves `text` into the buffer it is given.
fn editor_writing(fx: &Fixture, text: &str) -> String {
    let script = fx.write_fake_editor(&format!("printf '%s' '{text}' > \"$1\""));
    script.to_string_lossy().into_owned()
}

fn run(
    fx: &Fixture,
    prompter: &ScriptedPrompter,
    launcher: &FakeLauncher,
    editor: anyhow::Result<String>,
) {
    let editor = move || match &editor {
        Ok(path) => Ok(path.clone()),
        Err(err) => Err(anyhow::anyhow!("{err}")),
    };
    dev::commands::new::run_with(&fx.repo(), "my-feature", prompter, launcher, &editor).unwrap();
}

#[test]
fn yes_opens_the_editor_and_starts_claude_with_the_templated_prompt() {
    let fx = Fixture::new();
    let prompter = ScriptedPrompter::new(None, &["Yes"]);
    let launcher = FakeLauncher::new(true);

    run(
        &fx,
        &prompter,
        &launcher,
        Ok(editor_writing(&fx, "Add CSV export")),
    );

    let (label, cwd, command) = launcher.only_open();
    assert_eq!(label, "my-feature");
    assert!(cwd.ends_with("my-feature"));
    let command = command.expect("claude should be started");
    assert_eq!(command[0], "claude");
    assert_eq!(command.len(), 2);
    assert!(
        command[1].contains("# The feature\n\nAdd CSV export\n"),
        "{}",
        command[1]
    );
    assert!(!command[1].contains("{{prompt}}"));
    // Yes is the default (first) choice.
    let seen = prompter.seen.borrow();
    assert_eq!(seen[0].0, "Plan this feature with Claude?");
    assert_eq!(seen[0].1, ["Yes", "No"]);
}

#[test]
fn no_opens_a_plain_session_without_touching_the_editor() {
    let fx = Fixture::new();
    let prompter = ScriptedPrompter::new(None, &["No"]);
    let launcher = FakeLauncher::new(true);

    run(
        &fx,
        &prompter,
        &launcher,
        Err(anyhow::anyhow!("editor must not be used")),
    );

    assert_eq!(launcher.only_open().2, None);
}

#[test]
fn a_blank_buffer_opens_a_plain_session() {
    let fx = Fixture::new();
    let prompter = ScriptedPrompter::new(None, &["Yes"]);
    let launcher = FakeLauncher::new(true);

    run(&fx, &prompter, &launcher, Ok(editor_writing(&fx, "  ")));

    assert_eq!(launcher.only_open().2, None);
}

#[test]
fn an_unusable_editor_warns_and_still_opens_a_plain_session() {
    let fx = Fixture::new();
    let prompter = ScriptedPrompter::new(None, &["Yes"]);
    let launcher = FakeLauncher::new(true);

    run(
        &fx,
        &prompter,
        &launcher,
        Err(anyhow::anyhow!("$EDITOR is not set")),
    );

    assert_eq!(launcher.only_open().2, None);
    assert!(
        Path::new(&launcher.only_open().1).exists(),
        "worktree is still created"
    );
}

#[test]
fn planning_is_not_offered_where_it_cannot_run() {
    let fx = Fixture::new();
    let prompter = ScriptedPrompter::new(None, &[]);
    let launcher = FakeLauncher::new(false);

    run(&fx, &prompter, &launcher, Err(anyhow::anyhow!("unused")));

    assert!(prompter.seen.borrow().is_empty());
    assert_eq!(launcher.only_open().2, None);
}
