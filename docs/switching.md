# Coming from ChatGPT or Claude?

Outrein is a Mac app for local models. The harness, the chats and the files stay on this machine. This page maps the names you already know to what Outrein actually has.

## Bring your history

Export from ChatGPT (Settings › Data controls › Export data) or from Claude, then import the zip. See [Import](import.md).

## Familiar pieces

| You know | In Outrein |
| --- | --- |
| ChatGPT or Claude chat | A chat. Continue it with any model on this Mac. |
| Custom GPTs | [Assistants](../README.md): a name, instructions, a model, and what it may do. Wren, Rook and Scout come with the app. |
| Claude Projects / ChatGPT projects | [Projects](plan-projects-redesign.md): a folder, instructions, files, a wiki, and chats grouped together. Claude projects in an export become Outrein projects. |
| GPTs with steps | [Recipes](recipes.md): guided local projects such as meeting notes or a letter. |
| Memory | [Memory](memory-and-context.md) for facts you keep, edit, and scope, and [dreaming](prd-sleep-mode.md) which reads chats overnight and proposes memory changes for Morning review. Each answer can show what the model saw. Imported history is left out of dreaming unless you ask. |
| Knowledge / project files | Project files and the [wiki](../README.md). Sleep can file facts from project chats into the wiki. |
| Voice | [Listen](listen/try-it.md) writes down a call on this Mac. It needs macOS 14.4. |
| Plugins / tools | [Skills and plugins](skill-packs.md), [MCP servers](../README.md), and the built-in tools with approvals. |
| Code interpreter | Agent mode: the model can read and edit files in the chat's folder, with review. |

## What is different

Models run on this Mac, or on a server you already run (Ollama, LM Studio, MLX, or the built-in engine). There is no Outrein cloud model.

Approvals sit in front of tools that change files or run commands. You can allow, deny, or always allow a pattern.

Dreaming and memory stay on the Mac. Morning review is where you keep or drop what a night proposed.
