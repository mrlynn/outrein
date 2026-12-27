# Project Bootstrap

Outrein should increasingly build Outrein. We use powerful commercial assistants to bootstrap an open, model-agnostic harness, not to make the project permanently dependent on them. Success is a growing share of real, accepted development work performed by Outrein with open-weight models, at the same quality and security bar.

## Constitution

1. **Open and free by default.** Preserve the project's open-source license and a useful open-weight/local path. Be clear about hardware, inference and hosting costs.
2. **Model sovereignty.** No provider is required for core workflows; compare actual outcomes rather than favoring a brand.
3. **Trust through evidence.** Honest completion states, reproducible acceptance checks, independent review, secure defaults, and human authority over consequential actions.
4. **Privacy and control.** Local-first by default; inspectable and deletable memory, explicit consent for external access, least privilege, no secrets or private history in public traces.
5. **Humanity and craft.** Preserve Pip, the visual language, accessibility, and an approachable experience for both developers and knowledge workers.
6. **Progressive independence.** Give Outrein first refusal on suitable work; increase scope only when evidence supports it. Welcome human and community contributions, regardless of their tools.

The maintainer owns product direction, risk, and merges. Agents may propose changes to this constitution only as a separately reviewed task; never as part of an attempt being measured.

## What exists already (baseline, 2026-12-27)

Repository snapshot: `13ad0841ab2026081174dda7540c492009d1444c`. This is a targeted repository assessment, not a live runtime or security audit.

| Existing capability | Bootstrap use |
| --- | --- |
| [Goal](goal.md) and [headless runner](headless.md): worktree, iterative check, budget, branch and trace | Execute scoped real issues with a maintainer-owned finish line. |
| [Ratchet charter](ratchet.md), [backlog](backlog.md), [cycles](ratchet-cycle.md), [fitness](fitness.md) | Improve the harness from failed attempts. Preserve the existing read-only charter, protected paths, held-out gates and review queue. |
| [Bench](bench.md), [job kits](kits.md), Lab, model qualification and the [model comparison record](model-comparison-record-template.md) | Compare frozen models/harnesses on identical tasks, including knowledge work, without confusing fixture performance with live ownership. |
| [Git practices](git.md), [outside PR policy](outside-pull-requests.md), existing CI | Retain attribution, branch isolation and protected-main workflow. |
| [Sleep and memory](prd-sleep-mode.md), dreams, trace and project brief | Propose reusable lessons or backlog items; do not silently rewrite policy, source or scoring. |

CI on main uses the Frontend/tests/bench and Rust checks plus Outside PR safety; the inspected active ruleset requires a PR and those statuses and blocks force pushes and deletion. It does not require an approving review. Bootstrap therefore requires separate review and explicit maintainer approval operationally; do not claim this is enforced by GitHub. GitHub Actions policy settings and runtime sandbox efficacy were not independently verified in this assessment.

Qualification is mixed: [the stronger model screen](strong-model-qualification.md) reports 5/6 visible and 4/6 newly held-out attempts for Qwen3-Coder-30B-A3B-Instruct-4bit, including both new code-changing tasks, but [the later verification-planning screen](verification-planning.md) reports 0/8 eligible qualified attempts on harder frozen regression tasks. These are different suites and not directly comparable. Do not make an unattended default based on the earlier result. Outrein is ready for **supervised contributor trials**, not proven autonomous maintenance.

There is no reliable development ownership baseline: GitHub account names, commit trailers, and benchmark wins cannot tell who authored the substantive accepted work. Start prospective attribution; do not invent historical percentages.

## One team, multiple ADEs

| Participant | Initial role |
| --- | --- |
| Maintainer | Prioritize, approve scope and risk, own acceptance and merge. |
| Outrein + qualified open-weight model(s) | First implementation attempt for bounded tasks; progressively broader feature delivery. |
| ChatGPT, Claude, other ADEs | Architecture, acceptance design, independent review, and explicit escalation/rescue. Rotate execution based on results; never review your own work as independent. |
| CI and independent evaluator | Objective evidence, not an agent's self-assessment. |

GitHub issues and PRs are the shared work queue. Ratchet is the improvement loop, not a second product backlog or a competing scheduler. Every attempt must have one accountable implementation owner and one independent reviewer.

### Work routing and handoff

