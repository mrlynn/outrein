# Initiative planning in Roost (WP12)

Open **Roost → Board → Initiative plan**. Enable GitHub in Connections, then enter
`owner/repository#number` or a `https://github.com/.../issues/...` URL. For the Roost
initiative, use `mrlynn/outrein#289`. Import is an explicit read-only operation:
Roost uses the existing `gh` sign-in without handling a token or modifying GitHub.

The importer reads the parent, paginates its native sub-issues, and fetches each
issue's native blocked-by relationships. It does not use the recent-issue feed.
Milestones, labels (including priority), issue bodies and checked/unchecked criteria
are retained. Source identities use GitHub's node ID; names and issue numbers are
locators. A confirmed legacy locator is linked to its existing durable task; an
ambiguous identity fails the transaction instead of duplicating execution history.

Imports deduplicate, including repeated imports by URL. Select a saved initiative
to reopen it, **Refresh from GitHub** to fetch remote changes, or **Reload local
plan** to see new local decisions. All imports and edits are atomic. WP02 records
are reused; no migration or dependency is added. Existing board/assignment/start
records are preserved. The new planning view supplements the current board;
WP04 owns its full initiative-scoped five-column composition and role controls.

## Readiness and source uncertainty

The view says **Dependencies satisfied; launch checks still required**. This is
not execution permission. It never starts, stops, accepts, closes, or merges work.
The existing board launcher has not yet adopted this dependency projection:
WP03 must consume it before launches can be called initiative-aware.

A dependency requires explicit acceptance of its current task revision and latest
recorded deliverable. A named contract gate requires that exact gate's acceptance;
it cannot satisfy a full-package edge. A closed GitHub issue, a zero exit status,
or a successful check alone is not acceptance. WP08 owns the result-review actions
and verification of live branch/artifact freshness. WP12 consumes those durable
records without fabricating checks or adding its own acceptance shortcut.

Source updates conservatively create a new revision when the issue's update marker
changes, including reopening. Divergent local content is retained as a conflict.
Local send-back/revocation, new deliverables, changed revisions, unknown dependencies,
removed source membership and graph conflicts block affected downstream work,
including work behind an accepted intermediate package. Imported dependency cycles
are visible and blocking. Unaffected packages keep their own readiness.

All children being accepted does not finish the parent. The parent's integration
task needs its own current accepted commit, with a decision newer than its children's
acceptance decisions. A new child acceptance invalidates the previous combined
acceptance until the person reviews integration again.

Failed refreshes retain the last known complete relationships. The view distinguishes
refresh-attempt time from the last complete import. An incomplete first import does
not invent empty relationships. Partially fetched child pages retain the successfully
read children; previously imported membership never disappears silently. A complete
source list that removes a child retains it with a reconciliation reason. Failed
relationship pages keep the prior complete list, or remain unknown if none exists.

Imports currently support github.com, direct child issues, up to 20 pages of 100
items per relationship, 30 seconds per request and a 120-second overall fetch limit.
Limits or inaccessible pages are reported as partial/unavailable, not completion.
External prerequisites stay visible; without known dependency observations they
remain conservatively blocked. Local/source content and removed-membership conflicts
must be reconciled with the source; WP04 can add focused reconciliation controls.

## Local planning

Open a package to read its complete instructions and edit prerequisites. Uncheck an
edge to remove it locally, or check a package to add one. An optional gate names a
contract instead of full-package acceptance. Give a reason, **Preview impact**, then
**Save local dependencies**. The preview lists the changed task and downstream tasks,
including active attempts that need review. Self-edges, cycles, unknown/duplicate
prerequisites, unsupported versions and stale confirmation are rejected.

Every override retains its source snapshot, previous override, reason and trusted
local-main-window actor. Refresh never overwrites or publishes it. Changed source
relationships show a conflict; explicitly preview/save against the new source to
reconcile the local plan. **Add local child** creates a durable local task/member
with instructions without creating a GitHub issue. Local children survive refresh.

Active downstream attempts are flagged for review, never killed. Until WP03 pins
per-attempt graph tokens, a source observation newer than an active attempt is
conservatively treated as needing review even if the graph may be equivalent.

## Backend handoff and contract delta

`roost/initiative.rs` is the read/import/preview/save boundary; `initiative/source.rs`
handles read-only transport and parsing. `src/roost/initiative.ts` holds the actual
version-1 IPC projection. These additive DTOs do not replace WP01's proposed board
and launch DTOs. `roost/store.rs` only exposes its two existing insertion helpers
within Roost so a whole import can share one SQLite transaction.

- `Plan.version` is a conservative optimistic token over the current snapshot and
  durable revision/acceptance/override history. It changes even for some unrelated
  records, requiring a fresh preview rather than risking stale execution.
- WP03 must pin `initiativeId` and this token in its prepared launch record, call
  `assert_version`, and verify the selected card's dependency reasons at confirmation.
  These calls belong inside its launch-reservation transaction. This package exposes
  the contract; it does not claim to have implemented WP03's launch ledger.
- Local overrides are stored as a versioned complete replacement of one task's
  effective dependency list, anchored to the original source list. This is the
  atomic representation of WP01's add/remove operations and can express a scoped
  gate change. Both original and replacement remain inspectable.
- Current code deliverables use the latest recorded commit; named contracts use
  the latest recorded contract artifact. Multiple concurrently current artifacts
  per gate are not inferred. WP08 must explicitly record the intended result.
- All six IPC operations require the main window. Imports require existing GitHub
  opt-in before fetching and again before saving. Network calls run outside the
  database lock. Planning mutations accept no caller-supplied actor or permission.

## Evidence and limitations

Tests use synthetic GitHub pages and temporary/in-memory databases. They cover all
sixteen members and the WP01 dependency order; pagination/deduplication/partial
responses; stable legacy identity; rollback; restart; local children; cycle and stale
edit rejection; override conflicts; current/package/named-gate acceptance; downstream
invalidation and explicit parent integration. UI tests cover explicit import,
preview-before-save, invalidation after editing, literal text and failed saves.

The synthetic screenshot route is `?preview=1#roost-initiative` (add `&scheme=dark`).
It uses invented source/agent records, not the user's database. A read-only GitHub
endpoint smoke check confirmed that #289 currently returns children #290–#305.
No live native-app import or provider launch is claimed. Independent verification
and review remain required; author tests and CI are not an independent Verify step.
