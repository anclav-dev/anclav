<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: private Linux-werkruimtes voor AI-agents (~0,5 s microVM's, fail-closed exits, eigen browser, geen toegang tot de host) met live desktopvoorbeeld" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Privé Linux-microVM's voor AI-agents.</strong><br />
  Draai coding-agents of een geïsoleerde browser in ~0,5 s op macOS &amp; Linux: fail-closed netwerk, eigen browser, nul toegang tot de host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetrie: opt-in (standaard uit)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <b>Nederlands</b> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Downloaden</a> · <a href="https://docs.anclav.sh/">Docs</a> · <a href="https://anclav.sh/privacy/">Privébrowser</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Vergelijkingen</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Website</a></strong>
</p>

## Functies

<table>
<tr>
<td width="50%" valign="middle">

### Eén agent. Eén machine.

Elk profiel start zijn eigen Debian 13 microVM in \~0,5 s. Draai er meerdere naast elkaar op één apparaat.

- **\~0,5 s koude start.** Aparte Linux-kernel per profiel op Apple Silicon of Linux KVM.
- **\~79 MiB per profiel.** Copy-on-write-schijven en 16 KiB live RAM-terugwinning houden vijf VM's licht.
- **Versleuteld en herstelbaar.** AES-256-schijven, snapshots en klonen met één klik.

[Meer informatie →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Geanimeerde anclav-demo waarin profielen worden gefilterd, een werkruimte wordt geopend en het System-paneel met 4 cores, 4 GB RAM en AES-256-schijfversleuteling wordt bekeken" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Eigen netwerk per VM. Nul lekken.

WireGuard, SOCKS5, SSH, HTTP, Tor of offline. Bij wegvallen stopt al het verkeer zonder fallback.

- **Toegewijde exit per VM.** Onafhankelijke WireGuard-, SOCKS5-, SSH-, HTTP-, Tor- of offlineroute met privé-DNS.
- **Strikt fail-closed.** Valt een exit weg, dan stopt het uitgaande verkeer direct met nul fallback naar de host.

[Meer informatie →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Geanimeerde anclav Network-demo die Frankfurt SOCKS5 toepast via Quick proxy, fail-closed isolatie zonder lekken verifieert, verkeer blokkeert bij uitval met 0 B host-fallback en netjes herstelt" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Log één keer in. Binnen de VM.

Een ingebouwde Camoufox-browser draait op het eigen netwerk van het profiel, zodat abonnement-logins werken zonder API-rekening.

- **Abonnement-login.** Claude, ChatGPT, Cursor en andere diensten loggen in via de profielbrowser.
- **Vault + 2FA-autofill.** Wachtwoorden en TOTP-codes blijven op de host en worden met één klik ingevuld.
- **Schone identiteit per profiel.** Aparte hardware-identiteit, lettertypen en exit voor elk profiel.

[Meer informatie →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Geanimeerde demo van de geïsoleerde anclav-browser met Camoufox waarbij een live 2FA TOTP-code wordt gekopieerd uit de host-only Vault-popover" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Behoud je editor. Isoleer elke agent.

Verbind Orca, T3 Code, VS Code, Claude Desktop of elke andere SSH-client terwijl de agent in zijn eigen microVM draait.

- **vsock-SSH, 0 open poorten.** Automatisch ingesteld in \~/.ssh/config zonder luisterende TCP-sockets.
- **Tweerichtings-BLAKE3-sync.** Codewijzigingen synchroniseren binnen milliseconden, zonder directe host-mounts.
- **Risicovolle wijzigingen tegengehouden.** .git/hooks, .mcp.json en editor-tasks wachten op jouw beoordeling.

Werkt met Orca · T3 Code · VS Code · Claude Desktop · herdr · elke SSH-client

[Meer informatie →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Geanimeerde anclav Control Hub-demo die een geïsoleerd project via virtio-vsock opent in een lokale editor" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Geanimeerde anclav Projects-demo die een gesynchroniseerde repository uitklapt en een tegengehouden .git/hooks-diff beoordeelt" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Verplaats zwaar werk naar een server.

Draai profielen 24/7 op elke Linux-VPS: volledige microVM's met KVM, of de Direct-modus zonder KVM.

- **KVM-microVM's.** Dezelfde geïsoleerde profielen, maar dan op je eigen server.
- **Direct VPS.** Geen KVM? Eén VPS wordt één profiel met browser, poorten en journal.
- **Thin client.** Werkt zonder lokaal VM-image.

[Meer informatie →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Geanimeerde anclav Remote Servers-demo met eu-arm-01 KVM-microVM's en ch-vps-02 Direct VPS, waarbij een KVM-host wordt uitgeklapt en een health check wordt gedraaid" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Tweerichtings-MCP: bestuur anclav of gebruik hosttools.

Verbind Claude Code, Codex of Antigravity via lokale MCP, script dezelfde profielen vanuit de CLI en geef agents in een VM veilig toegang tot geselecteerde tools op je computer.

- **`anclav mcp` (host → VM).** 7 hosttools voor lokale microVM's, Remote KVM en Direct VPS plus opt-in Camoufox-besturing met `Stop agent`.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Draai toegestane Xcode / `swift`, Blender, `cargo`, `node`, `python3` op je computer vanuit een geïsoleerde VM — in de OS-sandbox van de host (`seatbelt`/`bubblewrap`) op een projectkopie.
- **Compacte goedkeuringskaart.** Kies **Elke keer vragen**, **Voor deze sessie** of **Altijd**, met automatische reset zodra buildscripts veranderen.

[Meer informatie →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Geanimeerde anclav-demo waarin Allow AI agent control wordt ingeschakeld in de browserinstellingen, Camoufox wordt geopend met actieve agent en op Stop agent wordt geklikt" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Geanimeerde demo van anclav Computer Tools MCP Bridge met compacte goedkeuringskaart om hosttools in een OS-sandbox op een projectkopie te draaien" width="100%" /></picture></a>
</td>
</tr>
</table>

**Ook inbegrepen:**

- **[Drie ingebouwde presets](https://anclav.sh/privacy/)**: schakel tussen `AI Agent`, `Private Browser` en `Clean Linux` (geen AI-tools, geen browser, optionele offlinemodus).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: verplaats browsersessies en cookies netjes tussen profielen zonder de browserprofielen op de host aan te raken.
- **[Versleutelde `.anclav`-bundels](https://docs.anclav.sh/cli-reference/)**: exporteer en herstel volledige profielen als gestreamde Argon2id + XChaCha20-Poly1305-archieven.
- **[Isolatieprobe & gereedheidscontrole (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` controleert 27 offline isolatiefeiten in de guest, `anclav probe <id> --reputation` controleert exit-IP, land en IP-reputatie via de exit van het profiel, en `anclav ready <id>` voert een end-to-end gereedheidscontrole uit.
- **[Ed25519-ondertekende auto-updater](https://anclav.sh/download/)**: ingebouwde geverifieerde updates voor macOS `.app` en Linux `.AppImage` terwijl actieve VM's blijven draaien.
- **[Tweerichtings-MCP (`anclav mcp` & `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Agent-installatiegids (`/agent.md`)](https://anclav.sh/agent.md)**: 7 host-stdio-tools (geen toegang tot secrets, geen verwijdertools, opt-in browserbesturing met `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) om toegestane hosttools in de OS-sandbox (`seatbelt`/`bubblewrap`) met compacte UI-goedkeuring te draaien, plus een machineleesbaar 1-prompt installatie- en verificatieplaybook.
- **[Opt-in telemetrie & geen root](https://anclav.sh/privacy-policy/)**: strikt opt-in anonieme telemetrie (standaard uit) met live JSON-voorbeeld voordat je het inschakelt, nul IP/PII/code/paden/sleutels, respecteert `DO_NOT_TRACK` en `ANCLAV_NO_TELEMETRY`, en handmatige foutmeldingen uitsluitend na klikken met voorbeeld en bewerking; geen account en geen `sudo` nodig.

---

## Werkt met je editors & agents

7 IDE's met 1-klik SSH-mapopening, 8 AI-managers met begeleide SSH-configuratie, een ingebouwde `CLI | Desktop`-schakelaar voor Claude Code, Codex en OpenCode, en 7 ingebouwde CLI-harnesses (plus elke SSH- / CLI-agent in Debian 13).

<p>
  <strong>1-klik SSH-IDE's:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI-managers (begeleide SSH):</strong><br />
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
  <strong>7 ingebouwde CLI-harnesses in de VM (plus <code>CLI | Desktop</code>-schakelaar voor Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ elke SSH- / CLI-agent</kbd>
</p>

---

## Installatie

Beschikbaar voor **macOS 15+ (Apple Silicon)** en **Linux (`x86_64` & `arm64` via KVM)**.

- **[Download via anclav.sh/download](https://anclav.sh/download/)** (`.dmg` voor macOS, `.AppImage` / `.deb` / CLI-tarball voor Linux; ingebouwde Ed25519-ondertekende auto-updater voor macOS `.app` en Linux `.AppImage` houdt draaiende VM's actief) of haal bestanden rechtstreeks op via **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Universeel installatiescript op één regel (macOS & Linux, desktop-app + CLI, verifieert SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Alleen CLI installatiescript op één regel (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew op macOS (Homebrew 7+, desktop-app + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew alleen CLI op macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** releases zijn momenteel niet ondertekend. Voer na installatie via `.dmg` of Homebrew eenmalig `xattr -dr com.apple.quarantine /Applications/anclav.app` uit (of gebruik de `curl`-installer hierboven, die quarantaine automatisch verwijdert).

```bash
# Snelstart
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Tweerichtings-MCP: `anclav mcp` & `computer-tools` MCP Bridge

#### 1. Bestuur anclav vanaf de host (`anclav mcp`)

Schakel de host-side `anclav mcp`-server in via `Settings -> Integrations`, voeg deze toe aan elke lokale MCP-client, of wijs je agent rechtstreeks naar **[anclav.sh/agent.md](https://anclav.sh/agent.md)** voor installatie en configuratie met één prompt:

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

Biedt 7 host-tools (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) uitsluitend via host-stdio en werkt met Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code en Claude Desktop: geen verwijderacties, nul toegang tot Vault-secrets of ruwe cookies, en opt-in browserbesturing per profiel met een directe `Stop agent`-noodstop.

#### 2. Draai hosttools vanuit de VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) biedt transparante `PATH`-shims in de guest voor lokale microVM's, Remote KVM en Direct VPS, zodat agents binnen een VM toegestane tools zoals Xcode / `swift`, Blender, `cargo`, `node` en `python3` op je computer kunnen uitvoeren. Elke run draait in de OS-sandbox van de host (`seatbelt`/`bubblewrap`) op een kopie van het project, toont een compacte goedkeuringskaart (**Elke keer vragen** / **Voor deze sessie** / **Altijd**) met automatische reset na wijzigingen in buildscripts, en geeft OS-meldingen plus een menubalkbadge.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: desktop-app + Rust-CLI, ~0,5 s Debian 13 microVM's, smoltcp fail-closed netwerk, Camoufox + Vault, BLAKE3-sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: native KVM-ondersteuning (`.AppImage`, `.deb`, CLI-tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP-tools & `anclav browser` CLI**: native RFB/X11-browserbesturing over `view.sock` (`isTrusted: true`, geen WebDriver/CDP, opt-in per profiel, 1-klik `Stop agent`)
- [x] **Remote Linux-servers + Thin Client**: elke `x86_64` of `arm64` Linux-VPS via KVM-microVM's (`--mode vm`) of Direct VPS (`--mode direct`, `1 VPS = 1 profiel`, Terminal, Verkenner, `.git/hooks`-quarantaine, Browser, Poorten, Processen, Request Journal en `anclav mcp`) zonder een lokaal VM-image te downloaden
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, Direct VPS-pariteit & vernieuwde UI**: `computer-tools` MCP Bridge (`rmcp v3` + `PATH`-shims in OS-sandbox met compacte UI-goedkeuring), Direct VPS `x86_64`/`arm64`-pariteit + 1-klik browserinstallatie, herontworpen UI & vloeiende grafieken, en strikt opt-in anonieme telemetrie (standaard uit)
- [ ] **`v0.4.0` — Windows desktop & CLI** (Volgende release)
- [ ] **Hardware confidential VM's (AMD SEV-SNP / Intel TDX)** (Gepland)
- [ ] **Remote KVM `127.0.0.1` poortbridge** (werkt al lokaal en op Direct VPS) (Gepland)
- [ ] **Linux `.rpm` / AUR-pakketten** (Gepland)

---

## Community & links

- **Discussies:** stel vragen en deel opstellingen in [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues & beveiliging:** meld bugs in [Issues](https://github.com/anclav-dev/anclav/issues) of rapporteer kwetsbaarheden vertrouwelijk via [SECURITY.md](../../SECURITY.md).
- **Documentatie:** volledige architectuur, dreigingsmodel en CLI-handleidingen op [docs.anclav.sh](https://docs.anclav.sh/).
- **Vergelijkingen:** eerlijke afwegingen ten opzichte van Docker, OrbStack, cloud-sandboxes en browsertools op [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** Russischtalig kanaal op [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-mail:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licentie

anclav is open source onder [AGPL-3.0-only](../../LICENSE). Commerciële licenties voor organisaties met vereisten buiten AGPL-3.0 zijn beschikbaar in [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) en op [anclav.sh/pricing](https://anclav.sh/pricing/).
