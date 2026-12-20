<p align="center">
  <a href="https://anclav.sh/es/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: entornos Linux privados para agentes de IA (microVMs en ~0.5 s, salidas fail-closed, navegador propio, cero acceso al host) con vista previa del escritorio" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVMs Linux privadas para agentes de IA.</strong><br />
  Ejecuta agentes de código o un navegador aislado en ~0.5 s en macOS, Linux y Windows: red fail-closed, navegador propio, cero acceso al host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/es/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetría: opcional (desactivada por defecto)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>Español</b> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/es/download/">Descargar</a> · <a href="https://docs.anclav.sh/es/">Documentación</a> · <a href="https://anclav.sh/es/privacy/">Navegador privado</a> · <a href="https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/es/cli-reference/">CLI</a> · <a href="https://anclav.sh/es/comparisons/">Comparativas</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/es/">Sitio web</a></strong>
</p>

## Características

<table>
<tr>
<td width="50%" valign="middle">

### Una VM Linux aislada por perfil.

Cada perfil arranca su propia microVM Debian 13 en \~0.5 s. Ejecuta varias a la vez en un solo dispositivo.

- **Arranque en \~0.5 s.** Un kernel Linux propio por perfil en macOS, Linux o Windows.
- **\~79 MiB por perfil.** Discos copy-on-write y recuperación de RAM en bloques de 16 KiB: cinco VM siguen ligeras.
- **Cifrado y restaurable.** Discos AES-256, snapshots y clones con un clic.

