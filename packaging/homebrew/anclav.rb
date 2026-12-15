cask "anclav" do
  arch arm: "arm64"

  version "0.1.0"
  sha256 "REPLACE_WITH_SHA256"

  url "https://github.com/anclav-dev/anclav/releases/download/v#{version}/anclav-#{version}-macos-#{arch}.dmg"
  name "anclav"
  desc "Isolated local Linux workstations with per-profile exits and browser"
  homepage "https://github.com/anclav-dev/anclav"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "anclav.app"
  binary "#{appdir}/anclav.app/Contents/MacOS/anclav"

  zap trash: [
    "~/Library/Application Support/Anclav",
    "~/Library/Application Support/anclav",
    "~/Library/Caches/app.anclav.desktop",
    "~/Library/HTTPStorages/app.anclav.desktop",
    "~/Library/HTTPStorages/app.anclav.desktop.binarycookies",
    "~/Library/Preferences/app.anclav.desktop.plist",
    "~/Library/Saved Application State/app.anclav.desktop.savedState",
    "~/Library/WebKit/app.anclav.desktop",
  ]

  caveats <<~EOS
    anclav is an unsigned open-source build (no Apple Developer ID notarization).
    To install without macOS Gatekeeper quarantine (Homebrew 7+ requires `brew trust anclav-dev/tap` once):
      brew install --cask --no-quarantine anclav-dev/tap/anclav

    If you installed without --no-quarantine, clear the quarantine attribute after verifying SHA256SUMS.txt on GitHub Releases:
      xattr -dr com.apple.quarantine /Applications/anclav.app
  EOS
end
