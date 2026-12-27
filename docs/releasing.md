# Releasing

From the repo root on `main`:

```sh
npm run release                 # suggests the next patch and asks
npm run release -- 0.4.0        # or patch, minor, or major
npm run release -- --dry-run    # show every step, change nothing
npm run release -- 0.4.0 --publish
```

`npm run release` is the whole local process. It:

1. Suggests the next patch when you omit a version, or accepts `X.Y.Z`, `patch`, `minor`, or `major`.
2. Checks that you are on `main`, the working tree is clean, `main` matches origin, the `vX.Y.Z` tag is new, `gh` is installed and signed in, and `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` is not the placeholder.
3. If `CHANGELOG.md` has no `## [X.Y.Z]` section, joins the note files in [`changes/`](../changes/README.md) with anything under Unreleased, and deletes those files in the release commit. With no notes at all, it drafts from merged pull request titles and commits since the last tag. It opens `$EDITOR` (or `$VISUAL`) when that command is available. If neither is set, or the editor cannot be found or fails to launch, it prints one line such as `Couldn't open code --wait, so here are the notes instead`, shows the draft, and asks `Use these notes? (Y/n)`.
4. Runs `npm run version:set X.Y.Z`, commits `Release X.Y.Z` on a branch named `release/vX.Y.Z`, and opens a pull request from it. Nothing is pushed straight to `main`, so the release follows the same branch rules as any other change.
5. Waits for the checks, about 5 minutes, then merges the pull request. It never overrides a branch rule. When GitHub requires some checks on `main`, only those have to pass; otherwise every check does.
6. Tags the release commit `vX.Y.Z` and pushes the tag, which starts the Release workflow. Anything merged to `main` while the checks ran waits for the next release.
7. If you pass `--publish`, or say yes when asked, watches `.github/workflows/release.yml`, checks that the draft has `Outrein.dmg`, `Outrein.app.tar.gz`, `Outrein.app.tar.gz.sig`, and `latest.json`, then publishes the release (not as a prerelease) and prints the URL.

Installed copies read `https://github.com/mrlynn/outrein/releases/latest/download/latest.json`. That URL works only after the release is published and not marked prerelease. A draft is never offered.

The workflow builds one universal macOS app and attaches `Outrein.dmg`, `outrein-cli-macos-universal.tar.gz`, `SHA256SUMS.txt`, `outrein.rb` (the Homebrew cask with that disk image's SHA-256), and the updater files to the draft. After a published release, `.github/workflows/homebrew-tap.yml` writes `packaging/homebrew/Casks/outrein.rb` and pushes it to [mrlynn/homebrew-outrein](https://github.com/mrlynn/homebrew-outrein). `npm run release -- --publish` does the same push. Both need the repository secret `HOMEBREW_TAP_TOKEN`. When that secret is missing, the tap step prints a skip message and the release still succeeds. How to create the token, seed the empty tap, and add the secret is in [install.md](install.md). A tagged release needs the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Apple Developer ID secrets, when present, sign and notarize the same build. See [updater.md](updater.md) for the signing key, and the comments at the top of the workflow for the Apple secrets.

The README's download badge is an SVG at `.github/assets/readme-badge.svg` that `scripts/write-readme-badge.mjs` renders, so no badge service is involved. When a stable release is published, `.github/workflows/readme-badge.yml` opens a small pull request that moves the badge to that version; drafts and prereleases leave it alone. Merge that pull request and the badge is current. To redo a missed update, run the workflow by hand from the Actions tab with a version, or run `node scripts/write-readme-badge.mjs 0.7.0` locally.

`--dry-run` prints every step and changes nothing.

## If it stops partway

Run the same command with the same version, for example `npm run release -- 0.4.0`. The script finds the branch or pull request it left and carries on from there: it opens the pull request, waits for the checks, merges, or tags. You can also press Ctrl-C while it waits and come back later. If a check failed, re-run it on GitHub or push a fix to `release/vX.Y.Z` first.

## After a failed release

If the Release workflow fails after the tag is already on origin, leave that tag in place and cut the next patch. `v0.5.0` is such a tag: it exists, and it has no GitHub release. After the updater-artifact fix is on `main`:

```sh
npm run release -- 0.5.1 --publish
```

Do not reuse `0.5.0` or move the `v0.5.0` tag. The script refuses a version whose tag already exists.

## Dry run

```
$ npm run release -- --dry-run --publish

Releasing Outrein

  Current version is 0.3.0. Next patch is 0.3.1.
✓ Releasing 0.3.1
  Dry run: nothing will be written, committed, tagged, pushed, or published.

✓ On main
✓ Working tree is clean
✓ Up to date with origin/main
✓ Release tag is free
✓ GitHub CLI is signed in
✓ Updater public key is set
✓ CHANGELOG.md has no ## [0.3.1] section yet
  Drafted notes from changes/ and Unreleased, or from merged pull requests and commits since the last tag.

## [0.3.1] - 2026-12-22

- `npm run release` cuts a version from the repo root: it checks `main`, drafts changelog notes if needed, sets the version, tags, and can watch the Release workflow and publish the draft.
- The Update ready sheet shows release notes as formatted text: headings, bullets, bold, italic, inline code, and links that open in the default browser.
- Outrein can update itself with Tauri's updater. […]

✓ Would write those notes into CHANGELOG.md
✓ Would delete 3 note files from changes/
✓ Would run npm run version:set 0.3.1
✓ Would commit "Release 0.3.1" on release/v0.3.1 and push it
✓ Would open a pull request into main
✓ Would merge it when its checks pass
✓ Would tag v0.3.1 and push it
✓ Would watch the Release workflow
✓ Would check the draft for Outrein.dmg, the updater archive and signature, and latest.json
✓ Would publish the release, not as a prerelease
  https://github.com/mrlynn/outrein/releases/tag/v0.3.1

✓ Dry run finished. Nothing changed.
```

A real dry run shows every note; the middle of that draft is shortened here.
