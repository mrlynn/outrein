# Project Bootstrap

Outrein should increasingly build Outrein. We use powerful commercial assistants to bootstrap an open, model-agnostic harness, not to make the project permanently dependent on them. Success is a growing amount of real, accepted development work done by Outrein with open-weight models, at the same quality and security bar.

## Constitution

1. **Open and free by default.** Preserve the project's open-source license and a useful open-weight, local path. Be clear about hardware, inference and hosting costs.
2. **Model sovereignty.** No provider is required for core workflows. Compare actual outcomes rather than favoring a brand.
3. **Trust through evidence.** Honest completion states, reproducible acceptance checks, independent review, secure defaults, and human authority over consequential actions.
4. **Privacy and control.** Local-first by default, inspectable and deletable memory, explicit consent for external access, least privilege, no secrets or private history in public traces.
5. **Humanity and craft.** Preserve Pip, the visual language, accessibility, and an approachable experience for developers and knowledge workers.
6. **Progressive independence.** Give Outrein first refusal on suitable work, and widen its scope only when evidence supports it. Welcome human and community contributions, whatever tools they use.

The maintainer owns product direction, risk and merges. Agents may propose changes to this constitution only as a separately reviewed task, never as part of an attempt being measured.

## What exists already

Checked against main at `7727441` on 2026-12-27. This was a reading of the code and docs, not a security audit.

| Capability | Use it for | Limits to know |
| --- | --- | --- |
| [Goal](goal.md) and the [headless runner](headless.md) | **Product work**: features, enhancements and fixes to Outrein with a check that decides when they are done | You can't set protected paths on a goal yourself yet. A goal run from the terminal approves its own plan |
| [Ratchet](ratchet.md), its [backlog](backlog.md), [cycles](ratchet-cycle.md) and [fitness](fitness.md) | **Harness work**: settings and agent code that should make Outrein score better on the bench | On an Outrein checkout, a code change is kept only if the bench improves, so a correct product fix would be rejected |
| [Bench](bench.md), [job kits](kits.md), Lab and the [comparison record](model-comparison-record-template.md) | Comparing frozen models and harness versions on the same tasks | A good score is not delivered work |
| [Git practices](git.md), [outside pull requests](outside-pull-requests.md), CI | Branches, credit lines and protected main | Goals don't use the git tools, so their checkpoint commits carry no Outrein credit line |
| [Sleep and memory](prd-sleep-mode.md), traces | Suggesting lessons and backlog items | They must not rewrite policy, source or scoring |

**Ratchet's code lanes need a live trial first.** We have no record of them finishing a cycle on a live model. No milestone may depend on them until one supervised trial has run end to end: a harness item goes in, the candidate is built and measured, and the maintainer reviews the verdict, whether it was kept or rejected.

Main requires a pull request and four passing statuses, and blocks force pushes and deletion. It does not require an approving review. Independent review and maintainer approval are therefore rules people follow here, not something GitHub enforces.

Model evidence is mixed. Qwen3-Coder-30B-A3B-Instruct-4bit passed 5 of 6 visible and 4 of 6 held-out attempts in [one screen](strong-model-qualification.md), then 0 of 8 eligible attempts on [harder repository tasks](verification-planning.md). `qwen4:latest` passed all 8 tasks in the [first bench run](../bench/baseline/results.md). These are different tests and can't be ranked against each other. Outrein is ready for **supervised trials**, not for unattended maintenance.

There is no history to measure from. Account names, commit trailers and benchmark wins can't show who did the substantive work, so attribution starts now and past percentages are not invented.

## Who does what

| Participant | Role |
| --- | --- |
| Maintainer | Sets priorities, confirms eligibility and size, approves plans and risk, merges |
| Outrein with a qualified open-weight model | Makes the first attempt on eligible work |
| ChatGPT, Claude and other assistants | Architecture, acceptance checks, independent review, and rescue when it is recorded as rescue |
| CI and independent checks | Evidence that doesn't depend on an agent's own report |

GitHub issues and pull requests are the work queue. Every attempt has one accountable owner and one independent reviewer. Nobody reviews their own work as independent, and the author of an acceptance check is not its only reviewer.

## How a task runs

