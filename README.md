<h1 align="center">
  <a href="https://anclav.sh"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-dark.svg"><img src=".github/assets/logo-light.svg" alt="anclav" width="52" valign="middle" /></picture></a>&nbsp; anclav
</h1>

<p align="center">
  <a href="https://github.com/anclav-dev/anclav"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=%E2%98%85&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-dd6300?style=flat" alt="License: AGPL-3.0" /></a>
  <img src="https://img.shields.io/badge/macOS%2015%2B%20Apple%20Silicon%20%C2%B7%20Linux%20soon-222226?style=flat" alt="macOS 15+ Apple Silicon · Linux soon" />
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
</p>

<p align="center">
  <sub><b>English</b> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.zh-CN.md">中文</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.es.md">Español</a></sub>
</p>

<h2 align="center">Private Linux microVMs for AI agents on Mac.</h2>

<p align="center">
  Open source. Run Claude Code, Codex, Cursor, OpenCode, or a private isolated browser inside ~0.5 s Debian 13 microVMs with a fail-closed network per profile, RAM-only API keys, and zero access to your host Mac.
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>Download anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>Private Browser</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>Docs →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset=".github/assets/hero-profile.webp" type="image/webp">
    <img src=".github/assets/hero-profile.png" alt="anclav desktop app Profile (Control Hub) on claude-api showing WireGuard DE fail-closed exit, Isolation checks, synced projects, Host build bridge, and connected modules" width="960" />
  </picture>
</p>

## Features

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5 s Debian 13 microVMs

Each profile boots its own real Linux 6.12 kernel on Apple Hypervisor.framework with ~79 MiB APFS copy-on-write deltas, 0.03% idle CPU, and live 16 KiB RAM reclaim across Apple Silicon M1 to M4.

