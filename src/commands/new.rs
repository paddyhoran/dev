use crate::git::{Repo, worktree};
use crate::herdr;
use crate::rex;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

pub fn run(repo: &Repo, name: &str) -> Result<()> {
    let worktree_path = create_worktree(repo, name)?;
    println!("{}", worktree_path.display());
    herdr::open_workspace(name, &worktree_path);
    rex::open_session(name, &worktree_path);
    Ok(())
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
