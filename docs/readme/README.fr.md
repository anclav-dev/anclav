<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav : espaces de travail Linux privés pour agents IA (microVMs en ~0,5 s, sorties fail-closed, navigateur dédié, aucun accès hôte) avec aperçu en direct du bureau" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVMs Linux privées pour agents IA.</strong><br />
  Lancez des agents de code ou un navigateur isolé en ~0,5 s sur macOS &amp; Linux : réseau fail-closed, navigateur dédié, zéro accès à l'hôte.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Télémétrie : opt-in (désactivée par défaut)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <b>Français</b> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Télécharger</a> · <a href="https://docs.anclav.sh/">Docs</a> · <a href="https://anclav.sh/privacy/">Navigateur privé</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Comparatifs</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Site web</a></strong>
</p>

## Fonctionnalités

<table>
<tr>
<td width="50%" valign="middle">

### Un agent. Une machine.

Chaque profil démarre sa propre microVM Debian 13 en \~0,5 s. Faites-en tourner plusieurs côte à côte sur un seul appareil.

- **Démarrage à froid en \~0,5 s.** Noyau Linux distinct par profil sur Apple Silicon ou Linux KVM.
- **\~79 Mio par profil.** Les disques copy-on-write et la récupération de RAM à chaud par pages de 16 Kio gardent cinq VMs légères.
- **Chiffré et restaurable.** Disques AES-256, instantanés et clones en un clic.