[Architecture](https://docs.anclav.sh/architecture/) · [Benchmarks →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset=".github/assets/features/microvms.webp" type="image/webp"><img src=".github/assets/features/microvms.png" alt="Animated anclav demo filtering Agents, opening claude-api, and inspecting the System drawer with 4 cores, 4 GB RAM, and AES-256 disk encryption" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Fail-closed network per profile

Every VM gets its own userspace smoltcp network stack: WireGuard, SOCKS5, HTTP, Tor chains, or completely offline (`--exit none`). Private LAN and IPv6 are blocked, and if a tunnel drops, traffic halts with 0 B routed through your Mac.

[Networking](https://docs.anclav.sh/network-exits/) · [Security Model →](https://docs.anclav.sh/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset=".github/assets/features/network.webp" type="image/webp"><img src=".github/assets/features/network.png" alt="Animated anclav Network demo verifying WireGuard DE exit lock, halting fail-closed on tunnel drop with 0 B host fallback, and restoring cleanly" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Keep your editor over vsock:22

Open any isolated project in 1 click from Cursor, Zed, VS Code, Windsurf, Antigravity, or connect AI managers like Claude Desktop, Codex, OpenCode, T3 Code, and cmux over local virtio-vsock with zero open TCP ports.

[Editors & SSH →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset=".github/assets/features/editors.webp" type="image/webp"><img src=".github/assets/features/editors.png" alt="Animated anclav Control Hub demo opening the editor picker with Cursor, Zed, VS Code, Windsurf, Antigravity, Claude Desktop, OpenCode, Codex, T3 Code, Orca, herdr, and cmux" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM-only secrets & Safe 2-way sync

API keys stay in macOS Keychain, 1Password, or Bitwarden and enter guest session RAM only (0 B written to guest disk). Fast BLAKE3 two-way project sync holds risky autorun files like `.git/hooks` and `.mcp.json` for explicit review.

[Secret Stores](https://docs.anclav.sh/secrets-and-proxy/) · [Request Journal →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset=".github/assets/features/sync.webp" type="image/webp"><img src=".github/assets/features/sync.png" alt="Animated anclav Projects demo expanding web-console and opening the BLAKE3 review diff for held .git/hooks/post-checkout" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Built-in Isolated Browser & Device Identity

Complete OAuth logins or run standalone private browsing inside built-in Camoufox routed through the same profile exit, paired with clean per-VM hardware identity (`MIDR_EL1`, OS font ISO, timezone/locale) and a local XChaCha20 Vault + TOTP.

[Private Browser](https://anclav.sh/privacy/) · [Docs →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset=".github/assets/features/browser.webp" type="image/webp"><img src=".github/assets/features/browser.png" alt="Animated anclav Isolated Browser demo running Camoufox and copying a live 2FA TOTP code from the host-only Vault popover" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Offline host-build & anclav CLI

Everything in the desktop app works from one scriptable Rust CLI. Need Xcode or native macOS builds? `host-build` runs synced projects inside an offline macOS Seatbelt sandbox over `vsock:7003` after explicit host approval.

[CLI Reference](https://docs.anclav.sh/cli-reference/) · [Host Build →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/cli-reference/"><picture><source srcset=".github/assets/features/cli.webp" type="image/webp"><img src=".github/assets/features/cli.png" alt="Animated anclav Host Build Bridge demo copying host-build cargo test and approving web-console for offline Seatbelt builds" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Remote 24/7 KVM Servers (Beta)

Move profiles to your own Linux KVM servers (kernel >= 6.15) with AES-256 encrypted storage at rest and 24/7 systemd auto-start, managed from the same desktop app and CLI.

[Remote Servers →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset=".github/assets/features/remote-kvm.webp" type="image/webp"><img src=".github/assets/features/remote-kvm.png" alt="Animated anclav Remote KVM Servers demo expanding ch-arm-02 running Linux 6.15.2-arm64 with gocryptfs and checking server health" width="100%" /></picture></a>
</td>
</tr>
</table>

**Also in the box:**

- **[Three Built-in Presets](https://anclav.sh/privacy/)**: switch between `AI Agent`, `Private Browser`, and `Clean Linux` (zero AI tools, zero browser, optional offline mode).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: move browser sessions and cookies cleanly between profiles without touching host browser profiles.
- **[Encrypted `.anclav` Bundles](https://docs.anclav.sh/cli-reference/)**: export and restore full profiles as streaming Argon2id + XChaCha20-Poly1305 archives.
- **[Isolation Probe (`anclav probe`)](https://docs.anclav.sh/security-model/)**: 20 automated checks verifying exit pin, DNS, IPv6, LAN blocking, and zero host leakage.
- **[Host MCP Bridge (`anclav mcp`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Agent Setup Guide (`/agent.md`)](https://anclav.sh/agent.md)**: compact host stdio MCP server (no secret access, no delete tools) plus a machine-readable 1-prompt install and verification playbook for Codex, Antigravity, Cursor, and Claude.
- **[Zero Telemetry & Zero Root](https://anclav.sh/privacy-policy/)**: the desktop app and CLI send zero telemetry, require no account, and run without `sudo`.

---

## Works with your editors & agents

7 IDEs with 1-click SSH folder opening, 8 AI managers with guided SSH setup, and any CLI agent inside Debian 13.

<p>
  <strong>1-click SSH IDEs:</strong><br />
  <a href="https://antigravity.google"><kbd><img src=".github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/cursor-dark.svg"><img src=".github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src=".github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src=".github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src=".github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src=".github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src=".github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI Managers (guided SSH):</strong><br />
  <a href="https://claude.ai/download"><kbd><img src=".github/assets/icons/claude.svg" alt="Claude Desktop" width="16" valign="middle" /> Claude Desktop</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/openai-dark.svg"><img src=".github/assets/icons/openai-light.svg" alt="Codex" width="16" valign="middle" /></picture> Codex</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/opencode-dark.svg"><img src=".github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <a href="https://t3.codes"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/t3code-dark.svg"><img src=".github/assets/icons/t3code-light.svg" alt="T3 Code" width="16" valign="middle" /></picture> T3 Code</kbd></a> &nbsp;
  <a href="https://orca.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/orca-dark.svg"><img src=".github/assets/icons/orca-light.svg" alt="Orca" width="16" valign="middle" /></picture> Orca</kbd></a> &nbsp;
  <a href="https://herdr.dev"><kbd><img src=".github/assets/icons/herdr.png" alt="herdr" width="16" valign="middle" /> herdr</kbd></a> &nbsp;
  <a href="https://cmux.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/cmux-dark.svg"><img src=".github/assets/icons/cmux-light.svg" alt="cmux" width="16" valign="middle" /></picture> cmux</kbd></a> &nbsp;
  <a href="https://superset.sh"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/superset-dark.svg"><img src=".github/assets/icons/superset-light.svg" alt="Superset" width="16" valign="middle" /></picture> Superset</kbd></a> &nbsp;
</p>

<p>
  <strong>CLI Agents inside the VM:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src=".github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/kimi-dark.svg"><img src=".github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/copilot-dark.svg"><img src=".github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ any SSH / CLI agent</kbd>
</p>

---

## Install

macOS 15+ (Apple Silicon) today · Linux x86_64 & arm64 (`.deb`, `.rpm`, `AUR`, `AppImage` via KVM) coming next.

- **[Download from anclav.sh/download](https://anclav.sh/download/)** or install via Homebrew:

```bash
# One-line installer (Desktop app + CLI, verifies SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew (Homebrew 7+, Desktop app + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# CLI only (without desktop app)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# Upgrade later via Homebrew
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### Or let your agent configure anclav via MCP

Connect the opt-in host-side `anclav mcp` server in 1 click for Cursor or Claude Desktop (`Settings -> Integrations & Labs`), or add it to any MCP client and tell your agent which profiles, exits, and modules you need:

```json
{
  "mcpServers": {
    "anclav": {
      "command": "anclav",
      "args": ["mcp"]
    }
  }
}
```

Exposes 6 non-destructive host tools (`profiles`, `network`, `modules`, `folders`, `servers`, `system`) over host stdio only: no delete actions and zero access to Vault secrets or browser cookies.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: Desktop app + Rust CLI, ~0.5 s Debian 13 microVMs, smoltcp fail-closed networking, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Remote Linux KVM Servers (Beta)**: 24/7 remote profiles on Linux KVM >= 6.15 with encrypted disks
- [ ] **Linux Desktop & CLI (Next)**: Native KVM support for `x86_64` & `arm64` packaged as `.deb`, `.rpm`, `AUR`, and `AppImage`

---

## Community & Links

- **Discussions:** Ask questions and share setups in [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues & Security:** Report bugs in [Issues](https://github.com/anclav-dev/anclav/issues) or disclose vulnerabilities privately via [SECURITY.md](SECURITY.md).
- **Documentation:** Full architecture, threat model, and CLI guides at [docs.anclav.sh](https://docs.anclav.sh/).
- **Comparisons:** Honest trade-offs vs Docker, OrbStack, cloud sandboxes, and browser tools at [anclav.sh/comparisons](https://anclav.sh/comparisons/).

---

## License

anclav is open source under [AGPL-3.0-only](LICENSE). Commercial licensing for organizations with requirements outside AGPL-3.0 is available in [LICENSE-COMMERCIAL.md](LICENSE-COMMERCIAL.md) and at [anclav.sh/pricing](https://anclav.sh/pricing/).
