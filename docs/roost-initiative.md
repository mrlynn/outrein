# Roost initiative (#289)

Roost is where the maintainer assigns builders/testers/reviewers, launches Outrein
and external agents, manages dependencies, supervises work and reviews results.
GitHub holds the issues; Roost manages execution. [#289](https://github.com/mrlynn/outrein/issues/289)
is the parent tracking issue for this initiative's sixteen work packages. This
page records their static structure for readers of the docs; GitHub stays the
live source for status, assignment and acceptance — see
[Project Bootstrap](project-bootstrap.md) and [roost-contracts-v1.md](roost-contracts-v1.md).

## Work packages

| Package | Issue | Priority | Completion milestone |
| --- | --- | --- | --- |
| WP01 | [#290](https://github.com/mrlynn/outrein/issues/290) Define the central-board workflow and initiative contracts | P0 | M0 |
| WP02 | [#291](https://github.com/mrlynn/outrein/issues/291) Durable task revisions, attempts, archive, and workspace references | P0 | M1 |
| WP03 | [#292](https://github.com/mrlynn/outrein/issues/292) Idempotent launch records and restart reconciliation | P0 | M1 |
| WP04 | [#293](https://github.com/mrlynn/outrein/issues/293) Build the initiative board for assigning and supervising packages | P0 | M1 |
| WP05 | [#294](https://github.com/mrlynn/outrein/issues/294) Make role assignment and agent launch capability explicit | P0 | M1 |
| WP06 | [#295](https://github.com/mrlynn/outrein/issues/295) Start Outrein from a card | P0 | M1 |
| WP07 | [#296](https://github.com/mrlynn/outrein/issues/296) Deepen local evidence and revision-anchored review feedback | P1 | M2 |
| WP08 | [#297](https://github.com/mrlynn/outrein/issues/297) Review package results and send work back from the board | P0 | M1 |
| WP09 | [#298](https://github.com/mrlynn/outrein/issues/298) Reviewed handoff packets | P1 | M3 |
| WP10 | [#299](https://github.com/mrlynn/outrein/issues/299) Validate and add one additional protocol-backed integration | P1 | M4 |
| WP11 | [#300](https://github.com/mrlynn/outrein/issues/300) Compare alternative attempts | P1 | M4 |
| WP12 | [#301](https://github.com/mrlynn/outrein/issues/301) Import the initiative and manage its dependency plan in Roost | P0 | M1 |
| WP13 | [#302](https://github.com/mrlynn/outrein/issues/302) Launch ready packages with dependency and capacity checks | P0 | M1 |
| WP14 | [#303](https://github.com/mrlynn/outrein/issues/303) Typed attention and recovery actions | P0 | M1 |
| WP15 | [#304](https://github.com/mrlynn/outrein/issues/304) Prove the 16-package board workflow and later release gates | P0 | M4 |
| WP16 | [#305](https://github.com/mrlynn/outrein/issues/305) Read-only remote Roost feasibility | P2 | M5 |

## Milestones

- [Roost M0 — Board workflow contracts](https://github.com/mrlynn/outrein/milestone/4)
- [Roost M1 — Central coordination board](https://github.com/mrlynn/outrein/milestone/5)
- [Roost M2 — Richer evidence and feedback](https://github.com/mrlynn/outrein/milestone/6)
- [Roost M3 — Portable handoffs](https://github.com/mrlynn/outrein/milestone/7)
- [Roost M4 — Advanced workflows](https://github.com/mrlynn/outrein/milestone/8)
- [Roost M5 — Optional reach](https://github.com/mrlynn/outrein/milestone/9)

First usable release is M1: import the parent and all sixteen children, assign
roles, launch two eligible independent tasks (including a native local agent),
explain blocked/capacity-limited work, review/send back/accept, unblock the
next task without auto-launch, and recover after restart.

Dependencies and current checklist state live on the parent issue, not here —
re-read [#289](https://github.com/mrlynn/outrein/issues/289) for those before
planning or reviewing a package.
