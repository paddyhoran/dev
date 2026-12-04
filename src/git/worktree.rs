use super::Git;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `git worktree add -b <branch> <path> <start_point>`.
pub fn add(git: &Git, branch: &str, path: &Path, start_point: &str) -> Result<()> {
    let path = path.to_str().context("worktree path must be valid UTF-8")?;
    git.run(&["worktree", "add", "-b", branch, path, start_point])?;
    Ok(())
}

/// A feature branch: any linked git worktree, wherever it lives (`dev new`
/// puts it beside the main checkout). No separate bookkeeping file — this is
/// the registry `sync` and `done` both discover from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    pub branch: String,
    pub path: PathBuf,
}

/// List feature worktrees by parsing `git worktree list --porcelain`: every
/// worktree on a branch except the main one.
pub fn list_features(git: &Git) -> Result<Vec<Feature>> {
    let output = git.run(&["worktree", "list", "--porcelain"])?;
    Ok(parse_porcelain(&output))
}

/// `git worktree list --porcelain` emits blank-line-separated blocks, each
/// starting with `worktree <path>` followed by `HEAD <sha>` and (for a
/// branch checkout, as opposed to bare/detached) `branch refs/heads/<name>`.
/// Git always lists the main worktree first, so it is skipped by position
/// rather than by path.
fn parse_porcelain(output: &str) -> Vec<Feature> {
    let mut features = Vec::new();
    let mut current_path: Option<PathBuf> = None;
    let mut seen_main = false;

    for line in output.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            current_path = Some(PathBuf::from(path));
        } else if let Some(branch) = line.strip_prefix("branch refs/heads/")
            && let Some(path) = current_path.take()
        {
            if seen_main {
                features.push(Feature {
                    branch: branch.to_string(),
                    path,
                });
            }
            seen_main = true;
        } else if line.is_empty() {
            // End of a block: a main worktree that is bare or detached
            // still counts as the first one.
            if current_path.take().is_some() {
                seen_main = true;
            }
        }
    }

    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_linked_worktree_is_a_feature_wherever_it_lives() {
        let output = "\
worktree /projects/foo/main
HEAD e71ac0625db9f3f2280940ed3d3ffb053ecd6171
branch refs/heads/main

worktree /projects/foo/feature-a
HEAD 1df56bbd23a457b7a1ebf5b5fe1c2aa044f84ca6
branch refs/heads/feature-a

worktree /somewhere/else/feature-b
HEAD 2a38713f8b3657c3e4b847cd600a09b279476e84
branch refs/heads/feature-b
";

        assert_eq!(
            parse_porcelain(output),
            vec![
                Feature {
                    branch: "feature-a".to_string(),
                    path: PathBuf::from("/projects/foo/feature-a"),
                },
                Feature {
                    branch: "feature-b".to_string(),
                    path: PathBuf::from("/somewhere/else/feature-b"),
                },
            ]
        );
    }

    #[test]
    fn no_linked_worktrees_is_empty() {
        let output = "worktree /repo\nHEAD abc123\nbranch refs/heads/main\n";
        assert!(parse_porcelain(output).is_empty());
    }

    #[test]
    fn detached_linked_worktrees_are_not_features() {
        let output = "\
worktree /repo
HEAD abc123
branch refs/heads/main

worktree /repo-detached
HEAD def456
detached

worktree /repo-feature
HEAD 789abc
branch refs/heads/feature
";
        let features = parse_porcelain(output);
        assert_eq!(features.len(), 1);
        assert_eq!(features[0].branch, "feature");
    }

    #[test]
    fn the_main_worktree_is_skipped_even_when_it_is_detached() {
        let output = "\
worktree /repo
HEAD abc123
detached

worktree /repo-feature
HEAD 789abc
branch refs/heads/feature
";
        let features = parse_porcelain(output);
        assert_eq!(features.len(), 1);
        assert_eq!(features[0].branch, "feature");
    }
}
