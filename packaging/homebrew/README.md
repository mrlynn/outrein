# Homebrew tap for Outrein

Install Outrein on a Mac:

```sh
brew install --cask mrlynn/outrein/outrein
```

The cask is `Casks/outrein.rb`. It downloads `Outrein.dmg` from the matching GitHub release. After each published release, the Outrein repository updates the version and SHA-256 here.

Until builds are signed with an Apple Developer ID, macOS may say it cannot check the app. Open Outrein once and click Done, then go to System Settings › Privacy & Security and click Open Anyway.
