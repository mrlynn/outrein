# Back up, restore and start fresh

Settings › General › Your data, the File menu and ⌘K.

## What a backup holds

One `.outreinbackup` file: chats, projects, memory, assistants, settings, wikis, skills, plugins, and the files chats made. It is a zip with a list of every file and its SHA-256.

| Stays out | Why |
| --- | --- |
| Models | They can be downloaded again. The backup lists them, and Outrein shows the missing ones after a restore. |
| Saved keys | Keychain entries are never read into it. Keys in settings, and values in a connection's environment, headers and arguments, are blanked. On the Mac the backup came from they are filled in again; elsewhere Outrein names what needs one. |
| Project folders | They are your own files, outside Outrein. |
| Threads' working copies | They belong to the project's git repository. Copies with uncommitted changes are named. |

The file is not encrypted. It holds your chats as they are, including anything you typed into them, and whatever plugins keep in their own folders. Keep it private, and only restore a backup you made: its plugins and connections run again.

## Checking

A backup is written under a temporary name, read back in full, compared with its list, and its database is opened and tested. Only then does it get its name, so an earlier backup with that name is replaced only by a good one.

## Restore and Start fresh never delete

The data in use is moved to `com.outrein.app.saved`, beside `com.outrein.app` in `~/Library/Application Support`. The other data takes its place when Outrein next opens. **Bring back** in Settings › General is the same move the other way. Data set aside stays until you choose **Delete…** there.

- **Start fresh** needs a checked backup with everything in it: a new chat, project or memory locks it again.
- It starts without your saved keys, and nothing done there changes them.
- With **Keep downloaded models** off you see what a new person sees. Models in Ollama and other servers are still found, and so are macOS permissions you gave. A second macOS user is the complete test.
- If another copy of Outrein or an `outrein` command has the data open, nothing changes and Outrein says so. Versions before this one can't be noticed, so quit them first.
- Under `npm run tauri dev` the app quits instead of opening again. Start it again to finish.

## Command line

```sh
outrein backup save ~/Documents/mine.outreinbackup
outrein backup check ~/Documents/mine.outreinbackup
outrein backup restore ~/Documents/mine.outreinbackup
```

`restore` takes effect at the next start of Outrein or an `outrein` command. Choices the window keeps for itself, such as the appearance, are only in backups made in the app.

## For developers

`src-tauri/src/backup/`: `mod.rs` writes and reads the file, `keys.rs` blanks keys, `switch.rs` changes the data folder. A backup takes everything in the data folder except the names in `LEFT_OUT`, so add a new folder there if it only holds what can be made again.