1. Triage and confirm the issue is still real. Freeze scope, category, complexity, eligible/risk decision, acceptance criteria and an independent check at the base commit. Use a stable task ID (issue number; if no issue, the primary PR number). Group related PRs into one task; never split work to boost the score.
2. Route suitable work to Outrein first, initially a single supervised Goal. Use an open-weight model actually installed and qualified on this machine. Record the model revision/quantization, backend, harness version, base SHA, context/output settings, clock/token budget and enabled tools. Use the UI's Plan first option for approval.
3. Run in a disposable checkout with no copied .env files, personal data or production credentials; use isolated Outrein app data and a spare OS account or equivalent machine isolation where available. Do not allow all tools or turn off sandboxing to obtain a pass. Existing generic Ratchet project mode documents copying gitignored .env files: do not use it on a secret-bearing checkout. Protect checks, CI, auth, release and policy paths; do not rely on an editable prompt as a security boundary.
4. Require a real behavior change and independently run preregistered checks against the exact candidate head. Capture execution status separately from acceptance. Normal output or an exit code is evidence only for the named check, not correctness. Reject weakening tests or bypassing permissions.
5. Record every attempt (including rejected, cancelled, incomplete, out-of-budget and rescued) before escalating. Submit a draft PR only with permission; give a different reviewer the diff, check results and acceptance rubric. Review feedback is permitted; injecting a fix or detailed solution from another ADE changes the attribution. A human alone approves and merges.
6. Turn recurring failures into reproducible bench cases / Ratchet backlog items, with held-out validation owned by the maintainer. Re-test the failed task with the improved harness only after preserving original results.

### Work tiers

- **Low:** bounded docs, tests, small bug fixes, focused features with objective tests. Outrein first by default.
- **Medium:** cross-module or user-visible features. Outrein first with human-approved plan and stronger regression/UX checks once low-risk evidence supports it.
- **High/restricted:** security, authorization, data migrations with loss risk, evaluator/harness guards, credentials, production, release signing, dependencies and CI. Maintainer-led; Outrein may analyze/read or propose a patch in isolation, but no autonomous changes to its yardstick or safety boundaries.

Complexity is separate from risk. Preregister S (1: localized), M (2: several related components), L (3: multi-module or significant feature); reviewer confirms before delivery. Never raise size after a successful pilot to gain credit.

## Ownership scorecard

**North Star:** rolling 30-calendar-day accepted development items independently implemented by Outrein using open-weight models / all accepted development items × 100. Also report the count and weighted share (S=1, M=2, L=3). Both are required. An accepted item has all declared acceptance checks independently verified, is approved by a maintainer and delivered to main (one time per stable task ID). Include completed product features, enhancements, fixes, tests, docs, refactors, security and meaningful maintenance from *everyone*. Exclude purely mechanical version bumps/automated dependency bookkeeping, duplicates, abandoned work, benchmark runs alone, and tracking-only issues. Report excluded counts and reasons; meaningful dependency remediation is maintenance.

Attribution categories (mutually exclusive):
- `outrein-independent`: all substantive implementation and fixes were produced through Outrein with open-weight model(s); normal human scope, check design, review, permission and merge do not disqualify it.
- `mixed-rescued`: Outrein materially contributed but another ADE/human provided substantive solution or edits, or Outrein used any proprietary implementation model.
- `other`: another ADE or human led implementation without material Outrein contribution.
- `unknown`: evidence missing or unclear. Include in denominator, no credit.

Calculate the weighted share as sum of preregistered weights for independent items / sum of weights for all accepted items. Report the same count and weighted breakdown specifically for **features and enhancements**, then fixes/tests, docs/refactors, and meaningful maintenance/security. Report sample sizes and missing weights (use provisional weight 1 for missing, show unknown-weight count; do not quietly drop those tasks). A zero denominator is N/A, not zero or 100%. Do not infer from GitHub identities or lines of code. A rescued task is not independent even if Outrein opened the PR.

Track separately:
- Outrein-first routing = eligible items started with Outrein / all eligible items started (not all accepted items).
- Independent yield = independently accepted items / distinct Outrein-first items with final outcomes (include failures and escalations; show pending separately). Also report number of attempts, rescues, incomplete/stopped runs, elapsed and token/cost where available.
- Quality gates = independent acceptance, exact-head CI, regressions/reverts within 30 days, security incidents, and interventions per task. Record reviewer correction severity and evidence coverage. No promotion based solely on volume; pause or narrow scope after a security/permission violation or deteriorating quality. Never exclude a failed attempt from reporting.

### Evidence at intake and delivery

Record these in the issue/PR (redacted, not raw traces). For an unlinked change, use PR number. Add an intake note before work and an outcome note for every attempt even without a PR. A final delivery record may be in the primary merged PR; cross-link related PRs. Update/append correction notes rather than quietly rewriting history.

