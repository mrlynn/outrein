# Roost persistence (WP02)

WP02 implements the local storage boundary from
[the accepted WP01 contracts](roost-contracts-v1.md). The maintainer accepted WP01
when merging PR #306. This package adds migration v69 and a Rust repository API;
it does not change the board's IPC or start an agent.

## What already exists

`board_cards`, `board_ready`, `board_crew` and `board_starts` remain readable and
writable by the current board, `own.rs` and `start.rs`. Existing project references,
Ready dates, choices, Done flags, start timestamps and sessions are untouched.
Database backup/restore and Start fresh continue to operate on the whole database.

The repository is in `roost/store.rs`, also exposed as `outrein_lib::roost_store`
for Rust consumers. This is a persistence API, not an IPC command or plugin SDK.
Methods receive an existing SQLite connection with foreign keys enabled, as
`db::open` provides. No connection to the user's live database is needed for tests.

## Data ownership

```text
source host + node ID -> stable task identity <- legacy card ID (when known)
                             |
                         revisions (immutable)
                             |
               attempts -----+----- deliverables
                  |                       |
          append-only events     acceptance + revocation
                  |
             workspace reference -> available / missing / archived + history

initiative -> members + source snapshots
local assignment revisions / planning overrides stay separate from snapshots
```

Task and initiative IDs are generated locally. Source repository names and issue
numbers are locators; a rename does not create a new task. `import_task` deduplicates
known source identity and updates locators but does not overwrite task content.
Content changes use `revise` with the expected current revision. Revisions keep
predecessor, acceptance criteria, project identity and optional source snapshot.
A task can belong to several initiatives without duplicate execution identity.
An initiative references a separate integration task for its parent acceptance.

Assignments append versions in global, initiative or task scope. An empty override
is different from inheritance. Saving requires the expected prior version. Source
refresh has no operation that overwrites assignments, local overrides or acceptance.

Attempts pin a revision, workspace, plan, agent and job. Each new plan has a new
attempt ID, even if a provider reuses a session ID. A plan cannot create two attempts.
Attempt observations append with an expected sequence; stale writes and terminal
state regressions fail. Transport idempotency keys, capacity reservation, permitted
state transitions and adapter ownership checks are WP03 responsibilities.

Workspaces retain their identity and metadata after becoming missing or archived.
Changing a reference's state does not remove files, stop a process or erase attempts.
Only available references can be used to create an attempt. Available workspace
paths are unique; an archived path can later belong to a new workspace identity.

Deliverables and acceptances have composite foreign keys that prevent accepting
another task revision's artifact. New acceptance requires the current task revision.
Acceptance retains scope (package or named contract), actor, reason, evidence IDs
and limitations. Revocation appends a record; a later task revision does not erase
prior acceptance. WP08 must still verify current deliverable/branch freshness and
obtain the person's decision. Merely recording an artifact or finishing an attempt
never creates acceptance.

Planning overrides retain their original source snapshot and optional predecessor.
Their operation payload is stored as JSON; WP12 validates its domain semantics,
cycles, conflict resolution and effective graph. Superseding an override from a
different task is rejected. A source snapshot cannot replace a local override.

## Compatibility and unknowns

Migration v69 imports existing identities and snapshots local card content. It does
not remove or rewrite legacy rows. Legacy Ready/crew/start identities without saved
content have a null current revision and null source identity. A title or locator
alone never becomes proof of a GitHub node ID. Resolving those mappings belongs to
WP12. Malformed legacy choices remain `legacyUnknown` with their original value;
they are not silently converted to defaults or runnable assignments.

Legacy content/assignment import times are capture times, not invented historical
edit times. Original timestamps remain in the legacy tables. Legacy start records
retain both the original start time and the observation's capture time.

Compatibility triggers capture future writes from the existing board writers:

- Card content edits append revisions; legacy card deletion archives its retained
  task. Done flags remain legacy state and do not fabricate acceptance.
