<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: Private Linux-Workspaces für KI-Agenten (~0,5 s MicroVMs, Fail-Closed-Exits, eigener Browser, kein Host-Zugriff) mit Live-Desktop-Workspace-Vorschau" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Private Linux-microVMs für KI-Agenten.</strong><br />
  Starte Coding-Agenten oder einen isolierten Browser in ~0,5 s auf macOS &amp; Linux: Fail-closed-Netzwerk, eigener Browser, kein Host-Zugriff.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetrie: Opt-in (standardmäßig aus)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <b>Deutsch</b> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Download</a> · <a href="https://docs.anclav.sh/">Doku</a> · <a href="https://anclav.sh/privacy/">Privater Browser</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Vergleiche</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Website</a></strong>
</p>

## Funktionen

<table>
<tr>
<td width="50%" valign="middle">

### Ein Agent. Eine Maschine.

Jedes Profil startet seine eigene Debian-13-MicroVM in \~0,5 s. Betreibe mehrere parallel auf einem Gerät.

- **\~0,5 s Kaltstart.** Eigener Linux-Kernel pro Profil auf Apple Silicon oder Linux KVM.
- **\~79 MiB pro Profil.** Copy-on-Write-Disks und 16-KiB-Live-RAM-Rückgewinnung halten fünf VMs schlank.
- **Verschlüsselt und wiederherstellbar.** AES-256-Disks, Snapshots und Klone mit einem Klick.

