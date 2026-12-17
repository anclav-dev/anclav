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
  Avvia agenti di coding o un browser isolato in ~0,5 s su macOS e Linux: rete fail-closed, browser dedicato, zero accesso all'host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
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

### Un agente. Una macchina.

Ogni profilo avvia la propria microVM Debian 13 in \~0,5 s. Eseguine diverse in parallelo su un solo dispositivo.

- **Avvio a freddo in \~0,5 s.** Kernel Linux separato per profilo su Apple Silicon o Linux KVM.
- **\~79 MiB per profilo.** Dischi copy-on-write e recupero RAM a caldo da 16 KiB mantengono leggere cinque VM.
- **Cifrato e ripristinabile.** Dischi AES-256, snapshot e cloni in un clic.

[Scopri di più →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Demo animata di anclav che filtra i profili, apre un workspace e mostra il pannello System con 4 core, 4 GB di RAM e cifratura disco AES-256" width="100%" /></picture></a>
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
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animata di anclav Network che applica SOCKS5 Francoforte tramite Quick proxy, verifica l'isolamento fail-closed con 0 leak, blocca il traffico alla caduta con 0 B di fallback sull'host e ripristina in modo pulito" width="100%" /></picture></a>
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
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demo animata del browser isolato di anclav con Camoufox e copia di un codice TOTP 2FA in tempo reale dal popover Vault presente solo sull'host" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Tieni il tuo editor. Isola ogni agente.

Collega Orca, T3 Code, VS Code, Claude Desktop o qualsiasi client SSH mentre l'agente gira nella propria microVM.

- **SSH su vsock, 0 porte aperte.** Configurato automaticamente in \~/.ssh/config senza alcun socket TCP in ascolto.
- **Sync bidirezionale BLAKE3.** Le modifiche al codice si sincronizzano in millisecondi, senza mount diretti dell'host.
- **Modifiche rischiose trattenute.** .git/hooks, .mcp.json e task dell'editor attendono la tua revisione.

Funziona con Orca · T3 Code · VS Code · Claude Desktop · herdr · qualsiasi client SSH

[Scopri di più →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Demo animata del Control Hub di anclav che apre un progetto isolato in un editor locale tramite virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Demo animata della vista Projects di anclav che espande un repository sincronizzato ed esamina un diff .git/hooks trattenuto" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Sposta il lavoro pesante su un server.

Esegui i profili 24/7 su qualsiasi VPS Linux: microVM complete con KVM oppure modalità Direct senza KVM.

- **MicroVM KVM.** Gli stessi profili isolati, semplicemente in esecuzione sul tuo server.
- **Direct VPS.** Niente KVM? Un VPS diventa un profilo con browser, porte e journal.
- **Thin client.** Funziona senza scaricare un'immagine locale.

[Scopri di più →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Demo animata di anclav Remote Servers che mostra le microVM KVM eu-arm-01 e il Direct VPS ch-vps-02, espande un host KVM ed esegue un controllo di stato" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Lascia che il tuo agente controlli anclav.

Collega Claude Code, Codex o Antigravity tramite MCP locale, oppure automatizza gli stessi profili da CLI.

[Scopri di più →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demo animata di anclav che abilita Allow AI agent control nelle impostazioni Browser, apre Camoufox con l'agente attivo e clicca su Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="Demo animata di anclav Host Build Bridge che copia host-build cargo test e approva un progetto sincronizzato per l'esecuzione offline con Seatbelt" width="100%" /></picture></a>
</td>
</tr>
</table>

**Incluso anche:**

- **[Tre preset integrati](https://anclav.sh/privacy/)**: passa tra `AI Agent`, `Private Browser` e `Clean Linux` (zero strumenti IA, zero browser, modalità offline opzionale).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: sposta sessioni browser e cookie in modo pulito tra profili senza toccare i profili browser dell'host.
- **[Bundle `.anclav` cifrati](https://docs.anclav.sh/cli-reference/)**: esporta e ripristina profili completi come archivi in streaming Argon2id + XChaCha20-Poly1305.
- **[Verifica di isolamento e prontezza (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` controlla 27 indicatori offline di isolamento nel guest, `anclav probe <id> --reputation` verifica IP di uscita, paese e reputazione IP tramite l'uscita del profilo, e `anclav ready <id>` esegue un controllo end-to-end di prontezza.
- **[Aggiornamento automatico firmato Ed25519](https://anclav.sh/download/)**: aggiornamenti verificati integrati per macOS `.app` e Linux `.AppImage` mentre le VM attive continuano a girare.
- **[Bridge MCP sull'host (`anclav mcp`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** e **[Guida di configurazione per agenti (`/agent.md`)](https://anclav.sh/agent.md)**: 7 strumenti stdio lato host (nessun accesso ai segreti, nessuno strumento di eliminazione, controllo browser opt-in con `Stop agent`) più un playbook machine-readable per installazione e verifica in un solo prompt.
- **[Zero telemetria e zero root](https://anclav.sh/privacy-policy/)**: l'app desktop e la CLI inviano zero byte di telemetria, non richiedono alcun account e girano senza `sudo`.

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

Disponibile per **macOS 15+ (Apple Silicon)** e **Linux (`x86_64` & `arm64` tramite KVM)**.

- **[Scarica da anclav.sh/download](https://anclav.sh/download/)** (`.dmg` per macOS, `.AppImage` / `.deb` / tarball CLI per Linux; l'auto-updater integrato firmato Ed25519 per macOS `.app` e Linux `.AppImage` mantiene attive le VM in esecuzione) oppure scarica gli asset direttamente da **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Installer universale su una riga (macOS & Linux, app desktop + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Installer solo CLI su una riga (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew su macOS (Homebrew 7+, app desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# Homebrew solo CLI su macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

```bash
# Avvio rapido
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Oppure lascia che il tuo agente configuri anclav tramite MCP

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

Espone 7 strumenti host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) esclusivamente su stdio lato host: nessuna azione di eliminazione, zero accesso ai segreti del Vault o ai cookie grezzi e controllo del browser opt-in per profilo con interruttore istantaneo `Stop agent`.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: app desktop + CLI Rust, microVM Debian 13 in ~0,5 s, rete fail-closed smoltcp, Camoufox + Vault, sync BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop e CLI (`x86_64` & `arm64`)**: supporto nativo KVM (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 strumenti MCP e CLI `anclav browser`**: controllo browser nativo RFB/X11 su `view.sock` (`isTrusted: true`, zero WebDriver/CDP, opt-in per profilo, `Stop agent` in 1 clic)
- [x] **Server Linux remoti + Thin Client**: qualsiasi VPS Linux `x86_64` o `arm64` tramite microVM KVM (`--mode vm`) o Direct VPS (`--mode direct`, `1 VPS = 1 profilo`, Terminale, File, quarantena `.git/hooks`, Browser, Porte, Processi, Request Journal e `anclav mcp`) senza scaricare un'immagine VM locale
- [ ] **Windows desktop e CLI** (Pianificato)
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

anclav è open source sotto licenza [AGPL-3.0-only](../../LICENSE). La licenza commerciale per organizzazioni con requisiti esterni alla AGPL-3.0 è disponibile in [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) e su [anclav.sh/pricing](https://anclav.sh/pricing/).
