# Changelog notes

Each pull request that people will notice adds one small file here, instead of editing `CHANGELOG.md`. Two pull requests never touch the same lines that way, so they don't conflict.

Name the file after the change, for example `changes/connect-calendar.md`. Write it the way the changelog reads:

```md
- **Connect Calendar and Reminders.** A new **Connect apps** page in the sidebar lets Pip see your week.
```

A file can hold more than one bullet, and each one starts with `- `. `npm test` checks this.

`npm run release` joins these files into the new version's section of `CHANGELOG.md`, newest first, and deletes them in the release commit. This README stays.