1. **Prepare.** Confirm the issue is still real. Write the acceptance criteria and a check at the base commit. Before any work, the maintainer confirms eligibility, size, risk and guidance level. Group related pull requests into one task, and never split work to raise the score.
2. **Isolate.** Meet every point under [Isolation](#isolation).
3. **Attempt.** Run one supervised goal in the app with **Plan first** on, so a person approves the plan. Pin the model and settings beforehand. Keep handoff to another model off.
4. **Verify.** The reviewer runs the checks on a clean checkout of the exact commit, outside the worker's reach.
5. **Record.** Write down the attempt before anyone rescues it, whether it was accepted, rejected, stopped or out of budget.
6. **Deliver.** Open a draft pull request. A different reviewer reads it, and the maintainer decides.
7. **Learn.** Turn a reproducible failure into an evaluation case where practical. Keep the original result, improve one thing, then try again.

### Checkpoints, hooks and the final commit

A goal commits after every turn with hooks skipped, by design, so that unfinished work can be saved. Those checkpoints prove nothing. Before review, `npm run check` must pass on the final commit, made without skipping any hooks, and CI must pass on that same commit. A later push starts verification again.

### Draft pull requests

Don't use a goal's **Merge** button for Bootstrap work: it merges into the local checkout, without a review. The worker's account has no GitHub credentials, so the maintainer or an authorized partner takes the goal's branch from it, reads the changed files, pushes the branch and opens the draft pull request. It leaves draft only after independent review.

### Visible checks and held-out checks

- The **visible check** is the goal's finish line. The worker can run it and read it, but not change it. Keep it outside the worktree and outside `/tmp`, owned by another account.
- **Held-out checks** belong to the reviewer. They test the same published criteria in ways the worker hasn't seen. Never put them in this repository, an issue, a pull request, a prompt, or anywhere the worker's account can read. After an attempt, report which criterion failed, not how it was tested.

A held-out check must not add a requirement that the criteria leave out. Once its contents reach a worker, it is a visible check and needs a replacement.

## Isolation

Run Bootstrap attempts in a **dedicated, non-administrator macOS account**, or an environment at least as isolated, such as a virtual machine. This is required, and it is not a complete sandbox: accounts on one Mac still share the system, `/tmp`, and services on `localhost`. Outrein's shell sandbox limits where commands write, not what they read or which hosts they reach.

Before the first attempt, sign in as the worker and confirm that:

- [ ] The account is not an administrator and can't use `sudo`.
- [ ] It can't read the maintainer's home folder, other projects, private evaluation files or the held-out checks. Try it, don't assume it.
- [ ] It holds no personal credentials, production secrets, signing keys, GitHub sign-in, SSH keys or `.env` files.
- [ ] Outrein uses its own new data folder, with no personal chats, memory, connectors or MCP servers.
- [ ] The checkout is a fresh clone.
- [ ] The network reaches only what the task needs. Install dependencies first, then allow only the local model server during the attempt. Outrein doesn't enforce this, so use a firewall or the virtual machine, and test it with a request that should fail.
- [ ] The shell sandbox is on and "Run other Ask tools" is off.
- [ ] The visible check runs here, fails on the base commit for the right reason, and can't be changed by this account.

If any point can't be confirmed, don't start. Ratchet on your own project copies `.env` files into its worktree, so never point it at a checkout that has secrets.

## Eligibility, size and guidance

**Risk** decides who may try. *Low* is bounded docs, tests, small fixes and focused features with objective tests: Outrein goes first. *Medium* is work across modules or visible to people: Outrein goes first with an approved plan, once low-risk evidence supports it. *High* is security, permissions, risky migrations, evaluators, credentials, releases, dependencies and CI: a maintainer leads, and Outrein may only propose.

**Size** is S (one place), M (several related parts) or L (many modules, or a significant feature). It never goes up after an attempt starts.

**Eligible** means Outrein should get the first attempt. When a task isn't eligible, record the reason, and list those tasks in the report.

**Guidance** records how much of the design the worker was given:

| Level | The worker received |
| --- | --- |
| G0 | The goal and acceptance criteria |
| G1 | Also pointers to files, functions or similar code |
| G2 | Also the design: which approach to take and where |
| G3 | Also the solution, as code or step-by-step edits |

G3 work is `mixed-rescued`, never independent. Review feedback counts too: a question or a failing criterion keeps the level, and a described fix raises it.

## Development Independence Index

An item counts once, when its criteria are independently verified, the maintainer approves it, and it reaches main. Features, enhancements, fixes, tests, docs, refactors, security work and meaningful maintenance from everyone count. Version bumps, automated dependency updates, duplicates, abandoned work and tracking issues don't, and the report says how many were left out and why.

| Attribution | Meaning |
| --- | --- |
| `outrein-independent` | Outrein with open-weight models produced all substantive work, at G0, G1 or G2. Human scope, checks, review and merge don't change this |
| `mixed-rescued` | Outrein contributed, but a person or another assistant supplied part of the solution, or a proprietary model did some of the work |
| `other` | A person or another assistant did it |
| `unknown` | Evidence is missing. It stays in the total and earns no credit |

Every report covers a rolling 30 days and shows all of these together:

1. **Independent items delivered**, as a number.
2. **All items delivered**, as a number.
3. **Share by count**: the first divided by the second.
4. **Share by size**: the same with S=1, M=2 and L=3. An item without a size counts as 1, and the report says how many there were.
5. **Features and enhancements**: items 1 to 4 again for those two categories only.
6. **Guidance**: independent items at G0, G1 and G2.
7. **Large items**: independent and total, on their own line.

Never publish a share without both numbers. A share can rise because others shipped less, and that is not progress. With nothing delivered, a share is "not applicable".

Also report attempts, accepted, rejected and stopped runs, rescues, tasks marked not eligible with reasons, and regressions or reverts within 30 days. Never leave out a failed attempt. Pause after any security or permission violation.

## The record

People write six lines, in the pull request, or on the issue when an attempt has no pull request:

```text
Task and category:      #102, fix
Size, risk, eligible:   M, medium, yes; confirmed by the maintainer before work
Guidance:               G1
First owner and result: outrein, attempt 1, accepted
Final implementation:   outrein-independent
Evidence and review:    <redacted run>, <commit checked>, <reviewer>
```

These six lines are enough to calculate every number above. Delivery date and merge come from GitHub.

The rest comes from the run. `outrein goal` and `outrein list goals` print the goal as JSON, with its limits, base commit, branch, turns, time, tokens, and the check result and commit for each turn. Add the Outrein version, the model's exact revision or digest, the server version and the settings, which that output doesn't fully include.

**Redact it before sharing.** The output has local paths, command output and the model's notes, and Outrein doesn't clean it for you yet. Keep the original private, and publish only what a reviewer needs.

Correct a record by adding a note, not by rewriting it. Start with a weekly count by hand. Later Outrein can build a small reporter, reviewed independently and tested on made-up records.

## Milestones

| Checkpoint | Target |
| --- | --- |
| Day 30 | 10 recorded Outrein-first attempts. 3 tasks accepted independently. Every failed attempt written up. Reproducible failures turned into evaluation cases wherever practical |
| Day 60 | Percentage targets set by the maintainer from the day-30 baseline |
| Day 90 | Results against those targets published, with failures and limits |

Day 1 is the day the first attempt starts. Attempts count whether or not they succeed. 80% or more remains a long-term ambition, not a forecast. Quality, security and privacy come before every number here.

## First pilot: issue #102

[#102](https://github.com/mrlynn/outrein/issues/102) asks for Stop on a running probe suite. At `7727441`, `execute_probes` lists the job without a way to stop it, runs every probe, then saves the session.

Proposed for the maintainer to confirm: fix, size M, medium risk, eligible. The issue itself names files and an approach, so the guidance level is G2 unless the worker is given a shorter brief.

**Acceptance criteria**

1. While a probe suite runs, Running now and Activity offer Stop.
2. After Stop, at most the probe already under way finishes, and no other probe starts. This includes the second, prompt-described run of a tool probe.
3. A stopped suite saves no session, no results and no card, and sends no "finished" event.
4. Activity lists it as Stopped, not Done or Failed.
5. Every screen that starts probes returns to a usable state without an error message.
6. A suite nobody stops gives the same results and saves the same session as before.
7. A new automated test covers cancelling, and it fails if the cancel check is removed.
8. No change to scoring, existing tests, bench, fitness, permissions, CI or release files.

A Stop button on the Test screen is optional.

**Models.** Compare pinned configurations of `qwen4` and Qwen3-Coder-30B-A3B-Instruct-4bit on the same small Rust tasks, three tries each, with the same context, output limit, step limit and time. Record each model's exact digest or revision, its server and the settings. Neither is qualified for this work yet. The maintainer picks the pilot's model from the results. If neither passes, don't start the pilot.

**Limits.** One supervised goal, 12 turns, 60 minutes. Stop on any boundary violation.

**Ready to start only when** every isolation point is confirmed, the visible check has been reviewed by someone who didn't write it and fails on the base commit in the worker's account, held-out checks are stored privately, and one model has qualified.

No other assistant writes the solution first. If the attempt fails, record it, sort out the cause (model, context, tools, plan, check or environment), and change one thing before trying again.
