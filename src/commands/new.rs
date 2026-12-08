use crate::editor;
use crate::git::{Repo, worktree};
use crate::picker::{Prompter, ask_yes_no};
use crate::plan;
use crate::rex::{Launcher, RexCli};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

pub fn run(repo: &Repo, name: &str, prompter: &dyn Prompter) -> Result<()> {
    run_with(repo, name, prompter, &RexCli, &editor::resolve_editor)
}

/// The real flow, taking the Rex launcher and a way to find the editor as
/// parameters so tests can drive it without a Rex server or a real editor —
/// the same split as `commands::done::run_with_editor`.
pub fn run_with(
    repo: &Repo,
    name: &str,
    prompter: &dyn Prompter,
    launcher: &dyn Launcher,
    editor: &dyn Fn() -> Result<String>,
) -> Result<()> {
    let worktree_path = create_worktree(repo, name)?;
    println!("{}", worktree_path.display());

    let command = if launcher.can_start_command() {
        plan_command(prompter, editor)
    } else {
        None
    };
    launcher.open(name, &worktree_path, command.as_deref());
    Ok(())
}

/// Offer to plan the feature with Claude. Returns the command to start in the
/// new session, or `None` to open a plain one. The worktree already exists by
/// now, so any problem here is a warning, never an error.
fn plan_command(
    prompter: &dyn Prompter,
    editor: &dyn Fn() -> Result<String>,
) -> Option<Vec<String>> {
    let wanted = match ask_yes_no(prompter, "Plan this feature with Claude?") {
        Ok(wanted) => wanted,
        Err(err) => {
            eprintln!("dev new: could not ask about planning: {err:#}; opening a plain session");
            return None;
        }
    };
    if !wanted {
        return None;
    }

    match describe_feature(editor) {
        Ok(Some(description)) => Some(vec!["claude".to_string(), plan::build_prompt(&description)]),
        Ok(None) => {
            eprintln!("dev new: no description entered; opening a plain session");
            None
        }
        Err(err) => {
            eprintln!("dev new: could not plan: {err:#}; opening a plain session");
            None
        }
    }
}

/// Open an empty buffer in the editor for the feature description. A buffer
/// left blank means "never mind".
fn describe_feature(editor: &dyn Fn() -> Result<String>) -> Result<Option<String>> {
    let text = editor::edit_template(&editor()?, "")?;
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_string()))
}

/// The worktree goes in a folder named after the branch, beside the main
/// checkout: `~/projects/foo/main` plus `dev new bar` gives
/// `~/projects/foo/bar`. A `/` in the branch name (`feat/login`) becomes `-`
/// so it stays one folder.
fn worktree_path(repo_root: &Path, name: &str) -> Result<PathBuf> {
    let parent = repo_root
        .parent()
        .context("the main checkout has no parent folder to put the worktree in")?;
    Ok(parent.join(name.replace('/', "-")))
}

fn create_worktree(repo: &Repo, name: &str) -> Result<PathBuf> {
    if !repo.is_main_worktree()? {
        bail!("`dev new` must be run from the main worktree, not a feature worktree");
    }

    let main_branch = repo.main_branch()?;
    repo.git.run(&["fetch", "origin", &main_branch])?;

    if repo.git.status_ok(&[
        "show-ref",
        "--verify",
        "--quiet",
        &format!("refs/heads/{name}"),
    ])? {
        bail!("branch `{name}` already exists");
    }

    let worktree_path = worktree_path(&repo.root, name)?;
    if worktree_path.exists() {
        bail!("worktree path `{}` already exists", worktree_path.display());
    }

    let start_point = format!("origin/{main_branch}");
    worktree::add(&repo.git, name, &worktree_path, &start_point)?;

    Ok(worktree_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_is_a_sibling_of_the_main_checkout() {
        assert_eq!(
            worktree_path(Path::new("/projects/foo/main"), "bar").unwrap(),
            Path::new("/projects/foo/bar")
        );
    }

    #[test]
    fn slashes_in_the_branch_name_become_dashes() {
        assert_eq!(
            worktree_path(Path::new("/projects/foo/main"), "feat/login").unwrap(),
            Path::new("/projects/foo/feat-login")
        );
    }

    #[test]
    fn a_checkout_at_the_filesystem_root_has_nowhere_to_put_it() {
        assert!(worktree_path(Path::new("/"), "bar").is_err());
    }
}
