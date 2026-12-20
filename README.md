<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset=".github/assets/hero-banner.webp" type="image/webp">
      <img src=".github/assets/hero-banner.png" alt="anclav: Private Linux workspaces for AI agents (~0.5 s microVMs, fail-closed exits, own browser, zero host access) with live desktop workspace preview" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Private Linux microVMs for AI agents.</strong><br />
  Run coding agents or an isolated browser in ~0.5 s on macOS, Linux &amp; Windows: fail-closed network, own browser, zero host access.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetry: opt-in (off by default)" /></a>
</p>

<p align="center">
  <b>English</b> · <a href="docs/readme/README.ru.md">Русский</a> · <a href="docs/readme/README.zh-CN.md">简体中文</a> · <a href="docs/readme/README.zh-TW.md">繁體中文</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.es.md">Español</a> · <a href="docs/readme/README.de.md">Deutsch</a> · <a href="docs/readme/README.fr.md">Français</a> · <a href="docs/readme/README.pt-BR.md">Português</a><br />
  <a href="docs/readme/README.it.md">Italiano</a> · <a href="docs/readme/README.pl.md">Polski</a> · <a href="docs/readme/README.uk.md">Українська</a> · <a href="docs/readme/README.tr.md">Türkçe</a> · <a href="docs/readme/README.nl.md">Nederlands</a> · <a href="docs/readme/README.vi.md">Tiếng Việt</a> · <a href="docs/readme/README.id.md">Bahasa Indonesia</a> · <a href="docs/readme/README.hi.md">हिन्दी</a> · <a href="docs/readme/README.ar.md">العربية</a> · <a href="docs/readme/README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Download</a> · <a href="https://docs.anclav.sh/">Docs</a> · <a href="https://anclav.sh/privacy/">Private Browser</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Comparisons</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Website</a></strong>
</p>

## Features

<table>
<tr>
<td width="50%" valign="middle">

### Own Linux VM per profile.

Every profile boots its own Debian 13 microVM in \~0.5 s. Run several side by side on one device.

- **\~0.5 s cold boot.** Separate Linux kernel per profile on macOS, Linux, or Windows.
- **\~79 MiB per profile.** Copy-on-write disks and 16 KiB live RAM reclaim keep five VMs light.
- **Encrypted and restorable.** AES-256 disks, snapshots and clones in one click.

