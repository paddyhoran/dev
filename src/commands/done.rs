use super::sync::{self, Candidate};
use crate::editor;
use crate::error::DevError;
use crate::git::conflict::Resolution;
use crate::git::{Repo, cherry, worktree};
use crate::herdr;
use crate::picker::Prompter;
use anyhow::{Result, bail};
use std::collections::HashSet;

pub fn run(repo: &Repo, prompter: &dyn Prompter) -> Result<()> {
    let editor_bin = editor::resolve_editor()?;
    run_with_editor(repo, prompter, &editor_bin)
}

/// Same `run` / `run_with_editor` split as `sync` — see
/// `commands::commit::run_with_editor` for why.
pub fn run_with_editor(repo: &Repo, prompter: &dyn Prompter, editor_bin: &str) -> Result<()> {
    if !repo.is_main_worktree()? || !repo.is_on_main()? {
        return Err(DevError::NotOnMainBranch {
            command: "done",
            branch: repo.current_branch()?,
        }
        .into());
    }

    let features = worktree::list_features(&repo.git, &repo.root)?;
    if features.is_empty() {
        println!("dev done: no feature branches");
        return Ok(());
    }

    let names: Vec<String> = features.iter().map(|f| f.branch.clone()).collect();
    let chosen = prompter.select("Feature to finish", &names)?;
    let Some(feature) = features.into_iter().find(|f| f.branch == chosen) else {
        bail!("`{chosen}` is not a feature branch");
    };

    repo.git.run(&["fetch", "--all"])?;
    let main = repo.main_branch()?;

    // A hand-resolved conflict rarely patch-id-matches the original, so the
    // same commit can reappear as a candidate after being applied. Without
    // this guard that would loop forever.
    let mut applied = HashSet::new();
    loop {
        let output = repo.git.run(&["cherry", "-v", &main, &feature.branch])?;
        let Some(oldest) = cherry::parse_unmerged(&output).into_iter().next() else {
            break;
        };
        if !applied.insert(oldest.sha.clone()) {
            bail!(
                "`{}` is still unmerged after being applied (likely a hand-resolved \
                 conflict); leaving `{}` in place",
                &oldest.sha[..7],
                feature.branch
            );
        }

        let candidate = Candidate {
            branch: feature.branch.clone(),
            sha: oldest.sha,
            subject: oldest.subject,
        };
        println!("dev done: applying {}", candidate_label(&candidate));
        if sync::apply_candidate(repo, prompter, editor_bin, &candidate)? == Resolution::Aborted {
            println!(
                "dev done: stopping after an aborted cherry-pick; `{}` left intact",
                feature.branch
            );
            return Ok(());
        }
    }

    // Close the herdr workspace first so nothing is sitting in the worktree
    // when it's removed.
    herdr::close_workspace(&feature.branch);

    let path = feature.path.to_string_lossy();
    repo.git.run(&["worktree", "remove", &path])?;
    // `-D`, not `-d`: cherry-picks get new SHAs, so git's ancestry-based
    // "fully merged" check always refuses. The loop above only exits once
    // `git cherry` reports nothing unmerged by content, which is the real check.
    repo.git.run(&["branch", "-D", &feature.branch])?;
    if repo.git.status_ok(&[
        "ls-remote",
        "--exit-code",
        "--heads",
        "origin",
        &feature.branch,
    ])? {
        repo.git
            .run(&["push", "origin", "--delete", &feature.branch])?;
    }

    println!("dev done: `{}` finished and removed", feature.branch);
    println!("{}", repo.root.display());
    Ok(())
}

fn candidate_label(c: &Candidate) -> String {
    format!("{} {}", &c.sha[..7], c.subject)
}
