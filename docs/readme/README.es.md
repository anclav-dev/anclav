<h1 align="center">
  <a href="https://anclav.sh"><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/logo-dark.svg"><img src="../../.github/assets/logo-light.svg" alt="anclav" width="52" valign="middle" /></picture></a>&nbsp; anclav
</h1>

<p align="center">
  <a href="https://github.com/anclav-dev/anclav"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=%E2%98%85&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-dd6300?style=flat" alt="License: AGPL-3.0" /></a>
  <img src="https://img.shields.io/badge/macOS%2015%2B%20Apple%20Silicon%20%C2%B7%20Linux%20soon-222226?style=flat" alt="macOS 15+ Apple Silicon · Linux soon" />
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
</p>

<p align="center">
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>Español</b></sub>
</p>

<h2 align="center">MicroVMs Linux privadas para agentes de IA en Mac.</h2>

<p align="center">
  Open source. Ejecuta Claude Code, Codex, Cursor, OpenCode o un navegador aislado dentro de microVMs Debian 13 en ~0.5 s: red fail-closed por perfil, claves solo en RAM y cero acceso a tu Mac anfitrión.
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>Descargar anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>Navegador privado</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>Documentación →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-profile.webp" type="image/webp">
    <img src="../../.github/assets/hero-profile.png" alt="Perfil (Control Hub) de anclav en claude-api mostrando salida fail-closed WireGuard DE, estado de aislamiento, proyectos sincronizados, puente Host build y módulos conectados" width="960" />
  </picture>
</p>

## Características

<table>
<tr>
<td width="50%" valign="middle">

### MicroVMs Debian 13 en ~0.5 s

Cada perfil arranca su propio kernel Linux 6.12 en Apple Hypervisor.framework con deltas APFS copy-on-write de ~79 MiB, 0.03% de CPU en reposo y recuperación de RAM en vivo de 16 KiB en Apple Silicon M1 a M4.