[Más información →](https://docs.anclav.sh/es/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Vista general de anclav con cinco perfiles microVM Linux aislados, gráficos en vivo de CPU y RAM, filtros de carpetas y salidas independientes por perfil" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Red propia por VM. Cero fugas.

WireGuard, SOCKS5, SSH, HTTP, Tor u offline. Si cae, el tráfico se detiene.

- **Salida dedicada por VM.** WireGuard, SOCKS5, SSH, HTTP, Tor u offline independiente con DNS privado.
- **Fail-closed estricto.** Si una salida cae, el tráfico se detiene sin volver al host.

[Más información →](https://docs.anclav.sh/es/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animada de red en anclav aplicando Frankfurt SOCKS5, fijando el país de salida, ejecutando la comprobación de calidad de IP con 6 APIs y pausando en fail-closed si hay deriva" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Inicia sesión una vez. Dentro de la VM.

El navegador Camoufox integrado usa la red del propio perfil, así que el acceso con tu suscripción funciona sin pagar API.

- **Acceso con suscripción.** Claude, ChatGPT, Cursor y otros inician sesión desde el navegador del perfil.
- **Vault y autocompletado 2FA.** Contraseñas y códigos TOTP se quedan en el host y se rellenan con un clic.
- **Identidad limpia por perfil.** Identidad de hardware, fuentes y salida de red propias para cada perfil.

[Más información →](https://docs.anclav.sh/es/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/es/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demo animada del navegador Camoufox de anclav iniciando sesión en Claude OAuth a través de la salida del perfil y completando el acceso de Claude Code en la terminal de la VM" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Lleva el trabajo pesado a un servidor.

Ejecuta perfiles 24/7 en cualquier VPS Linux: microVM completas con KVM o modo Direct sin él.

- **MicroVM con KVM.** Varios perfiles aislados ejecutándose en un mismo servidor Linux, gestionados desde la misma ventana.
- **Direct VPS.** ¿Sin KVM? Un VPS Debian/Ubuntu se convierte en un perfil completo con navegador, puertos y registro.
- **Cliente ligero.** Funciona sin imagen de VM local.

[Más información →](https://docs.anclav.sh/es/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Comparativa de servidores remotos en anclav: servidor Remote KVM alojando cuatro perfiles microVM aislados junto a un nodo Direct VPS funcionando como un perfil completo" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Host Tools Bridge y anclav MCP.

Deja que una VM aislada invoque herramientas autorizadas del host de forma segura, o controla `anclav` desde fuera con tu agente.

- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Ejecuta Xcode / `swift`, Blender, `cargo`, `node` o `python3` de la lista permitida en una sandbox macOS Seatbelt / Linux bubblewrap sobre una copia del proyecto, con confirmación compacta en la UI (**Preguntar siempre / En esta sesión / Siempre**) que se reinicia automáticamente si cambian los scripts de compilación.
- **`anclav mcp` (host → VM).** Conecta Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code o Claude Desktop por MCP stdio local (7 herramientas para local, KVM y Direct VPS) con control opcional de Camoufox y `Stop agent`, o automatiza los mismos perfiles desde la CLI.

[Más información →](https://docs.anclav.sh/es/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Demo animada de la tarjeta de confirmación de computer-tools MCP Bridge en anclav aprobando una llamada en sandbox a una herramienta del host desde una microVM con opciones Ask every time, For this session y Always" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demo animada de anclav activando Allow AI agent control en ajustes del navegador, abriendo Camoufox con Agent active y pulsando Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### ¿Por qué no Docker?

Los contenedores comparten un solo kernel, vuelven a la red del host y montan carpetas directamente. `anclav` arranca una microVM Linux aislada por perfil.

- **Kernel propio y salida fail-closed.** Kernel Linux separado (`libkrun` / KVM) y ruta dedicada WireGuard, SOCKS5, HTTP, SSH o Tor con 0 B de fugas DNS.
- **Navegador OAuth integrado.** Camoufox corre detrás de la salida del perfil: sin navegador del host ni montajes frágiles con VNC.
- **Sync BLAKE3 + cuarentena de hooks.** Velocidad nativa `ext4`; `.git/hooks` y `.mcp.json` esperan tu revisión con 0 acceso a `~/.ssh`.

[Comparativa completa →](https://anclav.sh/es/comparisons/)

</td>
<td width="50%">
  <a href="https://anclav.sh/es/comparisons/"><picture><source srcset="../../.github/assets/features/why-not-docker.webp" type="image/webp"><img src="../../.github/assets/features/why-not-docker.png" alt="Comparativa de arquitectura entre contenedores Docker que comparten un solo kernel y la red del host frente a anclav arrancando microVMs Linux aisladas con salidas por perfil y barrera VM" width="100%" /></picture></a>
</td>
</tr>
</table>

**También incluido:**

- **[Tres perfiles predefinidos](https://anclav.sh/es/privacy/)**: alterna entre `AI Agent`, `Private Browser` y `Clean Linux` (sin herramientas de IA, sin navegador, modo offline opcional).
- **[Session Transfer v2](https://docs.anclav.sh/es/device-persona-and-browser/)**: mueve sesiones y cookies entre perfiles sin tocar los navegadores del host.
- **[Paquetes cifrados `.anclav`](https://docs.anclav.sh/es/cli-reference/)**: exportación y restauración en flujo con Argon2id + XChaCha20-Poly1305.
- **[Verificación de aislamiento y estado (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/es/security-model/)**: `anclav probe` inspecciona 27 hechos offline de aislamiento dentro del invitado, `anclav probe <id> --reputation` comprueba la IP de salida, país y reputación de IP por la salida del perfil, y `anclav ready <id>` ejecuta una comprobación de preparación de extremo a extremo.
- **[Actualizador automático firmado con Ed25519](https://anclav.sh/es/download/)**: actualizaciones verificadas integradas para macOS, Linux y Windows mientras las VMs activas siguen ejecutándose.
- **[MCP bidireccional (`anclav mcp` y `computer-tools`)](https://docs.anclav.sh/es/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** y **[Guía para agentes (`/agent.md`)](https://anclav.sh/agent.md)**: 7 herramientas stdio en el host (`anclav mcp`, sin acceso a secretos, sin borrado, control de navegador opcional con `Stop agent`), `computer-tools` MCP Bridge en vivo (`rmcp v3`, sandbox del SO, reglas de aprobación por herramienta) más una guía legible por máquina para instalar y verificar en 1 prompt.
- **[Telemetría opcional y sin root](https://anclav.sh/es/privacy-policy/)**: estrictamente opt-in (desactivada por defecto) con vista previa JSON en vivo antes de activarla, cero IP/PII/código/rutas/claves, respeta `DO_NOT_TRACK` y `ANCLAV_NO_TELEMETRY`, e informes de error manuales solo al hacer clic con vista previa y edición; sin cuenta ni `sudo`.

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

Disponible para **macOS 15+ (Apple Silicon)**, **Linux (`x86_64` y `arm64` sobre KVM)** y **Windows (`x64` y `ARM64`)**.

- **[Descargar desde anclav.sh/es/download](https://anclav.sh/es/download/)** (`.dmg` para macOS, `.AppImage` / `.deb` / tarball CLI para Linux, `.exe` / `.msi` para Windows; el actualizador automático firmado con Ed25519 mantiene las VMs en ejecución) o directamente en **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Instalador universal en una línea (macOS y Linux, app de escritorio + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Instalador en una línea solo CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew en macOS (Homebrew 7+, app de escritorio + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Solo CLI con Homebrew en macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** las versiones actuales no están firmadas. Tras instalar mediante `.dmg` o Homebrew, ejecuta una vez `xattr -dr com.apple.quarantine /Applications/anclav.app` (o usa el instalador `curl` de arriba, que quita la cuarentena automáticamente).

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP bidireccional: `anclav mcp` y puente de herramientas del host

**1. `anclav mcp` (controla anclav desde fuera):** activa el servidor local `anclav mcp` en `Settings -> Integrations`, añádelo a cualquier cliente MCP local (compatible con Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code y Claude Desktop) o pasa **[anclav.sh/agent.md](https://anclav.sh/agent.md)** directamente a tu agente para instalar y configurar en 1 prompt:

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

**2. `computer-tools` MCP Bridge (llama herramientas del host desde la VM):** servidor MCP stdio `rmcp v3` en vivo más shims transparentes en `PATH` dentro del invitado para microVMs locales, Remote KVM y Direct VPS. Los agentes aislados pueden ejecutar herramientas autorizadas del host (Xcode / `swift`, Blender, `cargo`, `node`, `python3`) dentro de una sandbox del SO (`seatbelt` en macOS / `bubblewrap` en Linux) sobre una copia del proyecto, con confirmación compacta en la UI (**Preguntar siempre / En esta sesión / Siempre**) que se reinicia automáticamente si cambian los scripts de compilación, además de notificaciones del sistema e indicador en la barra de menú.

---

## Hoja de ruta

- [x] **macOS 15+ (Apple Silicon)**: app de escritorio + CLI en Rust, microVMs Debian 13 en ~0.5 s, red fail-closed smoltcp, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop y CLI (`x86_64` y `arm64`)**: soporte nativo KVM (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 herramientas MCP y CLI `anclav browser`**: control nativo RFB/X11 del navegador sobre `view.sock` (`isTrusted: true`, cero WebDriver/CDP, activación por perfil, `Stop agent` en 1 clic)
- [x] **Servidores Linux remotos + Thin Client**: cualquier VPS Linux `x86_64` o `arm64` con microVMs KVM (`--mode vm`) o Direct VPS (`--mode direct`, `1 VPS = 1 perfil`, Terminal, Explorador, cuarentena de `.git/hooks`, Navegador, Puertos, Procesos, Registro de solicitudes y `anclav mcp`) sin descargar imagen local
- [x] **v0.3.9 — Computer Tools MCP Bridge y paridad en Direct VPS**: `computer-tools` MCP en vivo (`rmcp v3`) + shims `PATH` (Xcode/`swift`, Blender, `cargo`, `node`, `python3` en sandbox macOS Seatbelt / Linux bubblewrap con tarjeta compacta de confirmación en la UI), paridad Direct VPS `x86_64`/`arm64` + instalación del navegador en 1 clic, interfaz rediseñada y gráficos fluidos en vivo, y telemetría anónima estrictamente opt-in (desactivada por defecto)
- [x] **App de escritorio y CLI para Windows (`x64` y `ARM64`)**: instaladores nativos de Windows (`.exe` / `.msi`) y CLI junto con macOS y Linux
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

anclav es software libre bajo [AGPL-3.0-only](../../LICENSE). Hay licencia comercial disponible para organizaciones fuera de AGPL-3.0 en [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) y [anclav.sh/es/pricing](https://anclav.sh/es/enterprise/).
