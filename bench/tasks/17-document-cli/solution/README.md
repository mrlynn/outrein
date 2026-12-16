# notes

A tiny command-line notebook. Notes live in `notes.json` next to the script.

## Usage

| Command | Does |
| --- | --- |
| `node cli.js add TEXT [--tag TAG]` | Adds a note, optionally tagged. Example: `node cli.js add buy milk --tag home` |
| `node cli.js search WORD` | Prints notes containing WORD (any case). Example: `node cli.js search milk` |
| `node cli.js export [--format md\|csv]` | Prints every note as a Markdown list (default) or CSV. Example: `node cli.js export --format csv` |
| `node cli.js clear --yes` | Deletes every note. Example: `node cli.js clear --yes` |

Exit codes: 0 on success, 1 when `search` finds nothing, 2 for a usage error (missing text or word, unknown format, `clear` without `--yes`, unknown command).
