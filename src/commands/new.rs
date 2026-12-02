use crate::git::{Repo, worktree};
use crate::herdr;
use anyhow::{Result, bail};
use std::path::PathBuf;

pub fn run(repo: &Repo, name: &str) -> Result<()> {
    let worktree_path = create_worktree(repo, name)?;
    println!("{}", worktree_path.display());
    herdr::open_workspace(name, &worktree_path);
    Ok(())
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

    let worktree_path = repo.root.join(".worktrees").join(name);
    if worktree_path.exists() {
        bail!("worktree path `{}` already exists", worktree_path.display());
    }

    let start_point = format!("origin/{main_branch}");
    worktree::add(&repo.git, name, &worktree_path, &start_point)?;

    Ok(worktree_path)
}
