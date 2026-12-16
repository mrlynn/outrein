---
name: release-notes
description: Write release notes from the commits since the last tag
---

Run `git log $(git describe --tags --abbrev=0)..HEAD --oneline` with the Bash tool, group the commits by area, and write short release notes.

Style guide: ${CLAUDE_PLUGIN_ROOT}/skills/release-notes/style.md
