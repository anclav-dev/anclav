<h1 align="center">
  <a href="https://anclav.sh"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-dark.svg"><img src=".github/assets/logo-light.svg" alt="anclav" width="52" valign="middle" /></picture></a>&nbsp; anclav
</h1>

<p align="center">
  <a href="https://github.com/anclav-dev/anclav"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=%E2%98%85&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-dd6300?style=flat" alt="License: AGPL-3.0-only" /></a>
  <img src="https://img.shields.io/badge/macOS%20%26%20Linux-Apple%20Silicon%20%C2%B7%20x86__64%20%26%20arm64-222226?style=flat" alt="macOS &amp; Linux (Apple Silicon · x86_64 &amp; arm64)" />
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
</p>

<p align="center">
  <sub><b>English</b> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.zh-CN.md">中文</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.es.md">Español</a></sub>
</p>

<h2 align="center">Private Linux microVMs for AI agents.</h2>

<p align="center">
  Open source. Run coding agents or an isolated browser inside ~0.5 s Debian 13 microVMs on macOS &amp; Linux with a fail-closed network per profile, RAM-only host API keys, and zero access to your host machine.
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>Download anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>Private Browser</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>Docs →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset=".github/assets/hero-banner.webp" type="image/webp">
    <img src=".github/assets/hero-banner.png" alt="anclav: Private Linux workspaces for AI agents (~0.5 s microVMs, fail-closed exits, own browser, zero host access) with live desktop workspace preview" width="960" />
  </picture>
</p>

## Features

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5 s Debian 13 microVMs

