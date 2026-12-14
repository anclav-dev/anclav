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
    anclav is currently distributed without an Apple Developer ID signature or notarization.
    Install from the tap (Homebrew 7+ requires trusting third-party taps once):
      brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav

    After verifying the SHA-256 checksum against SHA256SUMS.txt on the GitHub Release page,
    remove the quarantine attribute before opening the app:
      xattr -dr com.apple.quarantine /Applications/anclav.app
  EOS
end
