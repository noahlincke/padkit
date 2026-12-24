# The Homebrew cask. scripts/package-manifests.sh fills in the version and
# checksum for a release; copy the result to Casks/padkit.rb in the tap.
cask "padkit" do
  version "@VERSION@"
  sha256 "@MACOS_SHA256@"

  url "https://github.com/noahlincke/padkit/releases/download/v#{version}/padkit-#{version}-macos.dmg"
  name "padkit"
  desc "Controller mapper: keys, mouse and gamepads per app, from one layout file"
  homepage "https://github.com/noahlincke/padkit"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: ">= :ventura"

  app "padkit.app"
  binary "#{appdir}/padkit.app/Contents/MacOS/padkit"

  uninstall launchctl: "org.lincke.padkit",
            quit:      "org.lincke.padkit",
            delete:    "~/Library/LaunchAgents/org.lincke.padkit.plist"

  zap trash: [
    "~/.config/padkit",
    "~/Library/Application Support/padkit",
    "~/Library/Logs/padkit.log",
  ]

  caveats <<~EOS
    Open padkit to enable login startup. Grant Input Monitoring and permission
    to control your Mac. Run `padkit status` for the System Settings pane.
  EOS
end