[Learn more →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset=".github/assets/features/microvms.webp" type="image/webp"><img src=".github/assets/features/microvms.png" alt="anclav Overview showing five isolated Linux microVM profiles with live CPU and RAM charts, folder filters, and per-profile exits" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Own network per VM. Zero leaks.

WireGuard, SOCKS5, SSH, HTTP, Tor, or offline. Drop halts traffic with zero fallback.

- **Dedicated exit per VM.** Independent WireGuard, SOCKS5, SSH, HTTP, Tor, or offline route with private DNS.
- **Strict fail-closed.** If an exit drops, outbound traffic halts with zero host fallback.

[Learn more →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset=".github/assets/features/network.webp" type="image/webp"><img src=".github/assets/features/network.png" alt="Animated anclav Network demo applying Frankfurt SOCKS5, locking Country pin, running 6-API IP quality check, and pausing fail-closed on drift" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Sign in once. Inside the VM.

A built-in Camoufox browser runs on the profile's own network, so subscription logins work without an API bill.

- **Subscription login.** Claude, ChatGPT, Cursor and others sign in through the profile browser.
- **Vault + 2FA autofill.** Passwords and TOTP codes stay on the host and fill in one click.
- **Clean identity per profile.** Separate hardware identity, fonts and exit for every profile.

[Learn more →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset=".github/assets/features/browser.webp" type="image/webp"><img src=".github/assets/features/browser.png" alt="Animated anclav Camoufox browser signing into Claude OAuth inside the profile exit and completing Claude Code login in the VM terminal" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Move heavy work to a server.

Run profiles 24/7 on any Linux VPS: full microVMs with KVM, or Direct mode without it.

- **KVM microVMs.** Multiple isolated profiles running on one Linux server, managed from the same window.
- **Direct VPS.** No KVM? One Debian/Ubuntu VPS becomes one complete profile with browser, ports and journal.
- **Thin client.** Works with zero local VM image.

[Learn more →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset=".github/assets/features/remote-kvm.webp" type="image/webp"><img src=".github/assets/features/remote-kvm.png" alt="anclav Remote Servers comparison: Remote KVM server hosting four isolated microVM profiles alongside a Direct VPS node running as one complete profile" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Host Tools Bridge & anclav MCP.

Let an isolated VM call allowlisted host toolchains safely, or drive `anclav` externally from your agent.

- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Run allowlisted Xcode / `swift`, Blender, `cargo`, `node`, or `python3` in a macOS Seatbelt / Linux bubblewrap sandbox on a project copy with compact UI confirmation (**Ask every time / For this session / Always**) that auto-resets if build scripts change.
- **`anclav mcp` (host → VM).** Connect Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code, or Claude Desktop over local stdio MCP (7 tools across local, KVM, and Direct VPS) with opt-in Camoufox browser control and `Stop agent`, or script the same profiles from the CLI.

[Learn more →](https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp"><picture><source srcset=".github/assets/features/mcp-host-tools.webp" type="image/webp"><img src=".github/assets/features/mcp-host-tools.png" alt="Animated anclav computer-tools MCP Bridge approval card reviewing a sandboxed host tool call from inside a microVM with Ask every time, For this session, and Always controls" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset=".github/assets/features/mcp-browser.webp" type="image/webp"><img src=".github/assets/features/mcp-browser.png" alt="Animated anclav demo enabling Allow AI agent control in Browser settings, opening Camoufox with Agent active, and clicking Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Why not Docker?

Containers share one Linux kernel, fall back to host egress, and bind-mount your disk. `anclav` boots an isolated Linux microVM per profile.

- **Own kernel & fail-closed exit.** Separate Linux kernel (`libkrun` / KVM) and dedicated WireGuard, SOCKS5, HTTP, SSH, or Tor route with 0 B DNS leaks.
- **Built-in OAuth browser.** Camoufox runs behind the profile exit — no host browser or fragile VNC setups.
- **BLAKE3 sync + hook quarantine.** Native `ext4` speed; `.git/hooks` and `.mcp.json` wait for your review with 0 access to `~/.ssh`.

[Full comparison →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://anclav.sh/comparisons/"><picture><source srcset=".github/assets/features/why-not-docker.webp" type="image/webp"><img src=".github/assets/features/why-not-docker.png" alt="Architecture comparison between Docker containers sharing one kernel and host network vs anclav booting isolated Linux microVMs with per-profile exits and VM boundary" width="100%" /></picture></a>
</td>
</tr>
</table>

**Also in the box:**

- **[Three Built-in Presets](https://anclav.sh/privacy/)**: switch between `AI Agent`, `Private Browser`, and `Clean Linux` (zero AI tools, zero browser, optional offline mode).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: move browser sessions and cookies cleanly between profiles without touching host browser profiles.
- **[Encrypted `.anclav` Bundles](https://docs.anclav.sh/cli-reference/)**: export and restore full profiles as streaming Argon2id + XChaCha20-Poly1305 archives.
- **[Isolation Probe & Readiness (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` inspects 27 offline isolation facts inside the guest, `anclav probe <id> --reputation` checks exit IP, country, and IP reputation through the profile's exit, and `anclav ready <id>` runs an end-to-end readiness check.
- **[Ed25519-Signed Auto-Updater](https://anclav.sh/download/)**: built-in verified updates for macOS, Linux, and Windows while running VMs keep running.
- **[Bidirectional MCP (`anclav mcp` & `computer-tools`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Agent Setup Guide (`/agent.md`)](https://anclav.sh/agent.md)**: 7 host stdio tools (`anclav mcp`, no secret access, no delete tools, opt-in browser control with `Stop agent`), live `computer-tools` MCP Bridge (`rmcp v3`, OS sandbox, per-tool approval rules), plus a machine-readable 1-prompt install and verification playbook.
- **[Opt-in Telemetry & Zero Root](https://anclav.sh/privacy-policy/)**: strictly opt-in (off by default) with a live JSON preview before turning it on, zero IP/PII/code/paths/keys, respects `DO_NOT_TRACK` and `ANCLAV_NO_TELEMETRY`, and manual click-only error reports with preview and editing; no account or `sudo` required.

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

Available for **macOS 15+ (Apple Silicon)**, **Linux (`x86_64` & `arm64` via KVM)**, and **Windows (`x64` & `ARM64`)**.

- **[Download from anclav.sh/download](https://anclav.sh/download/)** (`.dmg` for macOS, `.AppImage` / `.deb` / CLI tarball for Linux, `.exe` / `.msi` for Windows; built-in Ed25519-signed auto-updater keeps running VMs alive) or grab assets directly from **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Universal one-line installer (macOS & Linux, Desktop app + CLI, verifies SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# CLI-only one-line installer (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew on macOS (Homebrew 7+, Desktop app + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew CLI-only on macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** releases are currently unsigned. After installing via `.dmg` or Homebrew, run `xattr -dr com.apple.quarantine /Applications/anclav.app` once (or use the `curl` installer above, which clears quarantine automatically).

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Bidirectional MCP: anclav MCP & Host Tools Bridge

**1. `anclav mcp` (drive anclav from outside):** enable the host-side `anclav mcp` server in `Settings -> Integrations`, add it to any local MCP client (works with Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code, and Claude Desktop), or point your agent directly to **[anclav.sh/agent.md](https://anclav.sh/agent.md)** for 1-prompt install and setup:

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

**2. `computer-tools` MCP Bridge (call host tools from inside the VM):** live `rmcp v3` stdio MCP server plus transparent guest `PATH` shims across local microVMs, Remote KVM, and Direct VPS. Isolated agents can run allowlisted Xcode / `swift`, Blender, `cargo`, `node`, or `python3` inside a host OS sandbox (`seatbelt` on macOS / `bubblewrap` on Linux) on a project copy, gated by a compact UI confirmation (**Ask every time / For this session / Always**) that auto-resets if build scripts change, with OS alerts and a menu bar badge.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: Desktop app + Rust CLI, ~0.5 s Debian 13 microVMs, smoltcp fail-closed networking, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: Native KVM support (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP tools & `anclav browser` CLI**: Native RFB/X11 browser control over `view.sock` (`isTrusted: true`, zero WebDriver/CDP, per-profile opt-in, 1-click `Stop agent`)
- [x] **Remote Linux Servers + Thin Client**: Any `x86_64` or `arm64` Linux VPS via KVM microVMs (`--mode vm`) or Direct VPS (`--mode direct`, `1 VPS = 1 profile`, Terminal, Explorer, `.git/hooks` quarantine, Browser, Ports, Processes, Request Journal, and `anclav mcp`) without downloading a local VM image
- [x] **v0.3.9 — Computer Tools MCP Bridge & Direct VPS parity**: Live `computer-tools` MCP (`rmcp v3`) + `PATH` shims (Xcode/`swift`, Blender, `cargo`, `node`, `python3` in macOS Seatbelt / Linux bubblewrap sandbox with compact UI approval card), Direct VPS `x86_64`/`arm64` parity + 1-click browser install, redesigned UI & smooth live charts, and strictly opt-in anonymous telemetry (off by default)
- [x] **Windows Desktop & CLI (`x64` & `ARM64`)**: Native Windows installers (`.exe` / `.msi`) and CLI alongside macOS & Linux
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

anclav is open source under [AGPL-3.0-only](LICENSE). Commercial licensing for organizations with requirements outside AGPL-3.0 is available in [LICENSE-COMMERCIAL.md](LICENSE-COMMERCIAL.md) and at [anclav.sh/pricing](https://anclav.sh/enterprise/).
