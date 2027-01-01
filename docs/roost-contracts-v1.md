# Roost central-board contracts, version 1

Status: **proposed; independent review and maintainer acceptance pending**.
WP01: [#290](https://github.com/mrlynn/outrein/issues/290), initiative
[#289](https://github.com/mrlynn/outrein/issues/289). This is the implementation
addendum to the PRD published in the parent issue. It defines the M1 boundary;
it does not claim the commands below exist today.

The user operates the initiative from Roost: import, assign, inspect readiness,
launch, supervise, review, accept or send back. GitHub stores published issues;
Roost owns local execution decisions. Keep Ideas, Ready, Working, Checking and
Done. A column is a projection, never the authority for permission or acceptance.

## Artifacts and compatibility

- [`contracts.ts`](../src/roost/contracts.ts): versioned DTO proposal, no runtime registration.
- [`centralBoardV1.ts`](../src/roost/fixtures/centralBoardV1.ts): synthetic copy of the
  sixteen-package graph and public readiness cases. All source IDs and agent
  identities are invented; issue numbers retain the mapping to #290–#305.
  Exported values contain only JSON data and can be serialized for Rust tests.
- [`contracts.test.ts`](../src/roost/contracts.test.ts): public specification checks.
  These check fixture consistency and the dependency acceptance rules, **not**
  the current application's readiness, persistence, launch or security behavior.
  Implementation packages must test their real handlers against these cases.

Version 1 is additive to `RoostBoard`, `RoostCard`, `RoostWork` and `RoostPlan`
in `src/api.ts`. Do not reinterpret an existing card ID as an attempt ID or
replace the existing source adapters in WP01. New DTOs have no consumers yet.
A wire envelope with an unsupported version fails before any mutation. Unknown
required enum variants are reported as unsupported, not cast to a known state.
IDs are opaque, locally generated stable strings; do not derive local primary
keys from a title, path, mutable repository name or provider session ID.
Timestamps are Unix milliseconds. Event ordering uses a sequence, not clocks.

## Ownership and identity

| Record | Owner / rule |
| --- | --- |
| Published issue title, body, state, milestone, priority, parent/sub-issue and blocked-by links | GitHub observation, identified by host and stable node ID; repository/number retained as locators |
| Initiative | Local identity points at the parent source; imports deduplicate across pages and refreshes by source identity |
| Task | Stable local ID; source may be null for local tasks; one task may appear in multiple initiative projections without duplicated execution |
| Task revision | Immutable content snapshot: instructions, criteria and project binding; content edits create a revision, never rewrite past attempts |
| Source snapshot | Completeness, unresolved references and observation time; partial import never deletes missing tasks or invents an empty dependency list |
| Roles/defaults | Local build/test/review choices; GitHub human assignees remain separate |
| Graph overrides | Local additions/removals plus original source snapshot and reason; refresh surfaces conflict instead of overwriting or publishing |
| Attempt, workspace, launch plan, evidence, acceptance | Local records, separately identified and retained after archive |

Import follows explicit parent/sub-issue and relationship endpoints, including
pagination. The existing recent-issue feed is not sufficient. Preserve a stable
node mapping across repository renames/transfers when the source confirms it;
otherwise leave identity unresolved. An inaccessible issue remains visible with
its last known data. Imported issue closure is an observation, not local success.

A failed refresh and an incomplete graph are different. A complete cached graph
can still support local work, with its observation time and failed refresh shown.
Unknown dependencies or an unresolved override block affected starts. They do
not disable unrelated tasks. A refresh never grants consent or starts a worker.

## Assignments and capabilities

Resolve task override, then initiative default, then global default before planning.
An absent initiative default inherits the global default. An explicit empty override means unassigned;
it does not fall back to defaults. Batch assignment returns per-task outcomes
and never starts work. Multiple candidates may be assigned to a role, but the
person selects exactly one agent when preparing a launch. A fix explicitly
selects an agent; it may suggest the builder but must not silently choose one.

An agent ID names a configured agent/profile, not just a provider. Disabled sources
cannot launch even if their capability probe previously succeeded; unknown capability
versions are unsupported and leave existing observations visible. Availability,
startable jobs, observation, opening a session and stopping an owned session are
separate capabilities. Installation alone does not imply consent or capability.
An observe/copy-only agent stays visible as such. No automatic fallback to a
different provider or model. Selection is revalidated at launch. Resume, evidence
collection and usage reporting are independent optional capabilities, not implied by
Start or Stop.

Reviewer independence is unknown unless there is positive provenance and a
reviewer uninvolved in the plan, checks and substantive work. Different agent
names, models or accounts are not proof. A verified claim must retain its basis
in the evidence reference. Self-reported PR proof remains `importedReport`.

## Dependencies and acceptance

An edge points from a task to its prerequisite. Effective graph = latest complete
source relationships plus persisted local overrides. Reject self-edges and
cycles before saving; preview downstream impact. Local removals cannot silently
waive an acceptance requirement: the user records the reason and sees the change.
No new GitHub write path is part of M1.

A package requirement needs explicit acceptance of the prerequisite's **current
task revision and current deliverable**. A named contract requirement may instead
use acceptance of that exact gate and artifact. A contract acceptance never
satisfies full-package completion. Changing an edge from package to contract is
an explicit, reasoned planning decision, not an implementation shortcut.

An acceptance records actor, reason, evidence references and limitations. Missing
checks remain missing even if a person accepts manually. There is no fabricated
pass, automatic PR merge, issue closure or launch. Send-back, reopening an accepted
local result, or changing its revision/deliverable invalidates acceptance for
readiness; retain the previous decision. A remote reopen also creates an attention
item and blocks starts using the old acceptance until reconciled.

Graph edits, changed prerequisite revisions and revoked acceptance invalidate
prepared downstream plans. Already-running downstream attempts are flagged for
human review; do not kill or silently restart them. WP15's `m1-board-journey`
is an early release acceptance gate, distinct from finishing all of WP15 in M4.
An initiative also references its own integration task/revision and criteria. All
children passing does not accept the parent: assemble the selected deliverables,
check the combined revision and record explicit integration acceptance.

## Proposed command boundary

Names below are semantic operations, not registered Tauri command names. Existing
main-window checks, approval boundaries and filesystem protections remain in force.
The backend obtains the actor from the trusted local interaction, not an agent's
claim. Mutations use expected versions and return a conflict without partial work.

| Operation | Inputs / result / invariant | Owner |
| --- | --- | --- |
| Import initiative | parent locator → initiative and paginated source observations; read-only remote access | WP12 |
| Read board | initiative ID → cards, effective roles, freshness, graph version, reasons and counts | WP04 |
| Revise task | task ID, expected revision, bounded edits → new immutable revision | WP02 |
| Assign roles | selected task IDs, expected assignment versions, selections → per-task results; no launch | WP05 |
| Preview/save dependencies | expected graph version, local changes, reason → impact/cycle/conflict result; atomic save | WP12 |
| Prepare launch | task revision, job, selected agent, target deliverable → expiring `LaunchPlan` or reasons | WP03/WP05 |
| Confirm launch | `LaunchRequest` → stable attempt ID or typed rejection; atomically reserve capacity | WP03 |
| Observe result | `ResultMessage` → deduplicated, attributed observation or quarantined/unresolved record | WP03 |
| Stop/open | attempt ID → act only through supported adapter and confirmed ownership | WP03/WP14 |
| Review result | revision/deliverable → evidence with provenance, freshness, limitations and actions | WP08 |
| Accept/send back | `ReviewDecision`, expected current revision/deliverable → append decision; no automatic start | WP08 |
| Plan/start ready selection | selected revisions + graph/assignment versions → preview, explicit confirmation and individually reserved attempts | WP13 |

Launch plans show task criteria, project, exact revision, workspace, chosen
agent/model and permission summary. Native plans also show profile, pinned model
reference, setup/check commands, turn/time budgets and the in-app approval route.
A policy-version change invalidates a prepared plan; no plan freezes a revoked grant. Test/review/fix pin the deliverable being
examined; build can start without one. Expiration is backend policy; every plan
has a concrete expiry and is revalidated regardless of time left. Permission
summaries describe existing policy; they do not carry new grants or persist
source permission-request text. Never include the whole parent PRD or sibling
package bodies in the worker prompt. Reject oversized input explicitly rather
than silently truncating acceptance criteria.

Graph/assignment versions are conservative optimistic concurrency tokens: any
change may require a fresh preview. Conflict reasons identify the affected scope;
unaffected tasks can immediately prepare a fresh plan. Acceptance records pinned
in the plan are rechecked against current revision/deliverable at confirmation.

## Attempt lifecycle, restart and retry

Persist a launch reservation before spawning a process. Count starting, running,
waiting and reconciling attempts against the existing two-session global limit
and one-per-task limit. Capacity reservation and idempotency lookup are atomic.
Prepared plans alone consume no slot. A repeated idempotency key for the same
plan returns its existing attempt; reuse with different payload is a conflict.

| Situation | Required result |
| --- | --- |
| Plan prepared, no confirmation | No attempt or process |
| Confirmation delivered twice | One reservation/attempt and at most one launch |
| Process creation fails conclusively | `launchFailed`, diagnostic retained, reservation released |
| Crash after reservation, spawn outcome unknown | `reconciling`; keep slot until adapter proves what happened; never blindly respawn |
| Restart finds the same owned execution episode | Reattach to the same attempt; session identity alone is insufficient |
| Restart cannot establish ownership/liveness | Unknown/reconciling plus recovery action, not success/failure inferred from absence |
| User retries after a terminal attempt | New plan, key and attempt even if the provider reuses its session |
| Duplicate/out-of-order result | Deduplicate by adapter/event ID; non-increasing sequence cannot regress state |
| Old attempt reports after retry | Attach to old attempt only; current task projection does not regress |
| Result revision/session disagrees with attempt | Retain unresolved diagnostic; do not attach evidence to a guessed task |
| Process exits zero without a check result | Finished attempt, missing evidence, no acceptance |
| Stop requested but not confirmed | Retain active/reconciling status and capacity until confirmed |

Terminal episodes cannot be reopened by a late “running” message. Reconnect is
not retry. External observations without a known attempt remain observations;
never fabricate a historical owned attempt. Archive hides a task, not its
revision/evidence history. Workspace cleanup is explicit and must preserve dirty
work; a missing workspace never erases the attempt. Native Goal launch adopts
one workspace owner and must not create nested worktrees. Its in-app plan approval
must remain intact; headless self-approval is not an equivalent implementation.

## Board projection and review

Use current immutable revision plus effective graph, capabilities and live
attempts to compute the board. Ideas: not prepared; Ready: runnable selected job;
Working: active episode; Checking: result needs review; Done: current full-package
acceptance. A contract-gate acceptance alone does not move a package to Done.
Blocked and needs-you are badges/reasons, not additional columns. Persisted drag
intent cannot authorize a launch or create acceptance. Unknown liveness stays
visible and needs attention. Readiness is job-specific; a completed implementation
can still need a selected test/review agent.

Evidence is revision/deliverable anchored. Display observed native checks,
imported reports and manual entries distinctly. Show stale and absent proof;
do not collapse inconclusive into pass or fail. Send-back records bounded feedback
and invalidates acceptance; Start fix is a separate confirmed launch. External
approval prompts open in the owning tool. The one exception is a shell command
that Claude Code, or a Codex thread started by Roost, asks about: once the
person turned that on, their own click in the main window allows it once or
says no ([how](roost.md#answering-claude-code-from-roost)). Roost never answers
by itself, and every other kind of request stays in the owning tool.

## Migration and handoff boundaries

WP02 appends migrations; never edits shipped migrations. Map legacy card IDs to
stable tasks without deleting cards. Preserve historical starts as legacy records
when episode/revision attribution cannot be established; do not invent complete
attempt history from folder-keyed `board_starts`. New attempts receive explicit
revision/workspace identity. Test old database reads and repeatable import before
switching projections. No database migration is included in WP01.

After this contract gate is accepted, a valid M1 implementation order is:

1. WP02 (#291): durable tasks/revisions/attempts/workspaces.
2. WP05 (#294): role/capability model (independent of WP02 after WP01).
3. WP12 (#301): import, effective graph and local planning, after WP02.
4. WP03 (#292): launch ledger/reconciliation, after WP02/WP05/WP12.
5. WP04 (#293): initiative board and WP06 (#295): native Goal adapter.
6. WP08 (#297): result review and WP13 (#302): confirmed ready-task scheduling.
7. WP14 (#303): typed attention/recovery after WP13.

WP15's M1 slice runs throughout: import all 16; assign roles; launch two independent
packages including native local; explain blocked/third task; review/send back;
accept a prerequisite; verify readiness changes without autostart; restart with
no duplicate launch. Synthetic adapters precede any supervised real-task trial.
No actual issue is closed merely to stage this scenario.

## Review and acceptance record

Author: Codex architecture/acceptance-check work; no Outrein attempt made. Proposed
size/risk from #290: M/medium design. Reviewer nominated by the maintainer: **Grok Bot; review pending**.
Separate exact-commit verifier: **unassigned** (the author is not independent). No claim
of contract agreement, independent verification, runtime support or model delivery.

Before dependent runtime work, a person other than the author reviews these public
checks and the contracts, and the maintainer accepts the gate. For real Outrein
attempts, follow [Project Bootstrap](project-bootstrap.md): eligibility, qualified
model, isolated worker, approved in-app plan, limits and separate review. This
contract does not waive those requirements or grant permission to an adapter.

### Handoff to Grok Bot

Review WP01 only; do not implement M1 or claim runtime behavior from these fixtures.
Read this addendum, the types, fixtures, public checks and #290's acceptance criteria.
In particular, examine source/local ownership, immutable identities, partial gates,
acceptance freshness, idempotent launch, uncertain restart state and result attribution.
Check that WP02, WP05 and WP12 can consume these boundaries without inventing policy.
Report blocking criteria and unresolved design questions to the maintainer. Keep
unknowns explicit. The Grok Bot role in Project Bootstrap is a second reading after
independent exact-commit verification, without building or running the candidate.
No such independent verification has yet been recorded. Maintainer acceptance is
still required; neither the nomination nor a green author-run suite accepts the gate.
