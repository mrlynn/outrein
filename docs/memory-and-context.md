# Memory and context

Local models have small context windows. Outrein shows what went into each answer, and keeps memory as something you can read, edit, and scope.

## What the model saw

Each assistant answer can show a quiet chip, such as `6.2k of 8k`. The chip is how full that model's window was for the step that wrote the answer. Click it, or focus it and press Return, to open **What the model saw** beside the answer. Esc closes the panel.

The inspector lists every part of the prompt, in order:

- System instructions and standing instructions (About you, how you like answers, assistant instructions)
- Recipe or kit text
- Memories that were used, each one openable in Memory
- Project context, including the wiki when tools can read it
- Items brought in with `@`
- Attached files
- Earlier messages that were kept
- Tool results
- Anything left out or summarized, and why

Each part has a token count and a bar for its share of the window. Open a part to read the exact text that was sent.

Preview: `?preview=1#context-chip` and `?preview=1#context-inspector`.

### What is stored

A compact record is written when the answer is saved, so a later look shows the prompt that was actually sent.

Each part keeps a kind, a label, a token count, and a SHA-256 of the text. Full text is stored only when it cannot be recovered later:

- summaries, clipped files, and stubbed tool results
- anything dropped to fit, with the reason
- system, standing, recipe, project, and tool-list text, which can change after the turn
- memory lines, which you may edit later

History messages and attachments keep a reference. The inspector fills their text from the chat when you open it. Stored text is capped at 8,000 characters.

The record lives in `context_records` (migration 51). Deleting a chat deletes its records.

## Memory

**Memory** under **Library** in the sidebar lists every saved fact. Search it with ⌘F, edit the text, pin one so it stays near the top, or forget it. The **Dreams** tab is the Dream Journal: nights of sleep and Morning review. The Memory tab subtitle is about saved facts; the Dreams subtitle is about what Outrein learned while it slept. Nights, Knowledge, Ideas and Ratchet sit on the same row as the Memory and Dreams tabs, on the right. Settings › Memory still holds About you, how you like answers, and the switches for using and suggesting memories.

Each memory shows where it came from (you, a chat, or a dream) and when it was last used.

A memory is scoped to **Everywhere**, or to one project. A project memory is used only in that project's chats. A recipe that keeps global memory out still leaves those memories out of the prompt.

From the inspector you can **Don't remember this**, which forgets the memory, or **Leave this out next time**, which keeps a memory or a file out of this chat only.

Preview: `?preview=1#memory-view`, `?preview=1#memory-scope`, and `?preview=1#memory-dreams`. The old `#journal` preview still opens Dreams.

Dreaming still proposes memory changes in the Dream Journal, on Memory › Dreams. Morning review is unchanged.
