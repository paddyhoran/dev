# Personal Development Workflow

This repository contains the implementation of `dev` a CLI tool that implements my personal 
workflow system that I use in the new "agentic coding" era when I am operating in "solo" 
mode (i.e. my collaborators are agents not humans).  It is evolving all the time...

## General Concept

I am not yet at the point of running a software factory and I'm not sure if I ever will.  I
**still review and hold myself accountable** for all code merged.

To this end, I operate a funnel of sorts where "features" live on branches and can be 
worked on in parallel.  Within each feature branch I use conventional commits and review
all code, I hold myself to the same standards as `main` on these branches.

I then use a separate process to pull in updates from all my feature branches into `main`.
As this process is done the changelog, versions and tags are all updated and pushed.  So 
"features" are not done until funneled through the process of added them to main.

## Commands at a glance

Every command also has a single-letter alias, so `dev d` works the same as `dev done`:

| Command      | Alias  | Purpose                                    |
|--------------|--------|---------------------------------------------|
| `dev new`    | `dev n`| Start a new feature branch + worktree      |
| `dev commit` | `dev c`| Create a conventional commit interactively |
| `dev sync`   | `dev s`| Pull feature commits into `main`           |
| `dev update` | `dev u`| Rebase a feature branch onto latest `main` |
| `dev bump`   | `dev b`| Bump version, update changelog, tag, push  |
| `dev done`   | `dev d`| Finish and remove a fully-merged feature   |
| `dev tickets`| `dev t`| Create Jira tickets from a Markdown file   |
| `dev tasks update` | | Record each ticket's URL in the tasks file |

## 1 - Creating a new feature branch

The command `dev new <name>` will:

1. Fetch the latest `main`.
2. Create a new branch `<name>` off `origin/main`.
3. Create a new worktree for it in a folder named `<name>` beside the main checkout. With the
   repo cloned to `~/projects/foo/main`, `dev new bar` creates `~/projects/foo/bar`. A `/` in the
   branch name becomes `-` in the folder name, so `feat/login` goes in `feat-login`.
4. Print the path of the new worktree. `dev` never changes your shell's directory.

If you run `dev new` from a [Rex](https://www.superlogical.com/rex) terminal (the `rex` CLI must be on
your `PATH`), it also creates a Rex session named `<name>` whose terminal starts in the new
worktree, and switches the Rex app(s) showing your current session over to it. Rex problems only
produce a warning; the worktree is already created by then.

From a Rex terminal you are also asked **"Plan this feature with Claude?"** (a Yes/No picker, Yes by
default). On Yes, `$EDITOR` opens on an empty buffer where you describe the feature. When you save
and close it, the new Rex session starts `claude` with a prompt built from a built-in exploration
template and your description: Claude interviews you about the feature in rounds, logs anything
you defer to `temp/Follow Ups.md` (in the format `dev tickets` reads), and writes `temp/Plan.md`
once you agree. If you leave the buffer blank, or `$EDITOR` isn't set, you just get the usual plain
session. The question is only asked from an interactive Rex terminal. When `claude` exits the
terminal stays open, but there is no shell in that session; open another tab for one.

You now have an isolated working directory and branch. Nothing here affects `main` or any
other feature until you explicitly merge it back.

## 2 - Commiting Changes (feature or `main`)

