# Roost WP05 internal adapter interface

WP05 (#294) builds on accepted WP01 and WP02. It adds assignment resolution and capability advertisements around the existing external launch path; it does not introduce a public plugin SDK or additional execution authority.

## Existing paths reused

`store::assignment` reads the append-only WP02 assignment versions. `assignment::resolve` takes an optional task and initiative and resolves task override → initiative default → global default. Explicit empty overrides stop inheritance; malformed legacy values fail closed. Candidate order and unavailable identities are preserved. `fix` resolves the builder role only for suggestions and version tracking; the person explicitly chooses any supported agent for each fix.

The current legacy board projects task/global assignments. The initiative-scoped WP04 board must pass its explicit initiative ID to `resolve`; WP05 does not guess an initiative when a task belongs to several. Legacy Clear still means inherit, including overrides written through the WP02 repository API. New empty overrides remain expressible in that API; dedicated override controls belong to WP04.

`tools::Capability` mirrors the WP01 v1 fields. Enabled status and availability are separate from supported operations. Unknown versions, missing capabilities, disabled sources and unavailable commands cannot launch. Probe results never erase assignments, work or evidence. Per-session open/stop applicability must still be checked by the owning operation.

| Adapter | Start | Observe/open | Stop owned | Resume owned | Evidence / usage | Model |
| --- | --- | --- | --- | --- | --- | --- |
| Claude Code / Codex | build/test/review/fix when enabled and command available | Existing session paths | Existing ownership checks | false | imported reports / false | null: provider configuration |
| Outrein / profiles | none until WP06 | Existing native paths | false through this adapter | false | native checks / native usage | Saved profile default, or null |
| Notes-only | none | Existing notes/go-to path, subject to session availability | false | false | imported reports / false | null |

A capability is descriptive, not permission. A null model is unknown/default, never a claim of model independence. The native profile's backend-qualified model is read without changing profile settings or launching a model.

## Preparation and confirmation

```text
assignment versions -> effective candidates -> explicit selected agent
                                                    |
capabilities (enabled, available, job, version) ------+
                                                    v
                                      existing start::plan checks
                                                    v
                                  Prepared { plan, assignment, capability }
                                                    v
                confirmation -> recompute and compare whole Prepared
                                                    v
                       existing ownership/capacity/worktree/provider path
```

No-default and multiple-candidate screens request an explicit selection. A single assigned supported provider can be preselected but still requires the existing confirmation. Selection outside a nonempty assignment is rejected by the backend for build/test/review. Fix permits any supported agent, but never preselects even a single suggested builder. Assignment IDs/versions prevent an ABA reassignment from validating an old preview. The IPC payload retains the old plan fields and adds required backend assignment/capability snapshots; older payloads fail deserialization. UI fixture types allow omitted snapshots solely for synthetic previews.

## Provider conformance checklist

- Advertise v1 only; reject unsupported versions before launch.
- Separate source consent, capability support and current probe availability.
- Preserve the assigned identity and model; never choose another provider on failure.
- Reading assignments, ingesting notes and probing capabilities must start nothing.
- Preview and confirm the same selected provider and effective assignment versions.
- Keep provider sandbox/approval handling, main-window restriction, two-session and one-card limits, and owned-only Stop intact.
- Report unknown runtime state honestly; retain last-known work when a probe fails.
- Keep native check evidence distinct from imported reports and unknown model identity.

## Verification and failure behavior

| Path | Failure | Coverage / user behavior |
| --- | --- | --- |
| Assignment projection | Missing agent or explicit empty override | UI resolver regressions preserve the selection; no fallback |
| Scope resolution | Inherited/default/task changes | Rust tests cover precedence, empty override, Clear and version changes |
| Capability validation | Disabled, missing, unknown version, unknown availability, observe-only | Rust and UI tests reject start; card retains copy/explanation |
| Preview switch | Prior provider's plan still pending | Existing UI assertion retained: Start disabled until replacement preview |
| Reassignment | Old preview after assignment changes | Versioned resolution equality changes; backend compares complete Prepared |
| Observation | Probe cannot find command | Capability becomes unavailable without deleting existing work |

Three new UI regressions were run against the WP02 helper and failed before this implementation, then passed against WP05. Existing tests were updated only under the maintainer's explicit exception for removing fallback behavior; permission, ownership and confirmation assertions remain.

## Not in scope

WP03 owns durable launch requests/idempotency, dependency readiness and reconciliation. WP04 owns the initiative-scoped board and explicit override controls. WP06 owns native launch, model/check/setup/budget confirmation and the existing in-app approval path. Those packages remain necessary for the complete M1 scenario. No migration, new dependency, GitHub mutation path, provider permission change or automatic start is added here.

## Review handoff after main integration

The maintainer supplied Grok Bot's read-only review of `61d535d`: no WP05 code blockers, with rebasing and exact-commit verification required before acceptance. That review is not independent execution of the checks. The current head requires renewed review/verification; the verifier remains unassigned and the PR stays draft.

| Finding | Disposition / owner |
| --- | --- |
| N1: Fix selection disagreed with the contract | Maintainer chose any supported agent with builder suggestions. Implemented in UI and backend; explicit choice is required even with one builder. Added negative capability checks and a switch-away/back pending-preview regression. |
| N2: version-checked Assign roles command | WP04 #293 owns the versioned command and batch outcomes, backed by WP02's CAS repository API. The legacy `board::choose` path remains last-write-wins; WP05 does not claim otherwise. |
| N3: initiative defaults at launch | WP04 #293 must pass explicit initiative context to the resolver. No guessed initiative in the legacy board. |
| N4: plan expiry | WP03 #292 owns expiry and durable launch reservations. |
| N5: confirmation-to-launch race | WP03 #292 must revalidate/reserve at the execution boundary. WP05 does not claim to close this pre-existing gap. |
| N6: coarse capabilities / probe errors | Follow-up adapter hardening: distinguish per-session Open applicability; preserve last-known board state on database/probe failure. Unknown native/notes availability is intentional rather than an invented success. Do not infer that `openSession` guarantees a usable window for every session. |
| N7: command-level confirmation coverage | Added UI switch-away/back coverage. Direct `roost_start` command integration and reservation race tests remain WP03 #292 work. Existing main-window, permission and ownership checks remain intact. |

Main integration preserves #309's owned pushed-branch carry-on path with WP05's capability gate and backend validation. Main's #288 Claude permission-answering implementation is retained unchanged. A new carry-on regression covers invalid capability versions, source disablement, unavailable and observe-only agents, explicit selection and branch ownership.

These dispositions do not mark WP05 or any downstream package accepted. WP01 and WP02 were accepted by the maintainer separately; open/closed issue state is not the source of execution readiness.