Each profile boots its own real Linux 6.12 kernel from Ed25519-signed `arm64`/`x86_64` Debian 13 images ([anclav-dev/anclav-images](https://github.com/anclav-dev/anclav-images)) on Apple Hypervisor.framework (Apple Silicon) or native Linux KVM (`x86_64` & `arm64`) with ~79 MiB copy-on-write deltas, 0.03% idle CPU, and live 16 KiB RAM reclaim.

[Architecture](https://docs.anclav.sh/architecture/) · [Benchmarks →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset=".github/assets/features/microvms.webp" type="image/webp"><img src=".github/assets/features/microvms.png" alt="Animated anclav demo filtering profiles, opening a workspace, and inspecting the System drawer with 4 cores, 4 GB RAM, and AES-256 disk encryption" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Fail-closed network per profile

Every VM gets its own userspace smoltcp network stack: WireGuard, SOCKS5, SSH, HTTP, Tor chains, or completely offline (`--exit none`), with **Quick proxy** paste/saved lists for instant switching. Private LAN and IPv6 are blocked, and if a tunnel drops, traffic halts fail-closed with `0 leaks` and `0 B` routed through your host.

[Networking](https://docs.anclav.sh/network-exits/) · [Security Model →](https://docs.anclav.sh/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset=".github/assets/features/network.webp" type="image/webp"><img src=".github/assets/features/network.png" alt="Animated anclav Network demo applying Frankfurt SOCKS5 via Quick proxy, verifying 0 leaks fail-closed isolation, halting on drop with 0 B host fallback, and restoring cleanly" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Keep your editor over vsock:22

Open any isolated project in 1 click from your local editor or terminal over local virtio-vsock with zero open TCP ports.

[Editors & SSH →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset=".github/assets/features/editors.webp" type="image/webp"><img src=".github/assets/features/editors.png" alt="Animated anclav Control Hub demo opening an isolated project in a local editor over virtio-vsock" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM-only secrets & Safe 2-way sync

API keys stay in your host secret store (default `0600` keyfile at `~/.config/anclav/keys` with zero Keychain prompts on fresh macOS, or optional macOS Keychain, Linux Secret Service via `secret-tool`, 1Password `anclav`, or Bitwarden `anclav`) and enter guest session RAM only (0 B written to guest disk). Fast BLAKE3 two-way project sync holds risky autorun files like `.git/hooks` and `.mcp.json` for explicit review.

[Secret Stores](https://docs.anclav.sh/secrets-and-proxy/) · [Request Journal →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset=".github/assets/features/sync.webp" type="image/webp"><img src=".github/assets/features/sync.png" alt="Animated anclav Projects demo expanding a synced repository and reviewing a held .git/hooks diff" width="100%" /></picture></a>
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

### Control VMs & Browser via MCP

7 host-side MCP tools plus the `anclav browser` CLI manage isolated profiles, exits, modules, and driverless shared-window RFB/X11 control of the built-in Camoufox browser over `view.sock` (`isTrusted: true`, no open WebDriver/CDP ports). Enabled per profile with an instant 1-click `Stop agent` kill switch.

[MCP Server](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp) · [Agent Guide →](https://anclav.sh/agent.md)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset=".github/assets/features/mcp-browser.webp" type="image/webp"><img src=".github/assets/features/mcp-browser.png" alt="Animated anclav demo enabling Allow AI agent control in Browser settings, opening Camoufox with Agent active, and clicking Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Offline host-build & anclav CLI

Everything in the desktop app works from one scriptable Rust CLI. Need Xcode or native macOS builds? `host-build` runs synced projects inside an offline macOS Seatbelt sandbox over `vsock:7003` after explicit host approval.

[CLI Reference](https://docs.anclav.sh/cli-reference/) · [Host Build →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/cli-reference/"><picture><source srcset=".github/assets/features/cli.webp" type="image/webp"><img src=".github/assets/features/cli.png" alt="Animated anclav Host Build Bridge demo copying host-build cargo test and approving a synced project for offline Seatbelt execution" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Remote Linux Servers (KVM & Direct VPS)

Connect any `x86_64` or `arm64` Linux VPS: KVM hosts (`--mode vm`) run multiple encrypted 24/7 microVMs on one server, while non-KVM servers use **Direct VPS mode** (`--mode direct`, `1 VPS = 1 profile`) with host RAM `vault_proxy` (`0 B` on VPS disk), Terminal, Files, `.git/hooks` quarantine, Browser, Ports, Processes, Request Journal, and `anclav mcp`. Works as a **Thin Client** without downloading a local VM image.

[Remote Servers →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset=".github/assets/features/remote-kvm.webp" type="image/webp"><img src=".github/assets/features/remote-kvm.png" alt="Animated anclav Remote Servers demo showing eu-arm-01 KVM microVMs and ch-vps-02 Direct VPS, expanding a KVM host, and running a health check" width="100%" /></picture></a>
</td>
</tr>
</table>

**Also in the box:**

- **[Three Built-in Presets](https://anclav.sh/privacy/)**: switch between `AI Agent`, `Private Browser`, and `Clean Linux` (zero AI tools, zero browser, optional offline mode).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: move browser sessions and cookies cleanly between profiles without touching host browser profiles.
- **[Encrypted `.anclav` Bundles](https://docs.anclav.sh/cli-reference/)**: export and restore full profiles as streaming Argon2id + XChaCha20-Poly1305 archives.
- **[Isolation Probe & Readiness (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` inspects 27 offline isolation facts inside the guest, `anclav probe <id> --reputation` checks exit IP, country, and IP reputation through the profile's exit, and `anclav ready <id>` runs an end-to-end readiness check.
- **[Ed25519-Signed Auto-Updater](https://anclav.sh/download/)**: built-in verified updates for macOS `.app` and Linux `.AppImage` while running VMs keep running.
- **[Host MCP Bridge (`anclav mcp`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Agent Setup Guide (`/agent.md`)](https://anclav.sh/agent.md)**: 7 host stdio tools (no secret access, no delete tools, opt-in browser control with `Stop agent`) plus a machine-readable 1-prompt install and verification playbook.
- **[Zero Telemetry & Zero Root](https://anclav.sh/privacy-policy/)**: the desktop app and CLI send zero telemetry, require no account, and run without `sudo`.

---

## Works with your editors & agents

7 IDEs with 1-click SSH folder opening, 8 AI managers with guided SSH setup, a built-in `CLI | Desktop` switcher for Claude Code, Codex, and OpenCode, and 7 built-in CLI harnesses (plus any SSH / CLI agent inside Debian 13).

<p>
  <strong>1-click SSH IDEs:</strong><br />
  <a href="https://antigravity.google"><kbd><img src=".github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src=".github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/cursor-dark.svg"><img src=".github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src=".github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src=".github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src=".github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src=".github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI Managers (guided SSH):</strong><br />
  <a href="https://orca.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/orca-dark.svg"><img src=".github/assets/icons/orca-light.svg" alt="Orca" width="16" valign="middle" /></picture> Orca</kbd></a> &nbsp;
  <a href="https://t3.codes"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/t3code-dark.svg"><img src=".github/assets/icons/t3code-light.svg" alt="T3 Code" width="16" valign="middle" /></picture> T3 Code</kbd></a> &nbsp;
  <a href="https://claude.ai/download"><kbd><img src=".github/assets/icons/claude.svg" alt="Claude Desktop" width="16" valign="middle" /> Claude Desktop</kbd></a> &nbsp;
  <a href="https://herdr.dev"><kbd><img src=".github/assets/icons/herdr.png" alt="herdr" width="16" valign="middle" /> herdr</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/openai-dark.svg"><img src=".github/assets/icons/openai-light.svg" alt="Codex" width="16" valign="middle" /></picture> Codex</kbd></a> &nbsp;
  <a href="https://cmux.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/cmux-dark.svg"><img src=".github/assets/icons/cmux-light.svg" alt="cmux" width="16" valign="middle" /></picture> cmux</kbd></a> &nbsp;
  <a href="https://superset.sh"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/superset-dark.svg"><img src=".github/assets/icons/superset-light.svg" alt="Superset" width="16" valign="middle" /></picture> Superset</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/opencode-dark.svg"><img src=".github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
</p>

<p>
  <strong>7 Built-in CLI Harnesses inside the VM (plus <code>CLI | Desktop</code> switcher for Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src=".github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/openai-dark.svg"><img src=".github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src=".github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/copilot-dark.svg"><img src=".github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/cursor-dark.svg"><img src=".github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/kimi-dark.svg"><img src=".github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/icons/opencode-dark.svg"><img src=".github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ any SSH / CLI agent</kbd>
</p>

---

## Install

Available for **macOS 15+ (Apple Silicon)** and **Linux (`x86_64` & `arm64` via KVM)**.

- **[Download from anclav.sh/download](https://anclav.sh/download/)** (`.dmg` for macOS, `.AppImage` / `.deb` / CLI tarball for Linux; built-in Ed25519-signed auto-updater for macOS `.app` and Linux `.AppImage` keeps running VMs alive) or grab assets directly from **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Universal one-line installer (macOS & Linux, Desktop app + CLI, verifies SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# CLI-only one-line installer (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew on macOS (Homebrew 7+, Desktop app + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# Homebrew CLI-only on macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Or let your agent configure anclav via MCP

Enable the host-side `anclav mcp` server in `Settings -> Integrations` or add it to any local MCP client, or point your agent directly to **[anclav.sh/agent.md](https://anclav.sh/agent.md)** for 1-prompt install and setup:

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

Exposes 7 host tools (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) over host stdio only: no delete actions, zero access to Vault secrets or raw cookies, and per-profile opt-in browser control with an instant `Stop agent` kill switch.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: Desktop app + Rust CLI, ~0.5 s Debian 13 microVMs, smoltcp fail-closed networking, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: Native KVM support (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP tools & `anclav browser` CLI**: Native RFB/X11 browser control over `view.sock` (`isTrusted: true`, zero WebDriver/CDP, per-profile opt-in, 1-click `Stop agent`)
- [x] **Remote Linux Servers + Thin Client**: Any `x86_64` or `arm64` Linux VPS via KVM microVMs (`--mode vm`) or Direct VPS (`--mode direct`, `1 VPS = 1 profile`, host RAM `vault_proxy`, `0 B` on VPS disk, Terminal, Files, `.git/hooks` quarantine, Browser, Ports, Processes, Request Journal, and `anclav mcp`) without downloading a local VM image
- [ ] **Windows desktop & CLI** (Planned)
- [ ] **Hardware confidential VMs (AMD SEV-SNP / Intel TDX)** (Planned)
- [ ] **Remote KVM `127.0.0.1` port bridge** (already works locally and on Direct VPS) (Planned)
- [ ] **Linux `.rpm` / AUR packages** (Planned)

---

## Community & Links

- **Discussions:** Ask questions and share setups in [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues & Security:** Report bugs in [Issues](https://github.com/anclav-dev/anclav/issues) or disclose vulnerabilities privately via [SECURITY.md](SECURITY.md).
- **Documentation:** Full architecture, threat model, and CLI guides at [docs.anclav.sh](https://docs.anclav.sh/).
- **Comparisons:** Honest trade-offs vs Docker, OrbStack, cloud sandboxes, and browser tools at [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** Russian-language channel at [t.me/anclav_sh](https://t.me/anclav_sh).
- **Email:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## License

anclav is open source under [AGPL-3.0-only](LICENSE). Commercial licensing for organizations with requirements outside AGPL-3.0 is available in [LICENSE-COMMERCIAL.md](LICENSE-COMMERCIAL.md) and at [anclav.sh/pricing](https://anclav.sh/pricing/).