```yaml
task: issue/102
category: fix # feature | enhancement | fix | test | docs | refactor | maintenance | security
complexity: M
risk: medium # low/medium/high; assess before starting
eligible: true
first_owner: outrein # outrein | chatgpt | claude | human | other | unknown
base_sha: <full SHA>
attempt: 1
harness_model: <version, backend, revision/quantization, settings>
outcome: pending # accepted | rejected | incomplete | cancelled | escalated
implementation: unknown # outrein-independent | mixed-rescued | other | unknown
head_sha: <full SHA of independently tested candidate>
checks: <commands, before/after results, independent checks and CI link>
review: <independent reviewer, findings, human decision>
evidence: <redacted log or local run ID; no credentials/private prompts>
elapsed_tokens_cost: <measured values or unknown>
interventions: <count and kind>
```

Report weekly, by merge date for accepted items and intake/final-outcome dates for routing/yield. Start with a maintainer-reviewed manual tally of GitHub PRs and issue notes; after the pilot, let Outrein implement a deterministic reporter and tests against synthetic records. Reporting code is independently owned/reviewed; it does not grant authority to update labels or approve changes. Later publish redacted aggregate results (including failures and limitations). No telemetry from customers is needed.

## Proposed 90-day trajectory

These are targets, not claims or promised results. Reassess after the first ten accepted items; if the rolling 30-day denominator is smaller, publish counts and mark the result provisional. Promote only after independent review finds no material guardrail regressions and evidence coverage is sufficient. Do not force a target at the cost of safety.

| Checkpoint | Independent count and weighted share | Work |
| --- | ---: | --- |
| Day 30 | 10% | Baseline tracking, a supervised code pilot and scoped enhancements, shared instructions, an initial report. |
| Day 60 | 25% | First-refusal routing for low-risk work; reproducible comparisons; reporting helper; Ratchet failure-to-eval cycle. |
| Day 90 | 40% | Select medium-risk features; publish transparent evidence, including knowledge-worker qualification; reassess next target. |

No current percentage is claimed. Tasks performed solely to set up the program are attributed honestly; any merged program docs or tools that are meaningful development work count in the appropriate category.

## First pilot: issue #102, Stop a probe suite from Running now

The live issue is [#102](https://github.com/mrlynn/outrein/issues/102). At the baseline commit, `execute_probes` in `src-tauri/src/lib.rs` registers `Kind::Probes` without a stop hook and iterates probes before saving a session; `src-tauri/src/probes.rs` creates a per-call cancellation flag, and `src/components/TestView.tsx` does not expose a Stop action. Existing recall / activity cancellation patterns are useful references. Issues #90 and #91 already have registered site docs pages; #97 already mentions Auto and links its page, though manual-choice language should be verified. Re-triage those separately instead of counting them as completed pilot work.

**Pilot packet (proposal; maintainer confirms at intake)**

- Category: fix; complexity: M; risk: medium (cancellation only, no evaluation scoring changes); first owner: Outrein.
- Scope: make Activity's Stop cancel a running probe suite between probes; stop scheduling further probes, do not store a cancelled suite as a completed scorecard/session, preserve successful normal runs. Reuse existing cancellation and event semantics. It may finish the current probe; do not claim instant stop unless implemented and verified. Add a direct Stop in TestView only if the existing pattern supports it without unrelated UI redesign.
- Acceptance: deterministic test(s) prove stop prevents the next probe and prevents a complete session being saved; successful suites retain current results. Use fake/local data, no real network/inference required for the regression test. Confirm Activity Stop via the actual app on macOS, and test both light/dark if UI changes.
- Boundaries: do not change fitness, probe scoring, benchmark acceptance, test expectations to make them pass, auth, permissions, CI or release code. New regression tests are allowed. Inspect exact diffs and verify independent checks from outside the writable worktree or by the reviewer on a clean checkout.
- Process: maintainer selects installed open-weight coding candidate (historical evidence suggests Qwen3-Coder-30B-A3B-Instruct-4bit is a reasonable supervised trial, subject to availability and updated qualification). First establish a failing test/check owned by the maintainer. Use Goal mode on a clean isolated checkout, approve plan, budget at most 12 turns/60 minutes for the attempt and stop on boundary violations. Goal's acceptance command must fail before and pass after; if the check already passes, stop and fix the check separately. Record outcome. Run applicable `npm run check` and Mac checks before delivery; never claim execution that didn't happen.
- Reviewer: a different ADE/human after Outrein produces the diff; maintainer decides merge. No other ADE writes the solution first. If unsuccessful, preserve evidence and use it to make a targeted Ratchet/evaluation backlog item before retry or explicit rescue.

Next candidate after the pilot: a scoped feature/enhancement chosen with the maintainer, then the deterministic ownership reporter. This is the first test of the process, not a promise that the model will complete it.
