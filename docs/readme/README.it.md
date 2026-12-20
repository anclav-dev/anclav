<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: workspace Linux privati per agenti IA (microVM in ~0,5 s, uscite fail-closed, browser dedicato, zero accesso all'host) con anteprima desktop in tempo reale" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVM Linux private per agenti IA.</strong><br />
  Avvia agenti di coding o un browser isolato in ~0,5 s su macOS, Linux e Windows: rete fail-closed, browser dedicato, zero accesso all'host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetria: opt-in (disattivata di default)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <b>Italiano</b> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Download</a> · <a href="https://docs.anclav.sh/">Docs</a> · <a href="https://anclav.sh/privacy/">Browser privato</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Confronti</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Sito web</a></strong>
</p>

## Funzionalità

<table>
<tr>
<td width="50%" valign="middle">

### Una VM Linux isolata per profilo.

Ogni profilo avvia la propria microVM Debian 13 in \~0,5 s. Eseguine diverse in parallelo su un solo dispositivo.

- **Avvio a freddo in \~0,5 s.** Kernel Linux separato per profilo su macOS, Linux o Windows.
- **\~79 MiB per profilo.** Dischi copy-on-write e recupero RAM a caldo da 16 KiB mantengono leggere cinque VM.
- **Cifrato e ripristinabile.** Dischi AES-256, snapshot e cloni in un clic.

[Scopri di più →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Panoramica di anclav con cinque profili microVM Linux isolati, grafici CPU e RAM in tempo reale, filtri per cartelle e uscite di rete separate per profilo" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Rete dedicata per VM. Zero leak.

WireGuard, SOCKS5, SSH, HTTP, Tor oppure offline. In caso di disconnessione il traffico si blocca senza fallback.

- **Uscita dedicata per VM.** Rotta indipendente WireGuard, SOCKS5, SSH, HTTP, Tor o offline con DNS privato.
- **Fail-closed rigoroso.** Se un'uscita cade, il traffico in uscita si arresta con zero fallback sull'host.

[Scopri di più →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animata di anclav Network che applica SOCKS5 Francoforte, blocca il Paese di uscita, esegue la verifica qualità IP su 6 API e mette in pausa fail-closed in caso di deriva" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Accedi una volta. Dentro la VM.

Un browser Camoufox integrato gira sulla rete dedicata del profilo, così gli accessi con abbonamento funzionano senza costi API.

- **Accesso con abbonamento.** Claude, ChatGPT, Cursor e altri effettuano il login tramite il browser del profilo.
- **Vault + compilazione automatica 2FA.** Password e codici TOTP restano sull'host e si inseriscono in un clic.
- **Identità pulita per profilo.** Identità hardware, font e uscita di rete separati per ogni profilo.

[Scopri di più →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demo animata del browser Camoufox di anclav che accede a Claude OAuth tramite l'uscita del profilo e completa il login di Claude Code nel terminale della VM" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Sposta il lavoro pesante su un server.

Esegui i profili 24/7 su qualsiasi VPS Linux: microVM complete con KVM oppure modalità Direct senza KVM.

- **MicroVM KVM.** Più profili isolati in esecuzione su un unico server Linux, gestiti dalla stessa finestra.
- **Direct VPS.** Niente KVM? Un VPS Debian/Ubuntu diventa un profilo completo con browser, porte e journal.
- **Thin client.** Funziona senza alcuna immagine VM locale.

[Scopri di più →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Confronto server remoti di anclav: server Remote KVM che ospita quattro profili microVM isolati accanto a un nodo Direct VPS in esecuzione come un profilo completo" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Host Tools Bridge e anclav MCP.

Consenti a una VM isolata di richiamare in sicurezza le toolchain host in allowlist, oppure controlla `anclav` dall'esterno con il tuo agente.

- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Esegue Xcode / `swift`, Blender, `cargo`, `node` o `python3` in allowlist dentro una sandbox macOS Seatbelt / Linux bubblewrap su una copia del progetto, con conferma UI compatta (**Chiedi ogni volta / Per questa sessione / Sempre**) che si resetta automaticamente se cambiano gli script di build.
- **`anclav mcp` (host → VM).** Collega Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code o Claude Desktop via MCP stdio locale (7 strumenti su locale, KVM e Direct VPS) con controllo opt-in di Camoufox e `Stop agent`, oppure gestisci gli stessi profili da CLI.

[Scopri di più →](https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Demo animata della scheda di approvazione anclav computer-tools MCP Bridge che revisiona una chiamata in sandbox a uno strumento host da una microVM con opzioni Ask every time, For this session e Always" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demo animata di anclav che abilita Allow AI agent control nelle impostazioni Browser, apre Camoufox con l'agente attivo e clicca su Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Perché non Docker?

I container condividono un solo kernel Linux, ricadono sulla rete dell'host e montano direttamente le cartelle locali. `anclav` avvia una microVM Linux isolata per ogni profilo.

- **Kernel proprio e uscita fail-closed.** Kernel Linux separato (`libkrun` / KVM) e rotta dedicata WireGuard, SOCKS5, HTTP, SSH o Tor con 0 B di leak DNS.
- **Browser OAuth integrato.** Camoufox gira dietro l'uscita del profilo — senza browser dell'host né configurazioni VNC fragili.
- **Sync BLAKE3 + quarantena hook.** Velocità nativa `ext4`; `.git/hooks` e `.mcp.json` attendono la tua revisione con 0 accesso a `~/.ssh`.

[Confronto completo →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://anclav.sh/comparisons/"><picture><source srcset="../../.github/assets/features/why-not-docker.webp" type="image/webp"><img src="../../.github/assets/features/why-not-docker.png" alt="Confronto architetturale tra container Docker che condividono un singolo kernel e la rete dell'host rispetto ad anclav che avvia microVM Linux isolate con uscite per profilo e confine VM" width="100%" /></picture></a>
</td>
</tr>
</table>

**Incluso anche:**

- **[Tre preset integrati](https://anclav.sh/privacy/)**: passa tra `AI Agent`, `Private Browser` e `Clean Linux` (zero strumenti IA, zero browser, modalità offline opzionale).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: sposta sessioni browser e cookie in modo pulito tra profili senza toccare i profili browser dell'host.
- **[Bundle `.anclav` cifrati](https://docs.anclav.sh/cli-reference/)**: esporta e ripristina profili completi come archivi in streaming Argon2id + XChaCha20-Poly1305.
- **[Verifica di isolamento e prontezza (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` controlla 27 indicatori offline di isolamento nel guest, `anclav probe <id> --reputation` verifica IP di uscita, paese e reputazione IP tramite l'uscita del profilo, e `anclav ready <id>` esegue un controllo end-to-end di prontezza.
- **[Aggiornamento automatico firmato Ed25519](https://anclav.sh/download/)**: aggiornamenti verificati integrati per macOS, Linux e Windows mentre le VM attive continuano a girare.
- **[MCP bidirezionale (`anclav mcp` & `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** e **[Guida di configurazione per agenti (`/agent.md`)](https://anclav.sh/agent.md)**: 7 strumenti stdio lato host (nessun accesso ai segreti, nessuno strumento di eliminazione, controllo browser opt-in con `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) per eseguire strumenti host in allowlist nella sandbox OS (`seatbelt`/`bubblewrap`) con scheda di approvazione compatta, più un playbook machine-readable per installazione e verifica in un solo prompt.
- **[Telemetria opt-in e zero root](https://anclav.sh/privacy-policy/)**: telemetria anonima rigorosamente opt-in (disattivata di default) con anteprima JSON in tempo reale prima dell'attivazione, zero IP/PII/codice/percorsi/chiavi, rispetto di `DO_NOT_TRACK` e `ANCLAV_NO_TELEMETRY`, segnalazioni di errore solo su clic manuale con anteprima e modifica; nessun account e nessun `sudo` richiesti.

---

## Funziona con i tuoi editor e agenti

7 IDE con apertura cartella SSH in 1 clic, 8 manager IA con configurazione SSH guidata, uno switcher integrato `CLI | Desktop` per Claude Code, Codex e OpenCode, e 7 harness CLI integrati (più qualsiasi agente SSH / CLI su Debian 13).

<p>
  <strong>IDE SSH in 1 clic:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Manager IA (SSH guidato):</strong><br />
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
  <strong>7 harness CLI integrati nella VM (più lo switcher <code>CLI | Desktop</code> per Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ qualsiasi agente SSH / CLI</kbd>
</p>

---

## Installazione

Disponibile per **macOS 15+ (Apple Silicon)**, **Linux (`x86_64` & `arm64` tramite KVM)** e **Windows (`x64` & `ARM64`)**.

- **[Scarica da anclav.sh/download](https://anclav.sh/download/)** (`.dmg` per macOS, `.AppImage` / `.deb` / tarball CLI per Linux, `.exe` / `.msi` per Windows; l'auto-updater integrato firmato Ed25519 mantiene attive le VM in esecuzione) oppure scarica gli asset direttamente da **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Installer universale su una riga (macOS & Linux, app desktop + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Installer solo CLI su una riga (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew su macOS (Homebrew 7+, app desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew solo CLI su macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** le release attuali non sono firmate. Dopo l'installazione tramite `.dmg` o Homebrew, esegui una volta `xattr -dr com.apple.quarantine /Applications/anclav.app` (oppure usa lo script `curl` sopra, che rimuove la quarantena automaticamente).

```bash
# Avvio rapido
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP bidirezionale: `anclav mcp` e `computer-tools` MCP Bridge

#### 1. Controlla anclav dall'host (`anclav mcp`)

Abilita il server `anclav mcp` lato host in `Settings -> Integrations`, aggiungilo a qualsiasi client MCP locale oppure indirizza il tuo agente direttamente a **[anclav.sh/agent.md](https://anclav.sh/agent.md)** per l'installazione e la configurazione in un solo prompt:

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

Espone 7 strumenti host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) esclusivamente su stdio lato host e funziona con Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code e Claude Desktop: nessuna azione di eliminazione, zero accesso ai segreti del Vault o ai cookie grezzi e controllo del browser opt-in per profilo con interruttore istantaneo `Stop agent`.

#### 2. Esegui strumenti host dalla VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) aggiunge shim trasparenti nel `PATH` del guest per microVM locali, KVM remoto e Direct VPS, così gli agenti nella VM possono eseguire strumenti in allowlist come Xcode / `swift`, Blender, `cargo`, `node` e `python3` sul tuo computer. Ogni esecuzione gira nella sandbox del sistema operativo host (`seatbelt`/`bubblewrap`) su una copia del progetto, mostra una scheda compatta di approvazione (**Chiedi ogni volta** / **Per questa sessione** / **Sempre**) con reset automatico alla modifica degli script di build, e invia notifiche di sistema con badge nella barra dei menu.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: app desktop + CLI Rust, microVM Debian 13 in ~0,5 s, rete fail-closed smoltcp, Camoufox + Vault, sync BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop e CLI (`x86_64` & `arm64`)**: supporto nativo KVM (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 strumenti MCP e CLI `anclav browser`**: controllo browser nativo RFB/X11 su `view.sock` (`isTrusted: true`, zero WebDriver/CDP, opt-in per profilo, `Stop agent` in 1 clic)
- [x] **Server Linux remoti + Thin Client**: qualsiasi VPS Linux `x86_64` o `arm64` tramite microVM KVM (`--mode vm`) o Direct VPS (`--mode direct`, `1 VPS = 1 profilo`, Terminale, Esplora file, quarantena `.git/hooks`, Browser, Porte, Processi, Request Journal e `anclav mcp`) senza scaricare un'immagine VM locale
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, Direct VPS parity e nuova UI**: `computer-tools` MCP Bridge (`rmcp v3` + shim `PATH` in sandbox OS con approvazione UI compatta), parità Direct VPS `x86_64`/`arm64` + installazione browser in 1 clic, UI ridisegnata con grafici fluidi e telemetria anonima rigorosamente opt-in (disattivata di default)
- [x] **Windows Desktop e CLI (`x64` & `ARM64`)**: installer nativi per Windows (`.exe` / `.msi`) e CLI accanto a macOS e Linux
- [ ] **VM hardware riservate (AMD SEV-SNP / Intel TDX)** (Pianificato)
- [ ] **Bridge porte `127.0.0.1` per KVM remoto** (funziona già in locale e su Direct VPS) (Pianificato)
- [ ] **Pacchetti Linux `.rpm` / AUR** (Pianificato)

---

## Community e link

- **Discussioni:** fai domande e condividi configurazioni su [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issue e sicurezza:** segnala bug su [Issues](https://github.com/anclav-dev/anclav/issues) o comunica vulnerabilità in privato tramite [SECURITY.md](../../SECURITY.md).
- **Documentazione:** architettura completa, modello di minaccia e guide CLI su [docs.anclav.sh](https://docs.anclav.sh/).
- **Confronti:** analisi trasparente dei compromessi rispetto a Docker, OrbStack, sandbox cloud e strumenti browser su [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** canale in lingua russa su [t.me/anclav_sh](https://t.me/anclav_sh).
- **Email:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licenza

anclav è open source sotto licenza [AGPL-3.0-only](../../LICENSE). La licenza commerciale per organizzazioni con requisiti esterni alla AGPL-3.0 è disponibile in [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) e su [anclav.sh/pricing](https://anclav.sh/enterprise/).