The command `dev commit` (alias `dev c`) creates a new commit on the current branch,
matching the [conventional commits](https://www.conventionalcommits.org/en/v1.0.0/)
format. It takes no arguments — everything is gathered interactively.

Before asking anything, `dev commit` checks that there's nothing unstaged or
untracked sitting in the working tree — stage exactly what you mean to commit
first (`git add`), or it'll ask you to sort that out before continuing.

Then:

1. **Issue number** — you're asked for an issue number, or you can leave it blank if
   this change doesn't close one. If you enter something, it must be a plain integer;
   anything else (letters, a negative number, decimals) is rejected and you're asked
   again.
2. **Type** — you pick from a list of commit types (`feat`, `fix`, `chore`, ...).
3. **Scope** — you pick from a list of scopes.

Both lists come from a project-specific `.dev-config.toml` file, so only options
valid for this project are ever offered.

Once all three answers are given, `dev` opens `$EDITOR` with a template pre-filled
from your answers (including a link to the closed ticket, if you gave an issue
number) so you can write the commit body.

## 3 - Pulling changes into `main`

Once you have created some feature branches and started to commit changes to them you will 
need to start to move these changes to `main`.

This is done by `dev sync`, this will scan all your feature branches and identify the next
commit for each feature branch.  The commits available to be applied will be presented in 
a checklist for you to pick from — pick as many as you like, they're applied oldest-first
per branch. Leave everything unselected and confirm to stop for now.

Each commit you sync is cherry-picked onto `main` and **pushed immediately**, one at a
time. `sync` does **not** bump the version or create a tag as it goes — once you're done
syncing (either you've applied everything available, or you chose to stop), it asks once:
"Run `dev bump` now?" Answering yes runs `dev bump` exactly as if you'd typed it yourself.
Deferring it this way means one clean version bump covering everything you just synced,
instead of a version bump interleaved after every single commit — and if you stop syncing
without bumping, nothing is lost: every commit synced so far is already pushed, and
`dev bump` can be run any time later.

> `sync` will only work from `main`

**"Already merged" is tracked by content, not by commit hash.** Cherry-picking creates a
new commit (new SHA, same diff and message) on `main`. `sync` uses
`git cherry -v main <name>`, which compares by patch content rather than SHA, so it
correctly skips commits already merged in a previous `sync` run. This means:

- You can run `sync` as many times as you like over the life of a feature —
  each run only picks up what's new since last time.
- You don't need any separate bookkeeping (no "last merged commit" file to maintain).
- Because it compares actual diffs, a commit you hand-resolve through a real conflict
  may still show up as a candidate again afterward — your resolution rarely produces
  a byte-identical patch to the original. That's expected, not a bug; just skip it if
  it reappears with nothing new to offer.

**If a cherry-pick conflicts**, `dev` opens `$EDITOR` on the repo so you can resolve
the conflict markers yourself. Once you close the editor, it checks whether the
conflicted files still contain markers; if not, it stages them and continues the
cherry-pick automatically. If markers remain, it asks whether to open the editor
again or give up — giving up aborts the cherry-pick and stops `sync` for this run
(anything already synced before that point stays synced; you're still asked about
`dev bump` if so).

### Folder layout

Keep each project's main checkout in its own dedicated folder, for example
`~/projects/foo/main`, because `dev new` puts every feature worktree beside it. Any linked git
worktree counts as a feature branch for `dev sync` and `dev done`, wherever it lives. Because the
worktrees are outside the repository, there is nothing to add to `.gitignore`.

## 4 - Updating feature branches

Feature branches will continue independently to `main` and when `sync` is run it recognises 
previous commits on the feature branch that have already been merged.

However, you may want to update your feature branch to reflect the current `main`.  You do this
by running `dev update` (alias `dev u`) on a feature branch.  This rebases the branch onto the
latest `main` and, once done, force-pushes (safely — `--force-with-lease`, so it refuses if
someone else pushed to your feature branch in the meantime) just that feature branch, never
`main`.

If the rebase conflicts, it's the same experience as a conflicting `sync`: `dev` opens
`$EDITOR` on the repo so you can resolve it, then continues automatically once the conflict
markers are gone, or aborts cleanly if you'd rather give up and try again later.

## 5 - Bumping version numbers

`dev` uses the [Cocogitto](https://docs.cocogitto.io) tool to automatically manage 
versioning. `dev bump` (alias `dev b`) only runs on `main`, and only with a fully
clean working tree — commit or stash everything first.

It will:
 - update the changelog and commit it
 - bump the version number and create a version tag
 - sync the new version into a manifest file, if `.dev-config.toml` has a
   `[version_file]` section (see below) — Cocogitto itself only manages the
   changelog and tag, it doesn't know how to edit a project's manifest
 - push to remote (including the new tag)

If nothing has changed since the last bump, `dev bump` says so and exits cleanly
without pushing anything.

### Syncing a manifest's version field

Since which file holds a project's version (`Cargo.toml`, `package.json`,
`pyproject.toml`, ...) is language-specific, `dev` doesn't hardcode any of them.
Instead, `.dev-config.toml` can declare one:

```toml
[version_file]
path = "Cargo.toml"
pattern = '(?m)^version = "([^"]*)"'
```

`pattern` is a regular expression with exactly one capture group wrapping the
version text — `dev` replaces whatever that group matches with the new version
(a leading `v` is stripped automatically, since git tags often have one but
manifest version fields generally can't). Make sure `pattern` is specific enough
that it can only match the one line you mean — e.g. a plain `version = "..."`
could also match a pinned dependency's version elsewhere in the same file.

## 6 - Finishing a feature branch

When a feature is fully synced into `main` and you're ready to wrap it up, run `dev done`
(alias `dev d`). It must be run from `main`, and not from the feature's own Rex session. A picker
will be displayed showing all current features. When you select a feature `dev` will:
 - if the feature's worktree has a `temp/Follow Ups.md`, ask whether to create tickets from it
   (a Yes/No picker, Yes by default). On Yes it runs `dev tickets` on it first (the same
   interactive flow, so you can capture follow-ups before the worktree is deleted). On No the
   file is left alone, and is deleted with the worktree. If that fails,
   for example the file is invalid or Jira can't be reached, `dev done` stops with nothing merged
   or removed, so you can fix it and re-run. Tickets that already exist default to Skip on a re-run
 - run a version of `sync` repeatedly that focuses on the feature branch only
 - once all changes are added to `main`:
   - remove the git worktree
   - remove the branch locally and in the remote
 - ask whether to run `dev bump` (a Yes/No picker, Yes by default)
 - last of all, if you are in Rex and a session named after the feature exists, ask whether to
   close it (a Yes/No picker, Yes by default)


## 7 - Creating Jira tickets

`dev tickets <file>` (alias `dev t`) turns a Markdown file of tasks into Jira tickets under an
epic, asking before it creates each one. Jira is driven through Atlassian's official CLI,
[`acli`](https://developer.atlassian.com/cloud/acli/), so `dev` needs no Jira credentials of its
own.

### Setup

1. Install and sign in to `acli` (it is only needed for a real run, not `--dry-run`):

   ```
   brew tap atlassian/homebrew-acli
   brew install acli
   acli jira auth login
   ```

2. Tell `dev` which Jira project to use in `.dev-config.toml`:

   ```toml
   [jira]
   project = "PROJ"
   ```

   This is separate from `[ticket]`, which only templates the commit footer. `project` is only
   required when you run `dev tickets` for real.

### The tickets file

```markdown
# Tasks

## Phase 1

### Task 1: Tickets file cannot be parsed

Commit-Type: feat
Commit-Scope: tickets

Why this matters and what done looks like. The body is free text and
runs until the next `##` or `###` heading.

### Task 2: Crash when saving an empty session

Commit-Type: fix
Commit-Scope: session

Steps to reproduce, or why it matters.

## Phase 2

### Task 1: Numbering restarts in every phase

Commit-Type: docs
Commit-Scope: cli

Another body.
```

The rules `dev tickets` enforces:

 - A `# ` title and anything before the first `## ` are ignored.
 - `## Phase N` starts a phase. Every task must sit inside one. Phases only group tasks in the
   file; they are not sent to Jira.
 - `### Task N: summary` starts a ticket, and the text after the colon is the Jira summary. Number
   tasks sequentially from 1, restarting in each phase.
 - Directly under the heading come the `Commit-Type:` and `Commit-Scope:` lines, one per line.
   Both are required and no other keys are allowed.
 - The body must not be empty. Don't use `##` or `###` headings inside it (headings inside fenced
   code blocks are fine).
 - Duplicate summaries are allowed.

The whole file is checked before anything else happens. Every problem is listed as
`file:line: message`, and nothing is created while any remain.

### What gets created

 - **Type:** `Commit-Type: fix` becomes a Bug. Everything else becomes a Task.
 - **Description:** the body as plain text (Markdown is not rendered by Jira), followed by the
   `Commit-Type` and `Commit-Scope` lines so they stay with the ticket.
 - **Assignee:** you (`@me`), for tickets and for any epic `dev` creates.
 - **Parent:** the epic chosen below.

### Running it

Check the file first. `--dry-run` validates it and prints every ticket as it would be created,
without contacting Jira:

```
dev tickets tasks.md --dry-run
```

Then run it for real:

```
dev tickets tasks.md
```

`dev` will:
 1. Check that `acli` is installed and signed in.
 2. Show the 50 newest open epics in the project, with **Create new epic** first. A new epic only
    needs a summary. Every ticket in the file goes under the one epic you pick.
 3. Go through the tickets in file order and ask **Create / Skip / Quit** for each.
 4. Print a summary of what was created (with links), skipped, already existed, failed, and not
    reached.

If a ticket fails to create, `dev` shows `acli`'s error and asks **Retry / Skip / Quit**. If any
ticket ends up failed, the command exits non-zero after the summary.

### The log file

After a real run, `dev tickets` also saves what it did next to the tickets file, as
`<name> Tickets.md`: `dev tickets temp/Tasks.md` writes `temp/Tasks Tickets.md`. It is still
printed to the terminal as well. The file has the epic key and one table per phase, in file order,
so a person or an agent can match each task to its ticket by phase and task number:

```
# Tickets for Tasks.md

Epic: PROJ-9

## Phase 1

| Task | Summary | Status | Ticket | URL / Error |
|------|---------|--------|--------|-------------|
| 1 | Add export | created | PROJ-10 | https://jira.example.com/browse/PROJ-10 |
| 2 | Crash on save | existing | PROJ-3 | https://jira.example.com/browse/PROJ-3 |
| 3 | Slow startup | failed |  | the error from Jira |
```

`Status` is one of `created`, `existing` (already under the epic), `skipped`, `failed` or
`not reached` (you quit first). It is overwritten on every run, and a re-run lists tickets that
already exist with their keys, so the latest file always has the complete mapping. It is written
even when some tickets failed. `--dry-run` writes nothing. `dev done` runs `dev tickets` on
`temp/Follow Ups.md`, so it leaves `temp/Follow Ups Tickets.md` the same way.

### Recording the tickets in the tasks file

`dev tasks update <file>` writes each ticket's URL back into the tasks file, using the log that
`dev tickets` left beside it. `dev tasks update temp/Tasks.md` reads `temp/Tasks Tickets.md` and
adds one line to each task, right after its last metadata line:

```
### Task 1: Add export

Commit-Type: feat
Commit-Scope: cli
Ticket: https://jira.example.com/browse/PROJ-10

Export results.
```

The full URL is recorded, not the key, so it is clickable and still makes sense if another tracker
is used. The rest of the file is left exactly as it was, including line endings.

- Tasks are matched to log rows by **phase name and task number**.
- Only `created` and `existing` rows with a URL are recorded. The others (`failed`, `skipped`,
  `not reached`) leave their task alone, with a note saying so.
- Running it again is safe: a task that already has the same `Ticket:` line is left alone.
- It is all or nothing. If a log row matches no task (or its phase name appears twice), or a task
  already has a *different* `Ticket:` line, nothing is written and each problem is listed.
- If the log is missing, it tells you to run `dev tickets` first. The log is kept afterwards.

Once a file has `Ticket:` lines, `dev tickets` refuses it as an unknown metadata key. That is
deliberate: its tickets already exist. `dev tickets` and `dev done` never run this for you.

Re-running `dev tickets` is safe. Tickets whose summary already exists under the chosen epic are marked as
existing and default to **Skip**, so you can pick up a run that stopped part way. Choose
**Create anyway** if you do want a duplicate.

### Creating everything without prompts

`--create-all` creates every ticket with no prompting. It needs to be told which epic, with exactly
one of:

```
dev tickets tasks.md --create-all --epic-key PROJ-123          # an existing epic
dev tickets tasks.md --create-all --epic-summary "Q1 export"   # a new epic
```

Passing neither, or both, is a usage error, and so is `--epic-key` or `--epic-summary` without
`--create-all`. In this mode `dev`:
 - checks the epic first (for `--epic-key`, by reading its tickets), so a wrong key stops the run
   before anything is created;
 - **skips** tickets whose summary already exists under the epic, so re-running is safe. There is no
   "create anyway" here;
 - keeps going when Jira refuses a ticket, with no retry. It reports the failure in the summary and
   exits non-zero at the end;
 - prints `Created KEY url` for each ticket and the final summary, but not the ticket previews.

`--dry-run` still wins: with it, nothing is sent to Jira and the epic flags are ignored.
