# GitHub Discussions

Discussions are off on [mrlynn/outrein](https://github.com/mrlynn/outrein) until a maintainer turns them on. This page is the checklist and the first post.

## Enable Discussions

1. Open the repository on GitHub.
2. Go to **Settings › General**.
3. Under **Features**, tick **Discussions**.
4. Open the **Discussions** tab and create the categories below. GitHub starts with a default set; rename or replace them.

Suggested categories:

| Category | Format | Purpose |
| --- | --- | --- |
| Announcements | Announcement | Releases, known issues, and launch notes. Maintainers post; others comment. |
| Q&A | Question / Answer | How do I install, import, pick a model, or connect a server? |
| Show your recipes | Open-ended | Recipes people made. Link a gallery pull request when it is ready. |
| Model reports | Open-ended | How a named model behaved on a named Mac and server. No invented scores. |
| Ideas | Open-ended | Larger suggestions that are not yet a scoped issue. |

Keep bug reports in Issues, using the bug form. Keep security reports on GitHub as described in [CODE_OF_CONDUCT.md](../../CODE_OF_CONDUCT.md).

Issue templates already point questions at Discussions: [`.github/ISSUE_TEMPLATE/config.yml`](../../.github/ISSUE_TEMPLATE/config.yml).

## Pin a welcome post

Create a post in **Announcements**, then pin it.

**Title:** Welcome to Outrein Discussions

**Body:**

```markdown
Outrein is a free, open-source Mac app for open-weight local models. Chats, files, and model calls stay on this machine unless a tool you allowed reaches the network.

**Start here**
- Install: https://outrein.com/docs/install
- Coming from ChatGPT or Claude: https://outrein.com/docs/switching
- Contribute: https://github.com/mrlynn/outrein/blob/main/CONTRIBUTING.md

**Where to post**
- **Q&A** — how something works
- **Show your recipes** — a recipe you made; gallery submissions still go through a pull request
- **Model reports** — what a model did on your Mac, with the server and macOS version
- **Ideas** — a change that is not yet a scoped issue
- **Issues** — a bug, with model, server, and macOS version

Please leave out personal chats, exports, backups, and API keys.

Local models are useful for private drafts, notes, and many coding tasks on a Mac that can hold the weights. They still fall short of the strongest cloud models on some hard reasoning and long, messy jobs. Say what you ran. Do not invent scores.

Be kind. The Code of Conduct applies here too.
```