- Crew changes append assignment versions, including inheritance when a choice is
  removed. Existing board default semantics are unchanged.
- Every start insert/update/removal retains a separate raw observation. Historical
  revision/episode attribution remains unknown; these are **not** manufactured
  attempts. The old launcher remains folder-keyed until WP03 adopts explicit plans
  and attempt IDs.

The triggers deliberately use existence predicates rather than `INSERT OR IGNORE`
for task creation: an outer legacy `INSERT OR REPLACE` can override a trigger's
conflict policy. An existence predicate prevents replacement of a durable identity.
Capture failure rolls back the original legacy statement too.

Removing a legacy card or workspace reference does not erase its retained history.
These records remain local and are included in backups. The new archive/history API
is available to the later board UI; this package adds no new archive screen. Whole
app data can still be removed through the existing Start fresh / saved-data controls.

## Transactions and migration failures

Migrations through v68 are unchanged (some manage their own transactions). Starting
at v69, the migration runner wraps schema creation, import and `user_version` update
in one transaction. Failure rolls back new schema/data and leaves the previous
version and legacy rows recoverable. No shipped migration is edited.

Repository operations that span rows use transactions. Task/revision creation,
revision pointer updates, assignment version checks, initiative/integration creation,
and attempt/initial-event creation commit together. Foreign keys and immutable-row
triggers prevent cross-task references and accidental history replacement. Errors
propagate as `AppResult`; nothing is reported as saved after a failed write.

The module does not retry contention or infer success after a database error. A
caller refreshes before attempting a new explicit write. Call multi-row repository
methods outside an existing transaction; they own their transaction boundary.

## Query and handoff behavior

`search` uses ID keyset pagination and a bounded page size (1–100). It includes
archives of any age and treats `%`, `_` and quotes literally. Filters must remain
unchanged between pages. Substring text search scans the selected task set; this
package deliberately does not add an FTS index or a second search service.

`history` and `workspace_history` page by monotonically increasing sequence with a
1–100 limit. Task history references immutable revisions, assignment changes,
attempts/state observations, acceptance/revocation and overrides. Legacy starts
remain separately inspectable. `revisions`, `snapshots`, `overrides`, `acceptances`,
`deliverables` and `attempt` return retained records for their selected identity.
They do not imply those records are current, independently verified or ready to run.

## Verification and failure cases

```text
v68 file + cards/choices/starts
  -> migrate -> exact old rows retained -> reopen -> same IDs
  -> injected mid-migration conflict -> rollback -> v68 recoverable -> retry upgrade

new task -> revision pointer / history
  -> injected insert or pointer failure -> no partial task, revision or event
  -> stale expected revision -> explicit conflict

attempt + initial event -> injected event failure -> neither survives
terminal attempt -> late running observation -> rejected
workspace missing -> history retained / new attempt rejected

source refresh -> snapshots append -> local assignments/acceptance/overrides retained
archive -> keyset pages -> no Today cutoff or wildcard interpretation
```

The new tests cover these paths, repeated source imports, old writer compatibility,
malformed legacy data, foreign-key mismatches and restart persistence. The first
upgrade test was run before v69 existed and failed with `no such table: roost_tasks`.
No existing tests, checks, permissions, CI configuration or dependencies are changed.

## Not in scope

- GitHub fetching, identity reconciliation and dependency readiness: WP12.
- Agent capability resolution and assignment controls: WP05.
- Starting/stopping agents, idempotency keys, capacity and restart reconciliation: WP03.
- Archive/history screens and initiative board rendering: WP04.
- Native Goal integration: WP06; result review/freshness decisions: WP08.
- An artifact store or a general workflow framework: unnecessary for this persistence boundary.

These follow-ups already have work packages; no additional TODO or dependency is
introduced. This is maintainer-directed migration work with Codex attribution,
not an Outrein-first model attempt. Independent review remains required.
