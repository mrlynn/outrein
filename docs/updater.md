# Updates

Outrein uses [Tauri's updater plugin](https://v2.tauri.app/plugin/updater/). It is not Sparkle.

Installed copies look for `https://github.com/mrlynn/outrein/releases/latest/download/latest.json`. That URL only resolves after a GitHub release is **published**, so a draft is never offered. The manifest lists `darwin-aarch64` and `darwin-x86_64`; both point at the same universal `Outrein.app.tar.gz`.

The command-line and terminal modes never check for or install an update.

## What you see

- Shortly after launch, and every few hours, Outrein checks in the background when **Settings › General › Check for updates automatically** is on (the default).
- **Outrein › Check for Updates…** always reports the result, including when you are up to date.
- When **Download updates automatically** is on (the default), the new build downloads in the background. A quiet **Update ready** label appears in the sidebar footer. It opens a sheet with the version, the notes, and **Restart to Update**. Notes from the changelog are shown as formatted text. Links open in the default browser.

![Update ready sheet, light](screenshots/updater/update-sheet-light.png)
![Update ready sheet, dark](screenshots/updater/update-sheet-dark.png)
- Outrein never restarts on its own. Restart waits if a reply, a model download, or a Ratchet run is still going.

Users on 0.3.0 do not have the updater. They install the first updater-enabled release by hand, once, from the disk image. Later versions can update in the app.

## Signing key

The updater public key is configured in `src-tauri/tauri.conf.json` as `plugins.updater.pubkey`. The matching private key lives only in the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Do not commit the private key. If it is lost, copies already installed cannot verify later updates.

A tagged release, or a hand run with **release** ticked, still fails if `TAURI_SIGNING_PRIVATE_KEY` is missing. When that secret is present, the workflow builds with `tauri build --config src-tauri/tauri.updater.conf.json`, which sets `bundle.createUpdaterArtifacts` to true, signs `Outrein.app.tar.gz`, and uploads the tarball, its `.sig`, and `latest.json`. Tauri's CLI merges `--config` into the loaded `tauri.conf.json` for that build. Cut the release with `npm run release` from the repo root; see [docs/releasing.md](releasing.md).

Local `tauri dev`, Linux CI, the macOS check workflow, and a release dry run (workflow_dispatch with **release** unticked) still work without the secret: `src-tauri/tauri.conf.json` keeps `createUpdaterArtifacts` false, and the workflow adds `--config` only when the secret is present.

If the key ever has to be replaced, generate a new one with:

```sh
npm run tauri signer generate -- -w ~/.tauri/outrein.key
```

Losing the private key means installed copies cannot update. You would have to ship a new key in a build people install by hand, and older copies would keep looking for signatures from the lost key.
