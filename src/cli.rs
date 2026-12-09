use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "dev",
    version,
    about = "Personal agentic development workflow manager."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a new feature branch and worktree
    #[command(alias = "n")]
    New {
        /// Name of the new feature branch
        name: String,
    },

    /// Create a conventional commit interactively
    #[command(alias = "c")]
    Commit,

    /// Pull feature branch commits into main (main branch only)
    #[command(alias = "s")]
    Sync,

    /// Rebase the current feature branch onto latest main
    #[command(alias = "u")]
    Update,

    /// Bump version, update changelog, tag, and push
    #[command(alias = "b")]
    Bump,

    /// Finish and remove a fully-merged feature branch
    #[command(alias = "d")]
    Done,

    /// Work with a tasks file
    Tasks {
        #[command(subcommand)]
        command: TasksCommand,
    },

    /// Create Jira tickets from a tickets file, under an epic
    #[command(alias = "t")]
    Tickets {
        /// Markdown file of tickets (see the README for the format)
        path: PathBuf,

        /// Parse and validate the file and show what would be created,
        /// without contacting Jira
        #[arg(long)]
        dry_run: bool,

        /// Create every ticket without prompting. Needs `--epic-key` or
        /// `--epic-summary` to say which epic. Tickets already under the epic
        /// are skipped, and a ticket Jira refuses is reported and the rest
        /// still created.
        #[arg(long, requires = "epic")]
        create_all: bool,

        /// With `--create-all`: create the tickets under this existing epic
        #[arg(long, group = "epic", requires = "create_all")]
        epic_key: Option<String>,

        /// With `--create-all`: create a new epic with this summary and put
        /// the tickets under it
        #[arg(long, group = "epic", requires = "create_all")]
        epic_summary: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum TasksCommand {
    /// Record each task's ticket URL in the tasks file, from the
    /// `<name> Tickets.md` log that `dev tickets` left beside it
    Update {
        /// The tasks file to update (the one given to `dev tickets`)
        path: PathBuf,
    },
}
