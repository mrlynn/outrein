# Updates

Outrein uses [Tauri's updater plugin](https://v2.tauri.app/plugin/updater/). It is not Sparkle.

Installed copies look for `https://github.com/mrlynn/outrein/releases/latest/download/latest.json`. That URL only resolves after a GitHub release is **published**, so a draft is never offered. The manifest lists `darwin-aarch64` and `darwin-x86_64`; both point at the same universal `Outrein.app.tar.gz`.

The command-line and terminal modes never check for or install an update.

## What you see

- Shortly after launch, and every few hours, Outrein checks in the background when **Settings › General › Check for updates automatically** is on (the default).
- **Outrein › Check for Updates…** always reports the result, including when you are up to date.
- When **Download updates automatically** is on (the default), the new build downloads in the background. A quiet **Update ready** label appears in the sidebar footer. It opens a sheet with the version, the notes, and **Restart to Update**.
- Outrein never restarts on its own. Restart waits if a reply, a model download, or a Ratchet run is still going.

Users on 0.3.0 do not have the updater. They install the first updater-enabled release by hand, once, from the disk image. Later versions can update in the app.

## One-time setup

The owner generates the signing key. Do not commit the private key. If it is lost, copies already installed cannot verify later updates.

```sh
npm run tauri signer generate -- -w ~/.tauri/outrein.key
```

That writes `~/.tauri/outrein.key` (private) and `~/.tauri/outrein.key.pub` (public). Store the private key somewhere safe, with its password if you set one.

1. Put the **public** key in `src-tauri/tauri.conf.json` as `plugins.updater.pubkey`, replacing `REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY`. The public key is meant to be shared.
2. Add repository secrets:
   - `TAURI_SIGNING_PRIVATE_KEY`: the contents of `~/.tauri/outrein.key` (or the path is not used in CI; paste the file contents)
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password, or empty if the key has none
3. Tag a release as usual. The workflow turns on `bundle.createUpdaterArtifacts` only when the private key secret is present, signs `Outrein.app.tar.gz`, and uploads the tarball, its `.sig`, and `latest.json`.

Local `tauri dev`, Linux CI, the macOS check workflow, and a release dry run (workflow_dispatch with **release** unticked) still work without the secret: updater artifacts stay off. A tagged release, or a hand run with **release** ticked, fails if the secret or the real public key is missing.

Losing the private key means installed copies cannot update. You would have to ship a new key in a build people install by hand, and older copies would keep looking for signatures from the lost key.
