# Follow Ups

Items deliberately left out of scope for the CLI build-out, tracked so they are not lost.

## Phase 1

### Task 1: Cannot upload results to Google Sheets from the CLI

Commit-Type: feat
Commit-Scope: cli

Add `results export-sheets` and its credential handling (`settings set`, env vars or a
permission-restricted config file). The designer has this feature
(`StorageClientTrait::upload_to_google_sheets`); the CLI excludes it from v1 because of the OAuth
interaction.

### Task 2: Cannot run many commands in one load-save cycle

Commit-Type: feat
Commit-Scope: cli

Add `kestrel batch`, which runs many commands from stdin or a file in a single load-save cycle.

### Task 3: `introspect` command removed and not replaced

Commit-Type: feat
Commit-Scope: cli

The old stub is removed. Revisit when `kestrel_introspection` has content.

### Task 4: No way to see what a session changed from its base snapshot

Commit-Type: feat
Commit-Scope: cli

Add `kestrel session diff`, a structural diff of the session against its base snapshot.

### Task 5: Only one session per project

Commit-Type: feat
Commit-Scope: project

v1 has one session per project. Support multiple named sessions per project.

### Task 6: Scripts cannot discover the JSON shape of spec types

Commit-Type: feat
Commit-Scope: cli

Add `kestrel schema <type>`, printing the JSON schema for spec types so scripts can build `--json`
payloads. Needs a `schemars` derive across `kestrel_spec`, which is not used anywhere yet.

### Task 7: Balances and inflation options cannot be renamed

Commit-Type: feat
Commit-Scope: spec

`ProductContext` only has add and delete for these. Rename needs reference rewriting and
dependency checks. Also, `delete_inflation_option` has an unfinished dependency-check TODO.

### Task 8: Remote backend is a stub

Commit-Type: feat
Commit-Scope: storage_client

The CLI is built against the storage and runtime client traits so a remote implementation can be
added later; both remote clients are currently stubs.

### Task 9: No common type for the five specifications

Commit-Type: refactor
Commit-Scope: spec

Nothing bundles them today. Runs take `MainRequest` (product and transitions) plus a separate
`Option<(ReserveSpecification, RBCSpecification, ReportingSpecification)>`, repeated about 15
times across `kestrel_serial_runtime`, `kestrel_parallel_runtime` and `kestrel_runtime_client`.
`kestrel_storage_client::SessionData` and `kestrel_project::SnapshotSpecs` are two more copies of
the same data. Define one bundle in `kestrel_spec` and adopt it in all of them. `SessionData` can
embed it with `#[serde(flatten)]` to keep the session JSON unchanged.

### Task 10: Snapshots with the same name load nondeterministically

Commit-Type: fix
Commit-Scope: storage_client

`load_snapshot` takes the first directory whose name matches, in `read_dir` order. `session save`
refuses to make a duplicate, but an import or a hand-made folder can. Pick a deterministic rule,
or reject duplicates when listing.

### Task 11: `.sessions/lock` is left behind after `session discard`

Commit-Type: fix
Commit-Scope: storage_client

The folder remains, holding only the lock file. Deleting the file would race with a process that
holds or is waiting on it, so removing it safely needs a different locking approach.

### Task 12: Every CLI failure exits 1

Commit-Type: feat
Commit-Scope: cli

Except a run that is not valid, which exits 3 (Phase 2). Distinct codes for the failures scripts
branch on, such as not found, conflict and locked, would save them parsing the JSON error.

### Task 13: No `KESTREL_FORMAT` environment variable

Commit-Type: feat
Commit-Scope: cli

`--format` is the only global flag without an environment fallback, so a script that wants JSON
must pass it on every call.

## Phase 2

### Task 1: `PopulationFilter::Query` ignores its query string

Commit-Type: fix
Commit-Scope: serial_runtime

