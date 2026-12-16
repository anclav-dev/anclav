<h1 align="center">
  <a href="https://anclav.sh"><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/logo-dark.svg"><img src="../../.github/assets/logo-light.svg" alt="anclav" width="52" valign="middle" /></picture></a>&nbsp; anclav
</h1>

<p align="center">
  <a href="https://github.com/anclav-dev/anclav"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=%E2%98%85&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-dd6300?style=flat" alt="License: AGPL-3.0-only" /></a>
  <img src="https://img.shields.io/badge/macOS%20%26%20Linux-Apple%20Silicon%20%C2%B7%20x86__64%20%26%20arm64-222226?style=flat" alt="macOS &amp; Linux (Apple Silicon · x86_64 &amp; arm64)" />
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
</p>

<p align="center">
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>Español</b></sub>
</p>

<h2 align="center">MicroVMs Linux privadas para agentes de IA.</h2>

<p align="center">
  Open source. Ejecuta agentes de código o un navegador aislado dentro de microVMs Debian 13 en ~0.5 s en macOS y Linux: red fail-closed por perfil, claves del host solo en RAM y cero acceso a tu máquina anfitriona.
</p>

<h3 align="center"><a href="https://anclav.sh/es/download/"><ins>Descargar anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/es/privacy/"><ins>Navegador privado</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/es/"><ins>Documentación →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
    <img src="../../.github/assets/hero-banner.png" alt="anclav: entornos Linux privados para agentes de IA (microVMs en ~0.5 s, salidas fail-closed, navegador propio, cero acceso al host) con vista previa del escritorio" width="960" />
  </picture>
</p>

## Características

<table>
<tr>
<td width="50%" valign="middle">

### MicroVMs Debian 13 en ~0.5 s

