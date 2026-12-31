# Install Outrein

Outrein is a Mac app for macOS 13 or later, on Apple Silicon and Intel.

## Homebrew

```sh
brew install --cask mrlynn/outrein/outrein
```

That copies Outrein to Applications and links the `outrein` command into Homebrew's bin folder. Homebrew looks up the public tap [mrlynn/homebrew-outrein](https://github.com/mrlynn/homebrew-outrein).

Do not pass `--no-quarantine`. That flag is deprecated. If macOS blocks the first open, use the Gatekeeper steps below.

### Seed the tap for the first release

The tap repository exists and starts empty. Before `brew install --cask mrlynn/outrein/outrein` can work, put these two files on `main` in `mrlynn/homebrew-outrein`.

`Casks/outrein.rb`:

```ruby
cask "outrein" do
  version "0.6.0"
  sha256 "6965180a5070177fb43c5886bf0103e6a1378bb1f9a4ba302e22e9a7befdf6b9"

  url "https://github.com/mrlynn/outrein/releases/download/v#{version}/Outrein.dmg"
  name "Outrein"
  desc "Private local chat with open models on your Mac"
  homepage "https://github.com/mrlynn/outrein"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: :ventura

  app "Outrein.app"
  binary "#{appdir}/Outrein.app/Contents/MacOS/outrein"

  zap trash: "~/Library/Application Support/com.outrein.app"

  caveats <<~EOS
    Until Outrein is signed with an Apple Developer ID, macOS may say it
    cannot check the app. Open Outrein once and click Done, then go to
    System Settings › Privacy & Security and click Open Anyway.
  EOS
end
```

`README.md`:

````markdown
# Homebrew tap for Outrein

Install Outrein on a Mac:

```sh
brew install --cask mrlynn/outrein/outrein
```

The cask is `Casks/outrein.rb`. It downloads `Outrein.dmg` from the matching GitHub release. After each published release, the Outrein repository updates the version and SHA-256 here.

Until builds are signed with an Apple Developer ID, macOS may say it cannot check the app. Open Outrein once and click Done, then go to System Settings › Privacy & Security and click Open Anyway.
````

The same files live in this repository at `packaging/homebrew/Casks/outrein.rb` and `packaging/homebrew/README.md`. After the next published release, the cask's version and SHA-256 change; the tap workflow writes the new values.

### Token for CI to push the tap

`GITHUB_TOKEN` on `mrlynn/outrein` cannot write to `mrlynn/homebrew-outrein`. Create a fine-grained token that can write only that tap, then store it as a secret on the Outrein repository.

1. Open [GitHub fine-grained tokens](https://github.com/settings/personal-access-tokens/new).
2. Token name: `outrein-homebrew-tap`.
3. Expiration: pick a date you will renew, or the longest your account allows.
4. Resource owner: `mrlynn`.
5. Repository access: **Only select repositories**, then choose **homebrew-outrein** only.
6. Permissions → Repository permissions → **Contents**: **Read and write**. Leave every other permission at No access. Metadata stays read-only, which GitHub adds on its own.
7. Generate the token and copy it. GitHub shows it once.

Then add the secret on the Outrein repository:

1. Open [mrlynn/outrein](https://github.com/mrlynn/outrein) → **Settings**.
2. **Secrets and variables** → **Actions**.
3. **New repository secret**.
4. Name: `HOMEBREW_TAP_TOKEN`.
5. Secret: paste the token.
6. **Add secret**.

From the command line, after `gh` is signed in as someone who can write secrets on `mrlynn/outrein`:

```sh
gh secret set HOMEBREW_TAP_TOKEN --repo mrlynn/outrein
```

Paste the token when asked.

When a release is published, `.github/workflows/homebrew-tap.yml` downloads `SHA256SUMS.txt`, writes `Casks/outrein.rb`, and pushes it to `mrlynn/homebrew-outrein`. If `HOMEBREW_TAP_TOKEN` is missing, that step prints:

```
HOMEBREW_TAP_TOKEN is not set. Skipping the push to mrlynn/homebrew-outrein. Create a fine-grained token with Contents: Read and write on mrlynn/homebrew-outrein only, add it as a repository secret named HOMEBREW_TAP_TOKEN on mrlynn/outrein, then re-run. See docs/install.md.
```

and exits 0, so the release itself still succeeds. `npm run release -- --publish` does the same push after it publishes, using `HOMEBREW_TAP_TOKEN` from the environment.

## Disk image

**[Download Outrein.dmg](https://github.com/mrlynn/outrein/releases/latest/download/Outrein.dmg)**, open it, and drag Outrein to Applications.

Installed copies then read [latest.json](https://github.com/mrlynn/outrein/releases/latest/download/latest.json) for updates. See [updater.md](updater.md).

## First open, until the build is signed

Builds are not yet signed with an Apple Developer ID, so macOS cannot check who made the app. The first time:

1. Open Outrein and click **Done**.
2. Open **System Settings › Privacy & Security**.
3. Next to Outrein, click **Open Anyway**.

That is the whole step. You only do it once.

## First run

The first time Outrein opens, it looks at this Mac's chip, memory and free disk, and offers one model that fits. If Ollama, LM Studio, OMLX or another OpenAI-compatible server is already running with models, **Use what you already have** sits beside that download. Then you land in a chat. See [first-run.md](first-run.md).

The database stays in `~/Library/Application Support/com.outrein.app`. To keep Outrein's own models on another disk, use **Settings › Models › Models location**. See [built-in-engine.md](built-in-engine.md).

## Later: signing and notarization

When an Apple Developer ID is available, signed and notarized builds will skip the Gatekeeper step above. That needs:

- An Apple Developer Program membership and a **Developer ID Application** certificate
- These repository secrets in GitHub Actions (already named in `.github/workflows/release.yml`):
  - `APPLE_CERTIFICATE` — base64 of the `.p12`
  - `APPLE_CERTIFICATE_PASSWORD`
  - `APPLE_SIGNING_IDENTITY` — for example `Developer ID Application: Your Name (TEAMID)`
  - `APPLE_ID` — the Apple ID used for notarization
  - `APPLE_PASSWORD` — an app-specific password
  - `APPLE_TEAM_ID`

Nothing else in the app has to change. Until those secrets are set, the release workflow builds an ad-hoc signed app, and the notes stay honest about Open Anyway.
