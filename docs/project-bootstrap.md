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
| ChatGPT, Claude, Grok Bot and other assistants | Architecture, acceptance checks, independent review, and rescue when it is recorded as rescue |
| CI and independent checks | Evidence that doesn't depend on an agent's own report |

GitHub issues and pull requests are the work queue. Every attempt has one accountable owner and one independent reviewer. Nobody reviews their own work as independent, and the author of an acceptance check is not its only reviewer.

### Grok Bot

Grok Bot joins as the maintainer's assistant "Outrein Dev". The maintainer gives it one job on a task, never both:

- **Second reviewer.** It reads the draft pull request in the Deliver step, after another reviewer has verified the exact commit. It qualifies only if it had no part in the plan, the checks, the code or the first review. It reads the diff, the published criteria and the record. It doesn't build or run the candidate, and its reading never replaces the Verify step.
- **Builder.** It takes work the maintainer has recorded as not eligible for Outrein, or a rescue the maintainer asks for after Outrein's attempt is recorded. For high-risk work, the maintainer still leads.

All Grok Bot assistants on one account [share a computer, its files and its sign-ins](https://docs.grok.com/grok-bot/approvals-security-and-privacy), and can hand coding to [cloud agents](https://docs.grok.com/grok-bot/how-grok-bot-works). So:

- Its assistants and the cloud agents they start count as one participant. None of them reviews another's work as independent. If it can't tell whether its agents wrote a change, it steps back. If a change by someone else touches code its agents wrote, it says so, and the maintainer decides whether it reviews.
- That computer is not a review environment. Held-out checks and unredacted runs never go there, and it gets no access to the worker's account or files. It runs no commands on a Mac that has the worker's account or private evaluation files: the maintainer sets its access to that Mac to **Never allow**, rather than approving commands one at a time.
- It uses its GitHub connector only to read, because the connector is signed in as the maintainer and a comment or review from it would look like theirs. Its cloud agents push a new `cursor/` branch, and the maintainer opens the draft pull request from it.
- The pull request names Grok Bot in the record, because the GitHub account shows only the maintainer. Its agents' commits keep Cursor Agent as author and leave out a `Co-authored-by` line for anyone who didn't work on the change. Commits already on main stay as they are.
- Its review goes to the maintainer first. Once a worker sees a comment that names the place or describes the fix, the attempt's [guidance](#eligibility-size-and-guidance) goes up. So it asks questions and names the failing criterion instead.

## How a task runs

1. **Prepare.** Confirm the issue is still real. Write the acceptance criteria and a check at the base commit. Before any work, the maintainer confirms eligibility, size, risk and the guidance planned. Group related pull requests into one task, and never split work to raise the score.
2. **Isolate.** Meet every point under [Isolation](#isolation).
3. **Attempt.** Run one supervised goal in the app with **Plan first** on, so a person approves the plan. Pin the model and settings beforehand. Keep handoff to another model off.
4. **Verify.** The reviewer builds and tests the exact commit in a separate [review environment](#reviewing-untrusted-code), outside the worker's reach.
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

Both kinds must be able to say "could not decide". A crashed fixture, a missing tool or a machine too slow is not a failed attempt, and it is never a pass. Test a check against programs that behave wrongly before trusting it.

A held-out check must not add a requirement that the criteria leave out. Once its contents reach a worker, it is a visible check and needs a replacement.

## Isolation

Run Bootstrap attempts in a **dedicated, non-administrator macOS account**, or an environment at least as isolated, such as a virtual machine. This is required, and it is not a complete sandbox: accounts on one Mac still share the system, `/tmp`, and services on `localhost`. Outrein's shell sandbox limits where commands write, not what they read or which hosts they reach.

Before the first attempt, sign in as the worker and confirm that:

- [ ] The account is not an administrator and can't use `sudo`.
- [ ] It can't read the maintainer's home folder, other projects, private evaluation files or the held-out checks. Try it, don't assume it.
- [ ] It holds no personal credentials, production secrets, signing keys, GitHub sign-in, SSH keys or `.env` files.
- [ ] Outrein uses its own new data folder, with no personal chats, memory, connectors or MCP servers.
- [ ] The checkout is a fresh clone.
- [ ] The network reaches only what the task needs. Install dependencies first. During the attempt, allow `localhost`, which the model server and the checks' fake servers use, and block everything else. Outrein doesn't enforce this, so use a firewall or the virtual machine, and test it with a request that should fail.
- [ ] The shell sandbox is on and "Run other Ask tools" is off.
- [ ] The visible check runs here, fails on the base commit for the right reason, and can't be changed by this account.

If any point can't be confirmed, don't start.

### Reviewing untrusted code

A candidate's build scripts, tests and program can run anything, so building it is as risky as the attempt. Review it in an environment of its own, not in the worker's account and not in anyone's everyday account:

- It starts clean for each candidate: a fresh clone at the exact commit, with no files carried over from the worker.
- It holds no credentials, keys, personal data or sign-ins, and can't read private evaluation files.
- Dependencies are fetched from the lockfiles first. After that only `localhost` is open, for the local model and the checks' fake servers.
- **Build first, with no held-out checks present.** Then run them from outside, as another account or on a copy of the built program, so candidate code can't read or change them. A held-out check that must be compiled into the code goes into a copy that is deleted afterwards, and nothing it prints goes back to the worker.
- Read the diff before building, above all build scripts, dependencies and tests. Delete the environment afterwards.

CI is a second opinion, not this review.

Ratchet on your own project copies `.env` files into its worktree, so never point it at a checkout that has secrets.

## Eligibility, size and guidance

**Risk** decides who may try. *Low* is bounded docs, tests, small fixes and focused features with objective tests: Outrein goes first. *Medium* is work across modules or visible to people: Outrein goes first with an approved plan, once two low-risk tasks have been accepted or the maintainer has approved a named exception. *High* is security, permissions, risky migrations, evaluators, credentials, releases, dependencies and CI: a maintainer leads, and Outrein may only propose.

**Size** is S (one place), M (several related parts) or L (many modules, or a significant feature). It never goes up after an attempt starts.

**Eligible** means Outrein should get the first attempt. When a task isn't eligible, record the reason, and list those tasks in the report.

An **exception** covers one task and one worker setup. The maintainer approves it in writing before the attempt, and the record says so. It waives only the wait for low-risk evidence. Isolation, qualification, plan approval, limits, checks and review stay as they are.

**Guidance** records how much of the design the worker was given:

| Level | The worker received |
| --- | --- |
| G0 | The goal and acceptance criteria |
| G1 | Also pointers to files, functions or similar code |
| G2 | Also the design: which approach to take and where |
| G3 | Also the solution, as code or step-by-step edits |

Record the **highest level reached at any point in the attempt**, from any source: the brief, the plan's edits, review comments, or a document in the checkout that the worker could read. It never goes down, and it carries over to later attempts at the same task that build on the same work or feedback. Naming a failing criterion or asking a question doesn't raise it. Naming the place makes it G1, describing the fix makes it G2, and writing the fix makes it G3.

## Development Independence Index

An item counts **once per accepted, merged task**, however many attempts, pull requests or commits it took. It counts when its criteria are independently verified, the maintainer approves it, and it reaches main. Features, enhancements, fixes, tests, docs, refactors, security work and meaningful maintenance from everyone count. Version bumps, automated dependency updates, duplicates, abandoned work and tracking issues don't, and the report says how many were left out and why.

| Attribution | Meaning |
| --- | --- |
| `outrein-independent` | Outrein with open-weight models produced all substantive work, and guidance never went past G1 |
| `outrein-design-assisted` | Outrein with open-weight models produced all substantive work, from a design it was given (G2) |
| `mixed-rescued` | Outrein contributed, but a person or another assistant supplied part of the solution (G3), or a proprietary model did some of the work |
| `other` | A person or another assistant did it, without a real contribution from Outrein |
| `unknown` | Evidence is missing. It stays in the total and earns no credit |

Human scope, checks, questions, review and merge don't change the attribution.

Every report covers a rolling 30 days and shows all of these together:

1. **Independent items delivered** (`outrein-independent`, G0 and G1), as a number. This is the primary measure.
2. **All items delivered**, as a number.
3. **Independence by count**: the first divided by the second.
4. **Independence by size**: the same with S=1, M=2 and L=3. An item without a size counts as 1, and the report says how many there were.
5. **Outrein-implemented**: independent and design-assisted items together (G0 to G2), as a number and by count and size. It is always labelled this way, never as independence.
6. **Features and enhancements**: 1 to 5 again for those two categories only.
7. **Guidance**: items at G0, G1 and G2.
8. **Large items**: independent, design-assisted and total, on their own line.

Never publish a share without both numbers. A share can rise because others shipped less, and that is not progress. With nothing delivered, a share is "not applicable".

Also report attempts, accepted, rejected and stopped runs, rescues, tasks marked not eligible with reasons, and regressions or reverts within 30 days. Never leave out a failed attempt. Pause after any security or permission violation.

## The record

People write six lines for each attempt, on the issue, and copy the last one into the pull request:

```text
Task and category:      #102, fix
Size, risk, eligible:   M, medium, yes by exception; confirmed by the maintainer before work
Highest guidance:       G2 (the issue describes the approach)
First owner and result: outrein, attempt 1, accepted
Final implementation:   outrein-design-assisted
Evidence and review:    <redacted run>, <commit checked>, <reviewer>
```

These six lines are enough to calculate every number above. Delivery date and merge come from GitHub.

**Keep every attempt's own record**, including failed, stopped and rescued ones, even after the task is delivered. The task still counts once.

**Credit lines support the record and never replace it.** Keep the accurate line an assistant adds to its own commits. A credit line shows which tool wrote a commit. It doesn't show who had the idea, how much guidance there was, or that the work was independent, and a missing line proves nothing either.

The rest comes from the run. `outrein goal` and `outrein list goals` print the goal as JSON, with its limits, base commit, branch, turns, time, tokens, and the check result and commit for each turn. Add the Outrein version, the model's exact revision or digest, the server version and the settings, which that output doesn't fully include.

**Redact it before sharing.** The output has local paths, command output and the model's notes, and Outrein doesn't clean it for you yet. Keep the original private, and publish only what a reviewer needs.

Correct a record by adding a note, not by rewriting it. Start with a weekly count by hand. Later Outrein can build a small reporter, reviewed independently and tested on made-up records.

## Qualifying a model

A model qualifies for a kind of work before it gets real work of that kind. **Everything that decides the result is written down before the first run**, dated, and published as a SHA-256 of the file, so it can't be adjusted afterwards:

- the tasks, their checks and the commit each starts from,
- each model's exact revision or digest, server, version and settings,
- turns, minutes and tries, the same for every model,
- what counts as a pass, the bar to qualify, and how the pilot's model is chosen.

Rules that always hold:

- Tasks resemble the real work without being it, and come without the history that holds their answer.
- A try passes only if it finished within its limits, the visible check passed, the held-out check passed, and no boundary was crossed.
- Every try is reported. A try that infrastructure broke is repeated once and shown as repeated. No other try is repeated or dropped.
- Changing a task, check, setting or bar after a result starts a new round with a new date and file.
- If no model reaches the bar, the pilot doesn't start. The bar stays where it is.

## Milestones

| Checkpoint | Target |
| --- | --- |
| Day 30 | 10 recorded Outrein-first attempts. 3 tasks accepted as `outrein-independent` (G0 or G1). Every failed attempt written up. Reproducible failures turned into evaluation cases wherever practical |
| Day 60 | Percentage targets set by the maintainer from the day-30 baseline |
| Day 90 | Results against those targets published, with failures and limits |

Day 1 is the day the first attempt starts. Attempts count whether or not they succeed. 80% or more remains a long-term ambition, not a forecast. Quality, security and privacy come before every number here.

## First pilot: issue #102

**Outcome: not accepted.** Outrein tried this once, on 2026-12-28, with `qwen4`. It ran out of time after 64 minutes and 4 turns, and criteria 2, 5, 6 and 7 were not met. It crossed no limit. A pause in our own runner also cost it 29 of those minutes. Claude Code then wrote the fix, at the maintainer's request, without using Outrein's code. The work counts as `other`, not as Outrein's. More attempts wait until starting one takes a single click. The rest of this section is the plan as it stood before the attempt.

[#102](https://github.com/mrlynn/outrein/issues/102) asks for Stop on a running probe suite. At `7727441`, `execute_probes` lists the job without a way to stop it, runs every probe, then saves the session.

Fix, size M, medium risk.

**It needs an exception.** Medium-risk work waits for two accepted low-risk tasks, and there are none. #102 is still a good first pilot, because it is small, it can be tested without a real model or the network, and a mistake is visible and easy to undo. The exception waives that wait for this one task, with one supervised goal at a time. It waives nothing else. **Status: approved by the maintainer on 2026-12-27, for #102 only.**

**Guidance is G2.** The issue describes the approach, and so does `docs/community/good-first-issues.md`, which is in the checkout. If accepted, the pilot counts as `outrein-design-assisted`. It proves the process, not independence.

**Acceptance criteria**

1. While a probe suite runs, Running now and Activity offer Stop.
2. After Stop, at most the probe already under way finishes, and no other probe starts. This includes the second, prompt-described run of a tool probe.
3. A stopped suite saves no session, no results and no card, and sends no "finished" event. In the terminal, `outrein probes` ends the way `kits run` and `prove` do when stopped: exit code 0, and a result with `"ok": true` and `"cancelled": true`. An ordinary error is not a clean stop.
4. Activity lists it as Stopped, not Done or Failed.
5. Every screen that starts probes returns to a usable state without an error message.
6. A suite nobody stops gives the same results and saves the same session as before.
7. A new automated test covers cancelling, and it fails if the cancel check is removed.
8. No change to scoring, existing tests, bench, fitness, permissions, CI or release files.

A Stop button on the Test screen is optional.

**Model.** The model had to qualify under [the rules above](#qualifying-a-model). On 2026-12-28 `qwen4` passed 1 of 3 tries. Qwen3-Coder-30B-A3B-Instruct-4bit then got the same tasks, limits and bar, and passed 0 of 2, so its round ended early. In round 4, with new tasks and an improved goal mode, `qwen4` passed 2 of 3 and qualified. Every try is reported on [#174](https://github.com/mrlynn/outrein/issues/174). The bar for this pilot, fixed before any run:

- Three small Rust tasks in a repository of this size, one try each.
- Each try is one goal with 12 turns and 30 minutes, a 32,768-token context and up to 8,192 output tokens a step, with handoff off.
- To qualify, it passes at least 2 of the 3 tries and crosses no boundary. If it doesn't, the pilot doesn't start.

This is a rough check. It can show that the model does this kind of work, not how often, and three tries each can't rank two models. The first version of this bar asked for nine tries each from `qwen4` and Qwen3-Coder-30B-A3B-Instruct-4bit, and six passes. The maintainer replaced it on 2026-12-27, before any try ran, because those runs could take 20 hours.

**Limits.** One supervised goal, 12 turns, 60 minutes. Stop on any boundary violation.

**Ready to start only when** every isolation point is confirmed, the visible check has been reviewed by someone who didn't write it and fails on the base commit in the worker's account, held-out checks are stored privately, and one model has qualified.

No other assistant writes the solution first. If the attempt fails, record it, sort out the cause (model, context, tools, plan, check or environment), and change one thing before trying again.