The serial engine runs every cell whatever the text says (`kestrel_serial_runtime/src/lib.rs`;
the designer's population chooser says so too). The CLI therefore has `--cell ID` for a single
cell and nothing for a subset. Add a subset flag once the runtime filters on the query.

### Task 2: Run result does not say which execution strategy was used

Commit-Type: feat
Commit-Scope: cli

`--threshold` and `--limit-state-visits` are accepted, but `validate` and `run` do not print which
was used.

### Task 3: No timing breakdown or progress in JSON mode

Commit-Type: feat
Commit-Scope: cli

Progress is drawn only on a terminal's stderr, and there is no whole-run timing breakdown.

### Task 4: No command for illustrations

Commit-Type: feat
Commit-Scope: cli

`process_illustration_request` (a single cell, with a state trajectory and progress per step) has
no command. Add one if scripts need it.

### Task 5: Outputs are not tied to a session revision or snapshot

Commit-Type: feat
Commit-Scope: project

Outputs go to `<project>/outputs/` and are overwritten by the next run, so nothing records what
produced them. Needed to compare runs.

### Task 6: Exit code 3 covers two different failures

Commit-Type: feat
Commit-Scope: cli

An engine refusal and a missing input both exit 3. Splitting them is cheap if scripts need to tell
them apart.

### Task 7: `KESTREL_PROJECT_SNAPSHOT` makes `validate` and `run` skip the session

Commit-Type: feat
Commit-Scope: cli

Naming a snapshot counts as choosing it. A separate source flag (`--source session|snapshot`)
would make the choice explicit.

### Task 8: Output paths in a run result are absolute

Commit-Type: fix
Commit-Scope: cli

They are under the projects folder. A script that moves the project or compares results across
machines has to rewrite them.

## Phase 3

### Task 1: Balances and inflation options cannot be renamed

Commit-Type: feat
Commit-Scope: spec

`ProductContext` has only add and delete for these. A rename needs every reference rewritten
(events, relationships, reserves, reporting, transitions) and the dependency checks. Meanwhile a
script can add the new name, edit the users and delete the old one. See Phase 1, Task 7.

### Task 2: `kestrel batch` would make many edits cheaper and atomic

Commit-Type: feat
Commit-Scope: cli

Each `edit` is its own read-modify-write of the session and reruns the specification checks. Many
edits in one load-save cycle would be cheaper and could be atomic. See Phase 1, Task 2.

### Task 3: No `edit` commands for reserves, RBC, reporting and transitions

Commit-Type: feat
Commit-Scope: cli

Originally T10, not done; the edit logic has been in `kestrel_spec` since Phase 4. Per-entity
commands like those for the product are missing, so those four specifications can only be replaced
whole, with `session show --spec` and `session set --spec`. Build both only when a script needs
them.

### Task 4: Validation has gaps

Commit-Type: fix
Commit-Scope: project

- Input references are checked only for the product specification. A transition, reserve, RBC or
  reporting reference to a `cells.csv` column or table field is not.
- `sub_state_allocation` in the transitions specification is not checked.
- Expressions are checked for the names they use, not for being well formed or sensibly typed.
- `validate` can create or refresh `inputs/.encoded_tables`, because reading the tables to check
  them does so. It is not a pure read.
- Edits run only the specification checks, not the input ones, so an edit that adds a reference to
  a column that does not exist is accepted and then reported by `validate`. Measured on SelfGuard
  the specification checks take microseconds and the input checks about 0.1 s.

### Task 5: Edit results do not say what changed

Commit-Type: feat
Commit-Scope: cli

`edited` names the entity, and `dirty` says the session differs, but there is no diff.
`session diff` (Phase 1, Task 4) would cover it.

### Task 6: `session set` takes no `--json` schema

Commit-Type: feat
Commit-Scope: cli

Scripts learn payload shapes from `session show --spec`. See `kestrel schema` (Phase 1, Task 6).

### Task 7: `invalid_payload` always names the product specification

Commit-Type: fix
Commit-Scope: cli

It says `product` even for a balance, event or inflation payload, so its message is slightly off.
The code and exit code are right.

### Task 8: `edit_invalid` is never printed as an error

Commit-Type: refactor
Commit-Scope: cli

A refused edit is a result on stdout, so the `edit_invalid` code in `output.rs` is a fallback
only. Remove it or make it reachable.

## Phase 4

### Task 1: Designer and CLI on one project at the same time conflict

Commit-Type: feat
Commit-Scope: designer

Phase 4 assumes a user uses one or the other. If the CLI edits the session while the designer has
it open, the designer's next write fails with `session_conflict`, which it shows as an error and
does not retry. Handling it properly means offering to reload from disk or overwrite, or a lock
the designer holds only while it has the project open (which a crashed designer would leave
blocking the CLI).

### Task 2: No problems list in the designer

Commit-Type: feat
Commit-Scope: designer

Show the current problems of the specifications as the user edits, from
`Project::validate_specs` (microseconds) over the in-memory session. Phase 4 shows problems only
when the user runs (`Project::check`). Needs design: where the list lives, how a problem leads to
the page that fixes it, whether Run is disabled while it is not empty, and how it reads for a user
who is mid-way through building (an event added before the balance it needs). Edits stay unrefused
in the designer, unlike the CLI.

### Task 3: Open "Last Session" by double-click

Commit-Type: feat
Commit-Scope: designer

Opening is by picking from the list and pressing Next, and Next with nothing picked resumes Last
Session. Whether a double-click on a project should open it directly was left open.

### Task 4: Discard prompt on opening a snapshot is shown only for unsaved changes

Commit-Type: fix
Commit-Scope: designer

It appears only when Last Session has unsaved changes, not whenever one exists. Say if the
stricter reading is wanted.

### Task 5: "Discard changes" goes to the latest snapshot

Commit-Type: fix
Commit-Scope: designer

It should go to the snapshot the work was based on, as `session discard` does.

### Task 6: Edits made during a save or discard are lost

Commit-Type: fix
Commit-Scope: designer

They are lost if they land between the write queue flush and the reload (milliseconds). Closing
the gap needs the editing guards to refuse while a save is running.

### Task 7: Run pages do not show warnings

Commit-Type: feat
Commit-Scope: designer

Only errors stop a run and only errors are listed.

### Task 8: Illustrations are checked as a cashflows run on the serial engine

Commit-Type: refactor
Commit-Scope: project

The facade has no check of its own for an illustration request.

### Task 9: Times in Last Session are UTC

Commit-Type: fix
Commit-Scope: designer

Like the snapshot times beside it. Show local time.

### Task 10: No automated UI tests for the designer

Commit-Type: test
Commit-Scope: designer

The guards in `session_access`, `prepared_run` and the pages are covered only by the manual
checklists. A headless harness is its own piece of work.

### Task 11: User docs' "Layout of the projects" section is out of date

Commit-Type: docs
Commit-Scope: designer

Snapshot folders hold five specification files and the project folder has a hidden folder for the
working copy.

### Task 12: Web and mobile compile but do not work

Commit-Type: feat
Commit-Scope: runtime_client

The remote storage and runtime clients are stubs.

### Task 13: CLI has no command for Google Sheets upload

Commit-Type: feat
Commit-Scope: cli

The designer's upload now goes through `Project::upload_to_google_sheets`, a pass-through, and the
CLI still has no command for it. See Phase 1, Task 1.

### Task 14: A refused edit still queues a write

Commit-Type: fix
Commit-Scope: project

For instance a balance delete that has dependents. It writes the unchanged working copy and
touches its modified time.