[Mehr erfahren →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Animierte anclav-Demo: Profile filtern, Workspace öffnen und das System-Panel mit 4 Kernen, 4 GB RAM und AES-256-Festplattenverschlüsselung prüfen" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Eigenes Netzwerk pro VM. Keine Leaks.

WireGuard, SOCKS5, SSH, HTTP, Tor oder offline. Bei Verbindungsabbruch stoppt der Datenverkehr ohne Fallback.

- **Dedizierter Exit pro VM.** Unabhängige Route über WireGuard, SOCKS5, SSH, HTTP, Tor oder offline mit privatem DNS.
- **Striktes Fail-Closed.** Fällt ein Exit aus, wird der ausgehende Datenverkehr sofort gestoppt, ohne Fallback auf den Host.

[Mehr erfahren →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Animierte anclav-Netzwerk-Demo: Frankfurt-SOCKS5 per Quick-Proxy anwenden, Fail-Closed-Isolation mit 0 Leaks prüfen, Stopp bei Abbruch mit 0 B Host-Fallback und saubere Wiederherstellung" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Einmal anmelden. Direkt in der VM.

Ein integrierter Camoufox-Browser läuft im eigenen Netzwerk des Profils, sodass Abo-Logins ohne API-Rechnung funktionieren.

- **Abo-Login.** Claude, ChatGPT, Cursor und andere melden sich direkt über den Profil-Browser an.
- **Vault + 2FA-Autofill.** Passwörter und TOTP-Codes bleiben auf dem Host und werden mit einem Klick ausgefüllt.
- **Saubere Identität pro Profil.** Eigene Hardware-Identität, Schriftarten und Netzwerk-Exit für jedes Profil.

[Mehr erfahren →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Animierte Demo des isolierten anclav-Browsers mit Camoufox und Kopieren eines Live-2FA-TOTP-Codes aus dem reinen Host-Vault-Popover" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Behalte deinen Editor. Isoliere jeden Agenten.

Verbinde Orca, T3 Code, VS Code, Claude Desktop oder jeden beliebigen SSH-Client, während der Agent in seiner eigenen MicroVM läuft.

- **vsock-SSH, 0 offene Ports.** Automatisch in \~/.ssh/config eingetragen, ohne lauschende TCP-Sockets.
- **Bidirektionaler BLAKE3-Sync.** Code-Änderungen synchronisieren in Millisekunden, ohne direkte Host-Mounts.
- **Riskante Änderungen zurückgehalten.** .git/hooks, .mcp.json und Editor-Tasks warten auf deine Freigabe.

Funktioniert mit Orca · T3 Code · VS Code · Claude Desktop · herdr · jedem SSH-Client

[Mehr erfahren →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Animierte anclav-Control-Hub-Demo: Ein isoliertes Projekt über virtio-vsock in einem lokalen Editor öffnen" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Animierte anclav-Projekte-Demo: Synchronisiertes Repository aufklappen und zurückgehaltenen .git/hooks-Diff prüfen" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Rechenintensive Arbeit auf einen Server verlagern.

Betreibe Profile rund um die Uhr auf jedem Linux-VPS: volle MicroVMs mit KVM oder im Direct-Modus ohne KVM.

- **KVM-MicroVMs.** Dieselben isolierten Profile, nur direkt auf deinem Server.
- **Direct VPS.** Kein KVM? Ein VPS wird zu einem Profil mit Browser, Ports und Journal.
- **Thin Client.** Funktioniert ohne lokales VM-Image.

[Mehr erfahren →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Animierte anclav-Remote-Server-Demo mit eu-arm-01 KVM-MicroVMs und ch-vps-02 Direct VPS, Aufklappen eines KVM-Hosts und Ausführen eines Health-Checks" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Bidirektionales MCP: anclav steuern & Host-Tools ausführen.

Steuere `anclav` extern über deinen Agenten oder lass eine isolierte VM freigegebene Host-Toolchains sicher aufrufen.

- **`anclav mcp` (Host → VM).** Verbinde Claude Code, Codex oder Antigravity per lokalem stdio-MCP (7 Tools für lokal, KVM und Direct VPS) mit Opt-in-Steuerung für Camoufox samt `Stop agent` oder skripte dieselben Profile über die CLI.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → Host).** Führe freigegebene Tools wie Xcode / `swift`, Blender, `cargo`, `node` oder `python3` in einer macOS-Seatbelt- / Linux-bubblewrap-Sandbox auf einer Projektkopie aus – mit kompakter UI-Bestätigung (**Jedes Mal fragen / Für diese Sitzung / Immer**), die sich bei geänderten Build-Skripten automatisch zurücksetzt.

[Mehr erfahren →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Animierte anclav-Demo: Aktivieren von Allow AI agent control in den Browser-Einstellungen, Öffnen von Camoufox mit aktivem Agenten und Klick auf Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Animierte Bestätigungskarte der anclav computer-tools MCP Bridge für einen isolierten Host-Tool-Aufruf aus einer MicroVM mit Auswahl für Jedes Mal fragen, Für diese Sitzung und Immer" width="100%" /></picture></a>
</td>
</tr>
</table>

**Ebenfalls enthalten:**

- **[Drei integrierte Presets](https://anclav.sh/privacy/)**: Wechsle zwischen `AI Agent`, `Private Browser` und `Clean Linux` (keine KI-Tools, kein Browser, optionaler Offline-Modus).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: Übertrage Browser-Sitzungen und Cookies sauber zwischen Profilen, ohne Browser-Profile auf dem Host anzutasten.
- **[Verschlüsselte `.anclav`-Bundles](https://docs.anclav.sh/cli-reference/)**: Exportiere und stelle vollständige Profile als gestreamte Argon2id + XChaCha20-Poly1305-Archive wieder her.
- **[Isolations-Probe & Einsatzbereitschaft (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` prüft 27 Offline-Isolationsfakten im Gastsystem, `anclav probe <id> --reputation` überprüft Exit-IP, Land und IP-Reputation über den Exit des Profils, und `anclav ready <id>` führt einen End-to-End-Bereitschaftstest aus.
- **[Ed25519-signierter Auto-Updater](https://anclav.sh/download/)**: Integrierte verifizierte Updates für macOS `.app` und Linux `.AppImage`, während laufende VMs weiterlaufen.
- **[Bidirektionales MCP (`anclav mcp` & `computer-tools`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Agent-Setup-Leitfaden (`/agent.md`)](https://anclav.sh/agent.md)**: 7 Host-stdio-Tools (`anclav mcp`, kein Zugriff auf Secrets, keine Lösch-Tools, Opt-in-Browsersteuerung mit `Stop agent`), Live-`computer-tools` MCP Bridge (`rmcp v3`, OS-Sandbox, Freigaberegeln pro Tool) plus ein maschinenlesbares 1-Prompt-Playbook für Installation und Verifizierung.
- **[Opt-in-Telemetrie & kein Root](https://anclav.sh/privacy-policy/)**: strikt Opt-in (standardmäßig aus) mit Live-JSON-Vorschau vor der Aktivierung, null IP/PII/Code/Pfade/Keys, respektiert `DO_NOT_TRACK` und `ANCLAV_NO_TELEMETRY`, sowie manuelle Fehlerberichte nur per Klick mit Vorschau und Bearbeitung; kein Konto und kein `sudo` erforderlich.

---

## Funktioniert mit deinen Editoren & Agenten

7 IDEs mit 1-Klick-SSH-Ordneröffnung, 8 KI-Manager mit geführter SSH-Einrichtung, ein integrierter `CLI | Desktop`-Umschalter für Claude Code, Codex und OpenCode sowie 7 integrierte CLI-Harnesses (plus jeder beliebige SSH- oder CLI-Agent in Debian 13).

<p>
  <strong>1-Klick-SSH-IDEs:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>KI-Manager (geführtes SSH):</strong><br />
  <a href="https://orca.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/orca-dark.svg"><img src="../../.github/assets/icons/orca-light.svg" alt="Orca" width="16" valign="middle" /></picture> Orca</kbd></a> &nbsp;
  <a href="https://t3.codes"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/t3code-dark.svg"><img src="../../.github/assets/icons/t3code-light.svg" alt="T3 Code" width="16" valign="middle" /></picture> T3 Code</kbd></a> &nbsp;
  <a href="https://claude.ai/download"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Desktop" width="16" valign="middle" /> Claude Desktop</kbd></a> &nbsp;
  <a href="https://herdr.dev"><kbd><img src="../../.github/assets/icons/herdr.png" alt="herdr" width="16" valign="middle" /> herdr</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex" width="16" valign="middle" /></picture> Codex</kbd></a> &nbsp;
  <a href="https://cmux.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cmux-dark.svg"><img src="../../.github/assets/icons/cmux-light.svg" alt="cmux" width="16" valign="middle" /></picture> cmux</kbd></a> &nbsp;
  <a href="https://superset.sh"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/superset-dark.svg"><img src="../../.github/assets/icons/superset-light.svg" alt="Superset" width="16" valign="middle" /></picture> Superset</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
</p>

<p>
  <strong>7 integrierte CLI-Harnesses in der VM (plus <code>CLI | Desktop</code>-Umschalter für Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ jeder SSH- / CLI-Agent</kbd>
</p>

---

## Installation

Verfügbar für **macOS 15+ (Apple Silicon)** und **Linux (`x86_64` & `arm64` via KVM)**.

- **[Von anclav.sh/download herunterladen](https://anclav.sh/download/)** (`.dmg` für macOS, `.AppImage` / `.deb` / CLI-Tarball für Linux; integrierter Ed25519-signierter Auto-Updater für macOS `.app` und Linux `.AppImage` lässt laufende VMs aktiv) oder direkt über **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** beziehen:

```bash
# Universeller Einzeiler-Installer (macOS & Linux, Desktop-App + CLI, prüft SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Reiner CLI-Einzeiler-Installer (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew unter macOS (Homebrew 7+, Desktop-App + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew (nur CLI) unter macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** Die Releases sind derzeit unsigniert. Führe nach der Installation per `.dmg` oder Homebrew einmalig `xattr -dr com.apple.quarantine /Applications/anclav.app` aus (oder nutze den `curl`-Installer oben, der die Quarantäne automatisch entfernt).

```bash
# Schnellstart
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Bidirektionales MCP: `anclav mcp` & Host-Tools-Bridge

**1. `anclav mcp` (anclav von außen steuern):** Aktiviere den Host-seitigen `anclav mcp`-Server unter `Settings -> Integrations`, füge ihn einem lokalen MCP-Client hinzu (funktioniert mit Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code und Claude Desktop) oder verweise deinen Agenten direkt auf **[anclav.sh/agent.md](https://anclav.sh/agent.md)** für Installation und Einrichtung mit einem Prompt:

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

Stellt 7 Host-Tools (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) ausschließlich über Host-stdio bereit: keine Löschaktionen, kein Zugriff auf Vault-Secrets oder rohe Cookies sowie Opt-in-Browsersteuerung pro Profil mit sofortigem `Stop agent`-Notausschalter.

**2. `computer-tools` MCP Bridge (Host-Tools aus der VM aufrufen):** Live-`rmcp v3`-stdio-MCP-Server plus transparente Gast-`PATH`-Shims für lokale MicroVMs, Remote KVM und Direct VPS. Isolierte Agenten können freigegebene Host-Toolchains (Xcode / `swift`, Blender, `cargo`, `node`, `python3`) in einer Host-OS-Sandbox (`seatbelt` unter macOS / `bubblewrap` unter Linux) auf einer Projektkopie ausführen – abgesichert durch kompakte UI-Bestätigung (**Jedes Mal fragen / Für diese Sitzung / Immer**), automatischen Reset bei Änderungen an Build-Skripten, OS-Benachrichtigungen und Menüleisten-Badge.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: Desktop-App + Rust-CLI, ~0,5 s Debian-13-MicroVMs, smoltcp-Fail-Closed-Netzwerk, Camoufox + Vault, BLAKE3-Sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: Native KVM-Unterstützung (`.AppImage`, `.deb`, CLI-Tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP-Tools & `anclav browser` CLI**: Native RFB/X11-Browsersteuerung über `view.sock` (`isTrusted: true`, kein WebDriver/CDP, Opt-in pro Profil, 1-Klick `Stop agent`)
- [x] **Remote-Linux-Server + Thin Client**: Jeder `x86_64`- oder `arm64`-Linux-VPS über KVM-MicroVMs (`--mode vm`) oder Direct VPS (`--mode direct`, `1 VPS = 1 Profil`, Terminal, Explorer, `.git/hooks`-Quarantäne, Browser, Ports, Prozesse, Request-Journal und `anclav mcp`) ohne Download eines lokalen VM-Images
- [x] **v0.3.9 — Computer Tools MCP Bridge & Direct-VPS-Parität**: Live-`computer-tools` MCP (`rmcp v3`) + `PATH`-Shims (Xcode/`swift`, Blender, `cargo`, `node`, `python3` in macOS-Seatbelt- / Linux-bubblewrap-Sandbox mit kompakter UI-Freigabekarte), Direct-VPS-Parität für `x86_64`/`arm64` + 1-Klick-Browser-Installation, neu gestaltete UI & flüssige Live-Diagramme sowie strikte Opt-in-Telemetrie (standardmäßig aus)
- [ ] **v0.4.0 — Windows Desktop & CLI** (Nächstes Release)
- [ ] **Hardware-Confidential-VMs (AMD SEV-SNP / Intel TDX)** (Geplant)
- [ ] **Remote-KVM-Port-Bridge für `127.0.0.1`** (funktioniert bereits lokal und auf Direct VPS) (Geplant)
- [ ] **Linux `.rpm`- / AUR-Pakete** (Geplant)

---

## Community & Links

- **Diskussionen:** Stelle Fragen und teile Setups in den [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues & Sicherheit:** Melde Fehler unter [Issues](https://github.com/anclav-dev/anclav/issues) oder melde Sicherheitslücken vertraulich über [SECURITY.md](../../SECURITY.md).
- **Dokumentation:** Vollständige Architektur, Bedrohungsmodell und CLI-Anleitungen unter [docs.anclav.sh](https://docs.anclav.sh/).
- **Vergleiche:** Ehrliche Abwägungen gegenüber Docker, OrbStack, Cloud-Sandboxes und Browser-Tools unter [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** Russischsprachiger Kanal unter [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-Mail:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Lizenz

anclav ist Open Source unter [AGPL-3.0-only](../../LICENSE). Eine kommerzielle Lizenzierung für Organisationen mit Anforderungen außerhalb der AGPL-3.0 ist in [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) und unter [anclav.sh/pricing](https://anclav.sh/pricing/) verfügbar.