Cada perfil arranca su propio kernel Linux 6.12 desde imágenes Debian 13 `arm64`/`x86_64` firmadas con Ed25519 ([anclav-dev/anclav-images](https://github.com/anclav-dev/anclav-images)) en Apple Hypervisor.framework (Apple Silicon) o Linux KVM nativo (`x86_64` y `arm64`) con deltas copy-on-write de ~79 MiB, 0.03% de CPU en reposo y recuperación de RAM en vivo de 16 KiB.

[Arquitectura](https://docs.anclav.sh/es/architecture/) · [Comparativas →](https://anclav.sh/es/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Demo animada de anclav filtrando perfiles, abriendo un espacio de trabajo e inspeccionando el panel System con 4 núcleos, 4 GB RAM y cifrado de disco AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Red fail-closed por perfil

Cada VM tiene su propia pila de red smoltcp en espacio de usuario: WireGuard, SOCKS5, SSH, HTTP, cadenas Tor o totalmente offline (`--exit none`), con **Quick proxy** para pegar o elegir proxies guardados al instante. LAN privada e IPv6 bloqueados; si el túnel cae, el tráfico se detiene en fail-closed con `0 leaks` y `0 B` vía host.

[Redes](https://docs.anclav.sh/es/network-exits/) · [Modelo de seguridad →](https://docs.anclav.sh/es/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animada de red en anclav aplicando Frankfurt SOCKS5 con Quick proxy, verificando aislamiento fail-closed con 0 leaks, deteniéndose con 0 B por el host al caer y restaurando" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Usa tu editor sobre vsock:22

Abre cualquier proyecto aislado en 1 clic desde tu editor o terminal local sobre virtio-vsock local sin puertos TCP abiertos.

[Editores y SSH →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Demo animada de anclav Control Hub abriendo un proyecto aislado en un editor local sobre virtio-vsock" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Claves solo en RAM y sincronización segura

Las claves API permanecen en el gestor de secretos del host (archivo de claves `0600` por defecto en `~/.config/anclav/keys` sin avisos de Keychain en macOS nuevos, o de forma opcional macOS Keychain, Linux Secret Service vía `secret-tool`, 1Password `anclav` o Bitwarden `anclav`) y entran solo en la RAM de la sesión invitada (0 B en disco). La sincronización bidireccional BLAKE3 retiene `.git/hooks` y `.mcp.json` para revisión manual.

[Bóvedas](https://docs.anclav.sh/es/secrets-and-proxy/) · [Registro TLS →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Demo animada de proyectos en anclav expandiendo un repositorio sincronizado y revisando un diff retenido de .git/hooks" width="100%" /></picture></a>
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

### Controla VMs y navegador vía MCP

7 herramientas MCP del host y la CLI `anclav browser` gestionan perfiles aislados, salidas, módulos y el control nativo RFB/X11 de Camoufox integrado sobre `view.sock` (`isTrusted: true`, cero WebDriver/CDP). Activación opcional por perfil con botón instantáneo `Stop agent`.

[Servidor MCP](https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp) · [Guía para agentes →](https://anclav.sh/agent.md)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demo animada de anclav activando Allow AI agent control en ajustes del navegador, abriendo Camoufox con Agent active y pulsando Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### host-build offline y CLI de anclav

Todo lo disponible en la app de escritorio funciona desde una única CLI en Rust. Para compilaciones nativas con Xcode, `host-build` ejecuta proyectos sincronizados en un sandbox macOS Seatbelt offline sobre `vsock:7003` tras tu aprobación.

[Referencia CLI](https://docs.anclav.sh/es/cli-reference/) · [Host Build →](https://docs.anclav.sh/es/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="Demo animada de Host Build Bridge en anclav copiando host-build cargo test y aprobando un proyecto sincronizado para ejecución offline en Seatbelt" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Servidores Linux remotos (KVM y Direct VPS)

Conecta cualquier VPS Linux `x86_64` o `arm64`: los servidores con `/dev/kvm` (`--mode vm`) ejecutan múltiples microVMs cifradas 24/7 en un mismo host, mientras que los VPS sin KVM funcionan en modo **Direct VPS** (`--mode direct`, `1 VPS = 1 perfil`) con `vault_proxy` en RAM del host (`0 B` en disco del VPS), Terminal, Archivos, cuarentena de `.git/hooks`, Navegador, Puertos, Procesos, Registro de solicitudes y `anclav mcp`. Compatible con modo **Thin Client** sin descargar una imagen local.

[Servidores remotos →](https://docs.anclav.sh/es/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Demo animada de servidores remotos en anclav mostrando eu-arm-01 con microVMs KVM y ch-vps-02 en modo Direct VPS, expandiendo un host KVM y comprobando su estado" width="100%" /></picture></a>
</td>
</tr>
</table>

**También incluido:**

- **[Tres perfiles predefinidos](https://anclav.sh/es/privacy/)**: alterna entre `AI Agent`, `Private Browser` y `Clean Linux` (sin herramientas de IA, sin navegador, modo offline opcional).
- **[Session Transfer v2](https://docs.anclav.sh/es/device-persona-and-browser/)**: mueve sesiones y cookies entre perfiles sin tocar los navegadores del host.
- **[Paquetes cifrados `.anclav`](https://docs.anclav.sh/es/cli-reference/)**: exportación y restauración en flujo con Argon2id + XChaCha20-Poly1305.
- **[Verificación de aislamiento y estado (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/es/security-model/)**: `anclav probe` inspecciona 27 hechos offline de aislamiento dentro del invitado, `anclav probe <id> --reputation` comprueba la IP de salida, país y reputación de IP por la salida del perfil, y `anclav ready <id>` ejecuta una comprobación de preparación de extremo a extremo.
- **[Actualizador automático firmado con Ed25519](https://anclav.sh/es/download/)**: actualizaciones verificadas integradas para macOS `.app` y Linux `.AppImage` mientras las VMs activas siguen ejecutándose.
- **[Puente MCP en host (`anclav mcp`)](https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** y **[Guía para agentes (`/agent.md`)](https://anclav.sh/agent.md)**: 7 herramientas stdio en el host (sin acceso a secretos, sin borrado, control de navegador opcional con `Stop agent`) más una guía legible por máquina para instalar y verificar en 1 prompt.
- **[Cero telemetría y sin root](https://anclav.sh/es/privacy-policy/)**: ni la app ni la CLI envían telemetría, no requieren cuenta ni `sudo`.

---

## Funciona con tus editores y agentes

7 IDEs con apertura SSH en 1 clic, 8 gestores de IA con configuración guiada por SSH, un selector integrado `CLI | Desktop` para Claude Code, Codex y OpenCode, y 7 arneses CLI integrados (más cualquier agente SSH / CLI en Debian 13).

<p>
  <strong>IDEs con SSH en 1 clic:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Gestores de IA (SSH guiado):</strong><br />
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
  <strong>7 arneses CLI integrados dentro de la VM (con selector <code>CLI | Desktop</code> para Claude Code, Codex y OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ cualquier agente SSH / CLI</kbd>
</p>

---

## Instalación

Disponible para **macOS 15+ (Apple Silicon)** y **Linux (`x86_64` y `arm64` sobre KVM)**.

- **[Descargar desde anclav.sh/es/download](https://anclav.sh/es/download/)** (`.dmg` para macOS, `.AppImage` / `.deb` / tarball CLI para Linux; el actualizador automático firmado con Ed25519 en macOS `.app` y Linux `.AppImage` mantiene las VMs en ejecución) o directamente en **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Instalador universal en una línea (macOS y Linux, app de escritorio + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Instalador en una línea solo CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew en macOS (Homebrew 7+, app de escritorio + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# Solo CLI con Homebrew en macOS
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

### O deja que tu agente configure anclav vía MCP

Activa el servidor local `anclav mcp` en `Settings -> Integrations` o añádelo a cualquier cliente MCP local, o pasa **[anclav.sh/agent.md](https://anclav.sh/agent.md)** directamente a tu agente para instalar y configurar en 1 prompt:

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

Expone 7 herramientas de host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) solo por host stdio: sin acciones de borrado, cero acceso a secretos de Vault o cookies crudas, y control opcional del navegador por perfil con botón instantáneo `Stop agent`.

---

## Hoja de ruta

- [x] **macOS 15+ (Apple Silicon)**: app de escritorio + CLI en Rust, microVMs Debian 13 en ~0.5 s, red fail-closed smoltcp, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop y CLI (`x86_64` y `arm64`)**: soporte nativo KVM (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 herramientas MCP y CLI `anclav browser`**: control nativo RFB/X11 del navegador sobre `view.sock` (`isTrusted: true`, cero WebDriver/CDP, activación por perfil, `Stop agent` en 1 clic)
- [x] **Servidores Linux remotos + Thin Client**: cualquier VPS Linux `x86_64` o `arm64` con microVMs KVM (`--mode vm`) o Direct VPS (`--mode direct`, `1 VPS = 1 perfil`, `vault_proxy` en RAM del host, `0 B` en disco VPS, Terminal, Archivos, cuarentena de `.git/hooks`, Navegador, Puertos, Procesos, Registro de solicitudes y `anclav mcp`) sin descargar imagen local
- [ ] **App de escritorio y CLI para Windows** (Planeado)
- [ ] **VMs confidenciales por hardware (AMD SEV-SNP / Intel TDX)** (Planeado)
- [ ] **Puente de puertos `127.0.0.1` en KVM remoto** (ya funciona en local y en Direct VPS) (Planeado)
- [ ] **Paquetes Linux `.rpm` / AUR** (Planeado)

---

## Comunidad y enlaces

- **Debates:** comparte configuraciones y dudas en [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues y seguridad:** reporta errores en [Issues](https://github.com/anclav-dev/anclav/issues) o vulnerabilidades de forma privada vía [SECURITY.md](../../SECURITY.md).
- **Documentación:** arquitectura, modelo de amenazas y referencia CLI en [docs.anclav.sh/es](https://docs.anclav.sh/es/).
- **Comparativas:** análisis honesto frente a Docker, OrbStack, sandboxes en la nube y navegadores en [anclav.sh/es/comparisons](https://anclav.sh/es/comparisons/).
- **Telegram (RU):** canal en ruso en [t.me/anclav_sh](https://t.me/anclav_sh).
- **Correo:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licencia

anclav es software libre bajo [AGPL-3.0-only](../../LICENSE). Hay licencia comercial disponible para organizaciones fuera de AGPL-3.0 en [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) y [anclav.sh/es/pricing](https://anclav.sh/es/pricing/).