[En savoir plus →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Démo animée anclav : filtrage des profils, ouverture d'un espace de travail et inspection du tiroir Système avec 4 cœurs, 4 Go de RAM et chiffrement disque AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Réseau dédié par VM. Zéro fuite.

WireGuard, SOCKS5, SSH, HTTP, Tor ou hors ligne. Toute coupure interrompt le trafic sans repli.

- **Sortie dédiée par VM.** Route indépendante WireGuard, SOCKS5, SSH, HTTP, Tor ou hors ligne avec DNS privé.
- **Fail-closed strict.** Si une sortie tombe, le trafic sortant s'arrête net, sans aucun basculement sur l'hôte.

[En savoir plus →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Démo animée du réseau anclav appliquant un proxy SOCKS5 Francfort via Quick proxy, vérifiant l'isolation fail-closed sans fuite, coupant le trafic en cas de perte avec 0 o de repli hôte puis rétablissant proprement la connexion" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Connectez-vous une fois. Dans la VM.

Un navigateur Camoufox intégré s'exécute sur le propre réseau du profil : vos abonnements fonctionnent sans facture API.

- **Connexion par abonnement.** Claude, ChatGPT, Cursor et d'autres s'authentifient via le navigateur du profil.
- **Coffre + remplissage 2FA.** Les mots de passe et codes TOTP restent sur l'hôte et se remplissent en un clic.
- **Identité propre par profil.** Identité matérielle, polices et sortie réseau distinctes pour chaque profil.

[En savoir plus →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Démo animée du navigateur isolé anclav exécutant Camoufox et copiant un code TOTP 2FA en direct depuis le panneau Vault réservé à l'hôte" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Gardez votre éditeur. Isolez chaque agent.

Connectez Orca, T3 Code, VS Code, Claude Desktop ou n'importe quel client SSH pendant que l'agent tourne dans sa propre microVM.

- **SSH sur vsock, 0 port ouvert.** Configuré automatiquement dans \~/.ssh/config sans aucun socket TCP en écoute.
- **Synchronisation bidirectionnelle BLAKE3.** Vos modifications de code se synchronisent en quelques millisecondes, sans montage direct de l'hôte.
- **Modifications risquées mises en attente.** .git/hooks, .mcp.json et les tâches d'éditeur attendent votre validation.

Compatible avec Orca · T3 Code · VS Code · Claude Desktop · herdr · tout client SSH

[En savoir plus →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Démo animée du Control Hub anclav ouvrant un projet isolé dans un éditeur local via virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Démo animée Projets anclav dépliant un dépôt synchronisé et inspectant un diff .git/hooks mis en attente" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Déplacez les tâches lourdes sur un serveur.

Exécutez vos profils 24 h/24 sur n'importe quel VPS Linux : microVMs complètes avec KVM, ou mode Direct sans KVM.

- **MicroVMs KVM.** Les mêmes profils isolés, simplement hébergés sur votre serveur.
- **Direct VPS.** Pas de KVM ? Un VPS devient un profil avec navigateur, ports et journal.
- **Client léger.** Fonctionne sans image VM locale.

[En savoir plus →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Démo animée des serveurs distants anclav affichant les microVMs KVM eu-arm-01 et le Direct VPS ch-vps-02, dépliant un hôte KVM et lançant un bilan de santé" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP bidirectionnel : pilotez anclav et appelez vos outils hôte.

Pilotez `anclav` de l'extérieur via votre agent, ou laissez une VM isolée invoquer en toute sécurité des chaînes d'outils hôte autorisées.

- **`anclav mcp` (hôte → VM).** Connectez Claude Code, Codex ou Antigravity en MCP stdio local (7 outils pour local, KVM et Direct VPS) avec contrôle opt-in du navigateur Camoufox et `Stop agent`, ou scriptez les mêmes profils en CLI.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → hôte).** Exécutez les outils autorisés Xcode / `swift`, Blender, `cargo`, `node` ou `python3` dans un bac à sable macOS Seatbelt / Linux bubblewrap sur une copie du projet, avec confirmation compacte dans l'interface (**Demander à chaque fois / Pour cette session / Toujours**) qui se réinitialise automatiquement si les scripts de build changent.

[En savoir plus →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Démo animée anclav activant Allow AI agent control dans les réglages du navigateur, ouvrant Camoufox avec l'agent actif et cliquant sur Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Démo animée de la carte d'approbation computer-tools MCP Bridge dans anclav validant un appel d'outil hôte en bac à sable depuis une microVM avec les choix Ask every time, For this session et Always" width="100%" /></picture></a>
</td>
</tr>
</table>

**Également inclus :**

- **[Trois préréglages intégrés](https://anclav.sh/privacy/)** : basculez entre `AI Agent`, `Private Browser` et `Clean Linux` (aucun outil IA, aucun navigateur, mode hors ligne en option).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)** : transférez proprement les sessions navigateur et cookies entre profils sans toucher aux profils navigateur de l'hôte.
- **[Archives `.anclav` chiffrées](https://docs.anclav.sh/cli-reference/)** : exportez et restaurez des profils complets sous forme d'archives en flux Argon2id + XChaCha20-Poly1305.
- **[Sonde d'isolation et vérification (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)** : `anclav probe` inspecte 27 faits d'isolation hors ligne dans l'invité, `anclav probe <id> --reputation` vérifie l'IP de sortie, le pays et la réputation IP via la sortie du profil, et `anclav ready <id>` lance une vérification complète de disponibilité.
- **[Mise à jour automatique signée Ed25519](https://anclav.sh/download/)** : mises à jour vérifiées intégrées pour macOS `.app` et Linux `.AppImage` sans interrompre les VMs en cours d'exécution.
- **[MCP bidirectionnel (`anclav mcp` et `computer-tools`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** et **[Guide de configuration agent (`/agent.md`)](https://anclav.sh/agent.md)** : 7 outils stdio côté hôte (`anclav mcp`, aucun accès aux secrets, aucun outil de suppression, contrôle navigateur opt-in avec `Stop agent`), pont `computer-tools` MCP en direct (`rmcp v3`, bac à sable OS, règles d'approbation par outil) plus un guide lisible par machine pour installer et vérifier en un seul prompt.
- **[Télémétrie opt-in et zéro root](https://anclav.sh/privacy-policy/)** : strictement opt-in (désactivée par défaut) avec aperçu JSON en direct avant activation, zéro IP/PII/code/chemins/clés, respecte `DO_NOT_TRACK` et `ANCLAV_NO_TELEMETRY`, et rapports d'erreur manuels au clic avec aperçu et édition ; aucun compte ni `sudo` requis.

---

## Compatible avec vos éditeurs et agents

7 IDE avec ouverture de dossier SSH en 1 clic, 8 gestionnaires d'agents IA avec configuration SSH guidée, un sélecteur intégré `CLI | Desktop` pour Claude Code, Codex et OpenCode, et 7 harnesses CLI intégrés (plus tout agent SSH / CLI sous Debian 13).

<p>
  <strong>IDE SSH en 1 clic :</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Gestionnaires IA (SSH guidé) :</strong><br />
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
  <strong>7 harnesses CLI intégrés dans la VM (plus le sélecteur <code>CLI | Desktop</code> pour Claude Code, Codex &amp; OpenCode) :</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ tout agent SSH / CLI</kbd>
</p>

---

## Installation

Disponible sur **macOS 15+ (Apple Silicon)** et **Linux (`x86_64` & `arm64` via KVM)**.

- **[Télécharger depuis anclav.sh/download](https://anclav.sh/download/)** (`.dmg` pour macOS, `.AppImage` / `.deb` / archive CLI pour Linux ; la mise à jour automatique signée Ed25519 pour macOS `.app` et Linux `.AppImage` laisse tourner les VMs actives) ou récupérez directement les binaires sur **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** :

```bash
# Installateur universel en une ligne (macOS & Linux, application bureau + CLI, vérifie SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Installateur CLI seul en une ligne (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew sur macOS (Homebrew 7+, application bureau + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew CLI seul sur macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS :** les versions actuelles ne sont pas signées. Après une installation via `.dmg` ou Homebrew, exécutez une fois `xattr -dr com.apple.quarantine /Applications/anclav.app` (ou utilisez l'installeur `curl` ci-dessus, qui retire la quarantaine automatiquement).

```bash
# Démarrage rapide
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP bidirectionnel : `anclav mcp` et pont d'outils hôte

**1. `anclav mcp` (piloter anclav depuis l'extérieur) :** activez le serveur hôte `anclav mcp` dans `Settings -> Integrations`, ajoutez-le à n'importe quel client MCP local (compatible avec Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code et Claude Desktop) ou pointez directement votre agent vers **[anclav.sh/agent.md](https://anclav.sh/agent.md)** pour une installation et une configuration en un seul prompt :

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

Expose 7 outils hôte (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) uniquement via stdio côté hôte : aucune action de suppression, zéro accès aux secrets du Vault ni aux cookies bruts, et contrôle du navigateur opt-in par profil avec un coupe-circuit instantané `Stop agent`.

**2. `computer-tools` MCP Bridge (appeler des outils hôte depuis la VM) :** serveur MCP stdio `rmcp v3` en direct plus shims `PATH` transparents côté invité pour microVMs locales, Remote KVM et Direct VPS. Les agents isolés peuvent exécuter Xcode / `swift`, Blender, `cargo`, `node` ou `python3` autorisés dans un bac à sable OS hôte (`seatbelt` sur macOS / `bubblewrap` sur Linux) sur une copie du projet, avec confirmation compacte dans l'interface (**Demander à chaque fois / Pour cette session / Toujours**) réinitialisée automatiquement si les scripts de build changent, alertes système et badge dans la barre de menus.

---

## Feuille de route

- [x] **macOS 15+ (Apple Silicon)** : application bureau + CLI Rust, microVMs Debian 13 en ~0,5 s, réseau fail-closed smoltcp, Camoufox + Vault, synchronisation BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux bureau et CLI (`x86_64` & `arm64`)** : prise en charge native de KVM (`.AppImage`, `.deb`, archive CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 outils MCP et CLI `anclav browser`** : contrôle natif du navigateur RFB/X11 via `view.sock` (`isTrusted: true`, zéro WebDriver/CDP, opt-in par profil, `Stop agent` en 1 clic)
- [x] **Serveurs Linux distants + client léger** : tout VPS Linux `x86_64` ou `arm64` via microVMs KVM (`--mode vm`) ou Direct VPS (`--mode direct`, `1 VPS = 1 profil`, Terminal, Explorateur, quarantaine `.git/hooks`, Navigateur, Ports, Processus, Journal des requêtes et `anclav mcp`) sans télécharger d'image VM locale
- [x] **v0.3.9 — Computer Tools MCP Bridge et parité Direct VPS** : MCP `computer-tools` en direct (`rmcp v3`) + shims `PATH` (Xcode/`swift`, Blender, `cargo`, `node`, `python3` en bac à sable macOS Seatbelt / Linux bubblewrap avec carte d'approbation compacte), parité Direct VPS `x86_64`/`arm64` + installation du navigateur en 1 clic, interface repensée avec graphiques temps réel fluides, et télémétrie anonyme strictement opt-in (désactivée par défaut)
- [ ] **v0.4.0 — Windows bureau et CLI** (Prochaine version)
- [ ] **VMs confidentielles matérielles (AMD SEV-SNP / Intel TDX)** (Prévu)
- [ ] **Pont de ports `127.0.0.1` pour KVM distant** (fonctionne déjà en local et sur Direct VPS) (Prévu)
- [ ] **Paquets Linux `.rpm` / AUR** (Prévu)

---

## Communauté et liens

- **Discussions :** posez vos questions et partagez vos configurations dans [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Tickets et sécurité :** signalez les bugs dans [Issues](https://github.com/anclav-dev/anclav/issues) ou divulguez une vulnérabilité de façon privée via [SECURITY.md](../../SECURITY.md).
- **Documentation :** architecture complète, modèle de menace et guides CLI sur [docs.anclav.sh](https://docs.anclav.sh/).
- **Comparatifs :** compromis transparents face à Docker, OrbStack, les sandboxes cloud et les outils navigateur sur [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU) :** canal russophone sur [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-mail :** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licence

anclav est distribué en open source sous licence [AGPL-3.0-only](../../LICENSE). Une licence commerciale pour les organisations ayant des besoins hors AGPL-3.0 est disponible dans [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) et sur [anclav.sh/pricing](https://anclav.sh/pricing/).
