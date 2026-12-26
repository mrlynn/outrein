# Pull requests from outside

How to take help from people we don't know without letting anything harmful in. Three layers: GitHub's settings stop a stranger's code from running or merging by itself, a status says what needs reading, and a person reads it.

## The "Outside PR safety" status

[`outside-prs.yml`](../.github/workflows/outside-prs.yml) checks every open pull request after CI starts or ends, and twice an hour.

| Status | Means |
| --- | --- |
| Green, "From a branch in this repository" | Not from outside. |
| Green, "Only words and pictures" | It changes documents or pictures and nothing in them can run. Check that what it says is true. |
| Yellow, "A maintainer reads N files" | Something in it can run, or could mislead. **Details** lists each file and why. |
| Green, "Read by …" | A maintainer read that exact commit. |

Code always waits. So do dependencies, workflows, recipes, instructions for coding agents, site pages with tags or code in them, links to other sites, commands to paste into Terminal, invisible characters, and links to other files.

To say you have read one: **Actions › Outside PR safety › Run workflow**, then the pull request's number and the full commit you read. If someone pushed since, it refuses. A new push always starts over.

The status can't tell good code from bad. It makes sure someone looks. It becomes a rule only when the ruleset for `main` requires it.

## Reading one

1. Read the whole diff on GitHub, **Files changed**, before approving its CI run. Approving runs its code on GitHub's machine.
2. Does every file belong to the issue it closes? Ask about any that don't.
3. In code, look for: network addresses, commands being started, files read outside the project, long encoded strings, weaker approval or folder checks, and tests removed or loosened.
4. For a new dependency, open its page. Is the name spelled right, is it well used, and do we need it? A changed lockfile without a changed `package.json` or `Cargo.toml` needs an explanation.
5. Check claims against the code. Wrong documentation is more common than an attack.
6. Don't run it on your own Mac before you have read it: a development build uses your real chats and signed-in accounts. A spare macOS user is safer.

You can ask Claude to read one as well: "Review PR 139 for safety". Treat its answer as a second pair of eyes. A pull request can contain text written to fool it.

## GitHub settings

These live in the repository's Settings, not in code.

- **Actions › General › Approval for running fork pull request workflows**: *Require approval for all external contributors*. The default stops asking once someone has had one small fix merged.
- **Actions › General › Workflow permissions**: *Read repository contents and packages permissions*, with *Allow GitHub Actions to create and approve pull requests* off.
- **Rules › Rulesets**: a ruleset for `main` that requires a pull request and the **Outside PR safety** status, and blocks force pushes and deletion.
- **Advanced Security**: turn on *Secret Protection* with *Push protection*, and *Dependabot alerts*.
- **Advanced Security › Private vulnerability reporting**: lets people report a hole without telling everyone.

## Why it is built this way

- The job runs `main`'s copy of [`scripts/outside-prs.mjs`](../scripts/outside-prs.mjs) and reads the list of changes through GitHub's API. It never downloads or runs the pull request's code, and has no secrets.
- A normal `pull_request` workflow can be edited by the pull request it is checking. [`pull_request_target`](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target) can't, but GitHub blocks it by default in public repositories since December 2, 2026.
- The timer is there because a pull request can edit `ci.yml` so that the first trigger never fires.
