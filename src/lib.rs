pub mod cli;
pub mod cog;
pub mod commands;
pub mod commit_template;
pub mod config;
pub mod editor;
pub mod error;
pub mod git;
pub mod issue_tracker;
pub mod jira;
pub mod picker;
pub mod plan;
pub mod rex;
pub mod tickets_file;
pub mod tickets_log;
pub mod version_file;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command, TasksCommand};
use commands::tickets::EpicChoice;
use git::Repo;
use picker::DialoguerPrompter;

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    let repo = Repo::discover_from(&std::env::current_dir()?)?;

    match cli.command {
        Command::New { name } => commands::new::run(&repo, &name, &DialoguerPrompter),
        Command::Commit => commands::commit::run(&repo, &DialoguerPrompter),
        Command::Sync => commands::sync::run(&repo, &DialoguerPrompter),
        Command::Update => commands::update::run(&repo, &DialoguerPrompter),
        Command::Bump => commands::bump::run(&repo),
        Command::Done => commands::done::run(&repo, &DialoguerPrompter),
        Command::Tasks { command } => match command {
            TasksCommand::Update { path } => commands::tasks::update(&path),
        },
        Command::Tickets {
            path,
            dry_run,
            create_all,
            epic_key,
            epic_summary,
        } => {
            let epic = match (create_all, epic_key, epic_summary) {
                (true, Some(key), _) => Some(EpicChoice::Key(key)),
                (true, None, Some(summary)) => Some(EpicChoice::Summary(summary)),
                _ => None,
            };
            commands::tickets::execute(&repo, &path, dry_run, epic, &DialoguerPrompter)
        }
    }
}