[Arquitectura](https://docs.anclav.sh/es/architecture/) · [Comparativas →](https://anclav.sh/es/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Demo animada de anclav filtrando Agents, abriendo claude-api e inspeccionando el panel System con 4 núcleos, 4 GB RAM y cifrado de disco AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Red fail-closed por perfil

Cada VM tiene su propia pila de red smoltcp en espacio de usuario: WireGuard, SOCKS5, HTTP, cadenas Tor o totalmente offline (`--exit none`). LAN privada e IPv6 bloqueados; si el túnel cae, el tráfico se detiene con 0 B vía host.

[Redes](https://docs.anclav.sh/es/network-exits/) · [Modelo de seguridad →](https://docs.anclav.sh/es/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animada de red en anclav verificando el bloqueo de salida WireGuard DE, deteniéndose en fail-closed con 0 B por el host al caer el túnel y restaurando" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Usa tu editor sobre vsock:22

Abre cualquier proyecto aislado en 1 clic desde Cursor, Zed, VS Code, Windsurf o Antigravity, y conecta gestores como Claude Desktop, Codex, OpenCode, T3 Code y cmux sobre virtio-vsock local sin puertos TCP abiertos.

[Editores y SSH →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Demo animada de anclav Control Hub abriendo el selector con Cursor, Zed, VS Code, Windsurf, Antigravity, Claude Desktop, OpenCode, Codex, T3 Code, Orca, herdr y cmux" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Claves solo en RAM y sincronización segura

Las claves API permanecen en Keychain, 1Password o Bitwarden y entran solo en la RAM de la sesión invitada (0 B en disco). La sincronización bidireccional BLAKE3 retiene `.git/hooks` y `.mcp.json` para revisión manual.

[Bóvedas](https://docs.anclav.sh/es/secrets-and-proxy/) · [Registro TLS →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Demo animada de proyectos en anclav expandiendo web-console y abriendo el diff BLAKE3 de .git/hooks/post-checkout retenido" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Navegador aislado e identidad de dispositivo

Completa inicios de sesión OAuth o navega de forma privada dentro de Camoufox integrado en la misma salida de red del perfil, con identidad de hardware por VM (`MIDR_EL1`, ISO de fuentes) y Vault + TOTP local en XChaCha20.

[Navegador privado](https://anclav.sh/es/privacy/) · [Docs →](https://docs.anclav.sh/es/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/es/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demo animada del navegador aislado Camoufox en anclav copiando un código 2FA TOTP en vivo desde el Vault local" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### host-build offline y CLI de anclav

Todo lo disponible en la app de escritorio funciona desde una única CLI en Rust. Para compilaciones nativas con Xcode, `host-build` ejecuta proyectos sincronizados en un sandbox macOS Seatbelt offline sobre `vsock:7003` tras tu aprobación.

[Referencia CLI](https://docs.anclav.sh/es/cli-reference/) · [Host Build →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="Demo animada de Host Build Bridge en anclav copiando host-build cargo test y aprobando web-console para compilación offline en Seatbelt" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Servidores KVM remotos 24/7 (Beta)

Mueve perfiles a tus propios servidores Linux KVM (kernel >= 6.15) con almacenamiento cifrado AES-256 y arranque automático 24/7 con systemd desde la misma app y CLI.

[Servidores remotos →](https://docs.anclav.sh/es/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Demo animada de Remote KVM Servers en anclav expandiendo ch-arm-02 con Linux 6.15.2-arm64 y gocryptfs y comprobando su estado" width="100%" /></picture></a>
</td>
</tr>
</table>

**También incluido:**

- **[Tres perfiles predefinidos](https://anclav.sh/es/privacy/)**: alterna entre `AI Agent`, `Private Browser` y `Clean Linux` (sin herramientas de IA, sin navegador, modo offline opcional).
- **[Session Transfer v2](https://docs.anclav.sh/es/device-persona-and-browser/)**: mueve sesiones y cookies entre perfiles sin tocar los navegadores del host.
- **[Paquetes cifrados `.anclav`](https://docs.anclav.sh/es/cli-reference/)**: exportación y restauración en flujo con Argon2id + XChaCha20-Poly1305.
- **[Verificación (`anclav probe`)](https://docs.anclav.sh/es/security-model/)**: 20 comprobaciones automáticas de salida fijada, DNS, IPv6, bloqueo LAN y cero fugas.
- **[Puente MCP en host (`anclav mcp`)](https://docs.anclav.sh/es/ssh-and-workspaces/)** y **[Guía para agentes (`/agent.md`)](https://anclav.sh/agent.md)**: servidor stdio en el host (sin acceso a secretos ni borrado) más una guía legible por máquina para instalar y verificar `anclav` en 1 prompt desde Codex, Antigravity, Cursor o Claude.
- **[Cero telemetría y sin root](https://anclav.sh/es/privacy-policy/)**: ni la app ni la CLI envían telemetría, no requieren cuenta ni `sudo`.

---

## Funciona con tus editores y agentes

7 IDEs con apertura SSH en 1 clic, 8 gestores de IA con configuración guiada por SSH y cualquier agente CLI en Debian 13.

<p>
  <strong>IDEs con SSH en 1 clic:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Gestores de IA (SSH guiado):</strong><br />
  <a href="https://claude.ai/download"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Desktop" width="16" valign="middle" /> Claude Desktop</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex" width="16" valign="middle" /></picture> Codex</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <a href="https://t3.codes"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/t3code-dark.svg"><img src="../../.github/assets/icons/t3code-light.svg" alt="T3 Code" width="16" valign="middle" /></picture> T3 Code</kbd></a> &nbsp;
  <a href="https://orca.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/orca-dark.svg"><img src="../../.github/assets/icons/orca-light.svg" alt="Orca" width="16" valign="middle" /></picture> Orca</kbd></a> &nbsp;
  <a href="https://herdr.dev"><kbd><img src="../../.github/assets/icons/herdr.png" alt="herdr" width="16" valign="middle" /> herdr</kbd></a> &nbsp;
  <a href="https://cmux.dev"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cmux-dark.svg"><img src="../../.github/assets/icons/cmux-light.svg" alt="cmux" width="16" valign="middle" /></picture> cmux</kbd></a> &nbsp;
  <a href="https://superset.sh"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/superset-dark.svg"><img src="../../.github/assets/icons/superset-light.svg" alt="Superset" width="16" valign="middle" /></picture> Superset</kbd></a> &nbsp;
</p>

<p>
  <strong>Agentes CLI dentro de la VM:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ cualquier agente SSH / CLI</kbd>
</p>

---

## Instalación

macOS 15+ (Apple Silicon) hoy · Linux x86_64 y arm64 (`.deb`, `.rpm`, `AUR`, `AppImage` sobre KVM) próximamente.

- **[Descargar desde anclav.sh/es/download](https://anclav.sh/es/download/)** o instalar con Homebrew:

```bash
# Instalador en una línea (app de escritorio + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew (Homebrew 7+, app de escritorio + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# Solo CLI (sin app de escritorio)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# Actualizar más adelante vía Homebrew
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### O deja que tu agente configure anclav vía MCP

Conecta el servidor local `anclav mcp` en 1 clic para Cursor o Claude Desktop (`Settings -> Integrations & Labs`), o añádelo a cualquier cliente MCP y pídele al agente los perfiles, salidas y módulos que necesitas:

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

Expone 6 herramientas no destructivas de host (`profiles`, `network`, `modules`, `folders`, `servers`, `system`) solo por host stdio: sin acciones de borrado y sin acceso a secretos de Vault ni cookies.

---

## Hoja de ruta

- [x] **macOS 15+ (Apple Silicon)**: app de escritorio + CLI en Rust, microVMs Debian 13 en ~0.5 s, red fail-closed smoltcp, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Servidores Linux KVM remotos (Beta)**: perfiles 24/7 en Linux KVM >= 6.15 con discos cifrados
- [ ] **Linux Desktop y CLI (Siguiente)**: soporte nativo KVM en `x86_64` y `arm64` en `.deb`, `.rpm`, `AUR` y `AppImage`

---

## Comunidad y enlaces

- **Debates:** comparte configuraciones y dudas en [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues y seguridad:** reporta errores en [Issues](https://github.com/anclav-dev/anclav/issues) o vulnerabilidades de forma privada vía [SECURITY.md](../../SECURITY.md).
- **Documentación:** arquitectura, modelo de amenazas y referencia CLI en [docs.anclav.sh/es](https://docs.anclav.sh/es/).
- **Comparativas:** análisis honesto frente a Docker, OrbStack, sandboxes en la nube y navegadores en [anclav.sh/es/comparisons](https://anclav.sh/es/comparisons/).

---

## Licencia

anclav es software libre bajo [AGPL-3.0-only](../../LICENSE). Hay licencia comercial disponible para organizaciones fuera de AGPL-3.0 en [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) y [anclav.sh/es/pricing](https://anclav.sh/es/pricing/).
