cask "anclav" do
  arch arm: "arm64"

  version "0.1.0"
  sha256 "REPLACE_WITH_SHA256"

  url "https://github.com/anclav-dev/anclav/releases/download/v#{version}/anclav-#{version}-macos-#{arch}.dmg"
  name "anclav"
  desc "Isolated local Linux workstations with per-profile exits and browser"
  homepage "https://github.com/anclav-dev/anclav"

  # The app updates itself (signed in-app updater); `brew upgrade` leaves it
  # alone unless asked with --greedy, so the two never fight over versions.
  auto_updates true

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
    Homebrew asks you to trust this tap once: `brew trust anclav-dev/tap`.
    After verifying SHA256SUMS.txt on GitHub Releases, clear the quarantine attribute:
      xattr -dr com.apple.quarantine /Applications/anclav.app
    or allow it once in System Settings → Privacy & Security → Open Anyway.
  EOS
end
