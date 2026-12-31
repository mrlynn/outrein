cask "outrein" do
  version "0.8.1"
  sha256 "3e2ed8a8fa71baa5c3dc573d104b86a6c6f0028304000328ea6f055a2548a010"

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
