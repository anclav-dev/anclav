# anclav

A private environment for AI coding agents: each profile is a light Linux VM (or
remote Linux server) with a stable device identity and its own network exit,
reachable over SSH by any editor or agent UI (Cursor, Zed, OpenCode, Claude
Desktop, VS Code, or a terminal), plus an isolated browser with the same
fingerprint for signing in.

## Status & features

Works on macOS / Apple silicon from the CLI and the desktop app (`apps/desktop`,
UI in `web/`):

- **Isolated machines & remote servers:** light Linux VMs (libkrun) and remote
  Linux servers managed through the same profiles, with signed guest image
  downloads or local builds (`image/builder/run-builder.sh`).
- **Network exits & verification:** system, HTTP/SOCKS5 proxy, WireGuard, or
  chained entry hops (`Entry -> Exit`); reusable proxy library with bulk import;
  exit IP/country pinning and multi-provider exit verification; no-telemetry
  presets per AI coding tool and custom blocked hosts; live connection log and
  request journal.
- **Browser:** Camoufox inside the machine with a coherent device fingerprint,
  managed browser extensions, and an update checker
  (`image/builder/run-builder.sh browser` builds its layer).
- **Workflow & tools:** two-way project sync, machine file browser with optional
  upload metadata stripping, live process list, harnesses/providers/custom models
  configuration, sandboxed macOS `anclav host-build`, integrated terminal, menu
  bar tray, and 6 desktop UI locales (`en`, `ru`, `zh`, `ja`, `ko`, `es`).
- **Secrets:** stored in the local encrypted secret vault (`vault.enc`,
  XChaCha20-Poly1305) unlocked by a single macOS Keychain master key
  (`anclav.vault`), or directly in 1Password / Bitwarden.

## Try it

```sh
scripts/setup.sh                      # git hook, guest target, patched libkrun
scripts/dev-cert.sh                   # optional: local signing cert to avoid repeated Keychain prompts
image/builder/run-builder.sh build    # guest image into build/image
cargo xtask build                     # anclav + signed anclav-vmm in target/release

E=target/release/anclav
$E image-import build/image
$E new "Client A" --exit system       # draws a fake device; without --exit nothing leaves
$E start client-a                     # first start applies it (~1-4 s), then boots (~0.5 s)
$E ssh client-a                       # shell inside; nothing of the host's env is sent
$E set client-a --exit socks5://user@host:1080   # asks for the password; or http://..., system, none
$E set client-a --proxy -             # paste a seller's line at the prompt (socks5://user:pass@host:1080, host:port:user:pass, …)
$E set client-a --exit wireguard:client-a.conf   # a wg-quick file; list shows the tunnel's state
$E set client-a --preset codex=off --block metrics.example.com   # telemetry presets: all on by default
$E browser client-a --url https://claude.ai/login   # the profile's browser, in its machine
$E native-host install                # register the browser session-transfer extension host
$E project add client-a ~/code/app    # two-way sync with ~/work/app while it runs
$E project list client-a              # synced / syncing N / conflicts K / held back N
$E host-build run client-a app cargo -- ...   # sandboxed macOS host build for a synced project
$E proxy-lib add - --name eu-1        # save a proxy to the shared library (`proxy-lib bind <profile> <id>`)
$E entry set-default tor              # fail-closed entry hop before proxy exits (tor, proxy, wireguard:, ssh:)
$E folder add Work                    # group profiles into folders (`folder assign <profile> <id>`)
$E server add Prod 203.0.113.10 --user anclav         # remote Linux KVM server (`server check`, `install`, `new --server`)
$E doctor                             # remove Keychain items that belong to no profile
$E uninstall                          # list all anclav wrote on this computer, remove it once you type «remove»
$E probe client-a                     # what the guest sees; flags any host value
$E bench client-a                     # cold starts and warm commands
```

The desktop app (`apps/desktop`, UI in `web/`) runs on the same core:

```sh
cd web && npm ci
npm run tauri dev                     # uses target/release/anclav{,-vmm} from `cargo xtask build`
npm run tauri build -- --debug        # anclav.app with anclav, a signed anclav-vmm and libkrun inside
```

Run `scripts/dev-cert.sh` once to install a local self-signed Code Signing
certificate (`Anclav Local Dev`) in your login Keychain. `cargo xtask build`
picks it up automatically (and local Tauri builds can use
`APPLE_SIGNING_IDENTITY="Anclav Local Dev"`), giving dev builds a stable signing
identity and eliminating repeated macOS Keychain prompts across rebuilds.

## Data, secrets, and uninstall

Data lives in `ANCLAV_HOME` (default `~/Library/Application Support/Anclav`); the
app honours it too.
Each running machine logs its connections to `run/<short>/net.log` there.
Secrets (proxy passwords, WireGuard keys, server credentials, and provider keys)
are stored in the local encrypted vault (`vault.enc`, XChaCha20-Poly1305) unlocked
by one macOS Keychain master key (`anclav.vault`), or directly in 1Password /
Bitwarden.

`anclav uninstall` lists everything anclav wrote on this computer and removes it
after you type «remove» (`--yes` skips the question): running machines are stopped
first, then the data directory's own entries go (a file of yours there stays), this
data directory's Keychain items (services `anclav.vault`, `anclav.exit`,
`anclav.server`, and `anclav.proxy`), the app's places in `~/Library` (WebKit,
Caches, HTTPStorages, Preferences, Saved Application State under
`app.anclav.desktop`; only for the default data directory), and the `Include` line
in `~/.ssh/config`. Items in 1Password or Bitwarden are listed and removed only
with `--with-store-items`; what profiles keep on your servers stays.
A copied (or restored) data directory shares its secret items with the original: they
are kept until `anclav doctor --new-scope` gives the copy its own. A folder in
`ANCLAV_HOME` that also holds things not anclav's is refused unless
`--shared-folder` says to remove only anclav's entries (a folder such as `images/`
counts as anclav's only when all in it is).
The app itself stays: drag anclav.app to the Trash.

## Map

- `crates/` — the Rust workspace (domain, application services, VMM supervisor, network stack, guest agent, secret stores, CLI)
- `apps/` — the Tauri desktop shell (`apps/desktop`)
- `web/` — the desktop app UI (React, TypeScript, Tailwind)
- `extensions/` — browser session-transfer extension (`extensions/session-transfer`)
- `xtask/` — build, check, signing, size-budget, and VM test tasks
- `scripts/` — setup, local dev cert (`dev-cert.sh`), release & extension packaging (`release-artifacts.sh`, `package-extension.sh`)
- `image/` — guest image build (Debian 13, mmdebstrap, isolated browser layer)
- `third_party/libkrun/` — pinned libkrun with our patches
- `packaging/` — Homebrew Cask & Formula templates

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`).
