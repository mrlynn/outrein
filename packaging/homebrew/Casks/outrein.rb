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
