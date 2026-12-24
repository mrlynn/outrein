# Mentions

Type `@` in the message box to bring something into the message. Keep typing to narrow the list, use the arrows to move, and press Return or Tab to pick. Esc closes it. An `@` inside a word, such as an email address, does nothing.

![The menu](mentions/menu-light.webp)

| Mention | What the model gets |
| --- | --- |
| **An assistant**, `@Rook` | That assistant answers this message, with its own instructions, tools and model. The next message goes back to whoever the chat is with. `@Pip` does the same when an assistant has the chat. One assistant answers a message: the first one named. |
| **A file**, `@src/api.ts` | The file's text. PDFs are read as text. |
| **A folder**, `@src/components/` | A map of the folder: the names in it, and the main definitions in code files when there is room. Not the files' contents. |
| **A project file**, `@roadmap.md` | The text of a file added to the chat's project, pinned or not. |
| **A file already in the chat** | Nothing new. The name points the model at a file you attached earlier. |
| **A recipe**, `@Careful code review` | The recipe's instructions and steps, to follow in this chat. It doesn't start a guided run, so there are no saved stages, and the recipe's own limits on tools and the web don't apply. Start those from Recipes. |

![A message with its mentions picked](mentions/picked-light.webp)

Each file, folder and recipe shows as a chip with about how many tokens it takes. Click the chip to see what the model reads. Deleting the mention removes the chip, and removing the chip deletes the mention. Files are read again when you send, so the model gets what is on disk then. A path typed by hand works too, if it is there.

## Which files

The menu lists the chat's folder (or its scratch folder) and the other folders the chat may use; see [folders.md](folders.md). Anything outside them is refused. Files that `.gitignore` leaves out, hidden files, keys and other secrets, and binary files aren't listed.

## Room in the window

Mentions in one message share 40% of the model's context window, and one folder's map takes at most 10%. A longer file is cut at the end of a line, its chip says "cut short", and the model is told which line to read on from with `read_file`.

## Not there yet

Resources from MCP servers aren't offered, and the terminal app doesn't have the menu.

The code is `src-tauri/src/mentions.rs` (search and reading), `profiles::with_guest` (one reply from another assistant), `src/ui/mentions.ts` and `src/components/MentionMenu.tsx`. Previews: `?preview=1#mentions`, `#mentions-search` and `#mentions-picked`.
