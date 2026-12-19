<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: ambientes Linux privados para agentes de IA (microVMs de ~0,5 s, saídas fail-closed, navegador próprio, acesso zero ao host) com prévia ao vivo do app desktop" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVMs Linux privadas para agentes de IA.</strong><br />
  Execute agentes de código ou um navegador isolado em ~0,5 s no macOS e Linux: rede fail-closed, navegador próprio, zero acesso ao host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetria: opt-in (desativada por padrão)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <b>Português</b><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Download</a> · <a href="https://docs.anclav.sh/">Docs</a> · <a href="https://anclav.sh/privacy/">Navegador privado</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Comparativos</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Site</a></strong>
</p>

## Recursos

<table>
<tr>
<td width="50%" valign="middle">

### Um agente. Uma máquina.

Cada perfil inicia sua própria microVM Debian 13 em \~0,5 s. Execute vários lado a lado em um único dispositivo.

- **Inicialização a frio em \~0,5 s.** Kernel Linux separado por perfil em Apple Silicon ou Linux KVM.
- **\~79 MiB por perfil.** Discos copy-on-write e recuperação de RAM ao vivo em páginas de 16 KiB mantêm cinco VMs leves.
- **Criptografado e restaurável.** Discos AES-256, snapshots e clones com um clique.

[Saiba mais →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Demonstração animada do anclav filtrando perfis, abrindo um ambiente e inspecionando o painel System com 4 núcleos, 4 GB de RAM e criptografia de disco AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Rede própria por VM. Zero vazamentos.

WireGuard, SOCKS5, SSH, HTTP, Tor ou offline. Quedas interrompem o tráfego sem fallback para o host.

- **Saída dedicada por VM.** Rota independente via WireGuard, SOCKS5, SSH, HTTP, Tor ou modo offline com DNS privado.
- **Fail-closed rigoroso.** Se a saída cair, todo o tráfego de saída para imediatamente, com zero fallback para o host.

[Saiba mais →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demonstração animada de rede do anclav aplicando proxy SOCKS5 de Frankfurt via Quick proxy, verificando isolamento fail-closed sem vazamentos, interrompendo o tráfego na queda com 0 B de fallback no host e restaurando de forma limpa" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Faça login uma vez. Dentro da VM.

Um navegador Camoufox integrado roda na própria rede do perfil, permitindo usar logins de assinatura sem custos de API.

- **Login por assinatura.** Entre em Claude, ChatGPT, Cursor e outros pelo navegador do perfil.
- **Cofre + preenchimento de 2FA.** Senhas e códigos TOTP permanecem no host e são preenchidos em um clique.
- **Identidade limpa por perfil.** Identidade de hardware, fontes e saída de rede separadas para cada perfil.

[Saiba mais →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demonstração animada do navegador isolado do anclav executando o Camoufox e copiando um código 2FA TOTP em tempo real do cofre restrito ao host" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Mantenha seu editor. Isole cada agente.

Conecte Orca, T3 Code, VS Code, Claude Desktop ou qualquer cliente SSH enquanto o agente roda na sua própria microVM.

- **SSH via vsock, 0 portas abertas.** Configurado automaticamente no \~/.ssh/config sem nenhum socket TCP em escuta.
- **Sincronização bidirecional com BLAKE3.** Alterações no código sincronizam em milissegundos, sem montagens diretas do host.
- **Edições sensíveis retidas.** Alterações em .git/hooks, .mcp.json e tarefas do editor aguardam sua revisão.

Funciona com Orca · T3 Code · VS Code · Claude Desktop · herdr · qualquer cliente SSH

[Saiba mais →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Demonstração animada do Control Hub do anclav abrindo um projeto isolado em um editor local via virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Demonstração animada de Projects do anclav expandindo um repositório sincronizado e revisando um diff retido em .git/hooks" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Mova cargas pesadas para um servidor.

Execute perfis 24/7 em qualquer VPS Linux: microVMs completas com KVM ou modo Direct quando não houver KVM.

- **MicroVMs KVM.** Os mesmos perfis isolados, rodando diretamente no seu servidor.
- **Direct VPS.** Sem KVM? Uma VPS vira um perfil completo com navegador, portas e registro de requisições.
- **Cliente leve.** Funciona sem precisar baixar uma imagem local.

[Saiba mais →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Demonstração animada de servidores remotos do anclav exibindo microVMs KVM eu-arm-01 e Direct VPS ch-vps-02, expandindo um host KVM e executando uma verificação de integridade" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP bidirecional: controle o anclav e rode ferramentas do host.

Opere o `anclav` externamente com seu agente ou permita que uma VM isolada invoque toolchains liberadas do host com segurança.

- **`anclav mcp` (host → VM).** Conecte Claude Code, Codex ou Antigravity por MCP stdio local (7 ferramentas em local, KVM e Direct VPS) com controle opcional do Camoufox e `Stop agent`, ou automatize os mesmos perfis pela CLI.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Execute Xcode / `swift`, Blender, `cargo`, `node` ou `python3` liberados em uma sandbox macOS Seatbelt / Linux bubblewrap sobre uma cópia do projeto, com confirmação compacta na UI (**Perguntar sempre / Nesta sessão / Sempre**) que reinicia automaticamente se os scripts de build mudarem.

[Saiba mais →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demonstração animada do anclav ativando Allow AI agent control nas configurações do navegador, abrindo o Camoufox com Agent active e clicando em Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Demonstração animada do cartão de aprovação do computer-tools MCP Bridge no anclav revisando uma chamada em sandbox para uma ferramenta do host a partir de uma microVM com opções Ask every time, For this session e Always" width="100%" /></picture></a>
</td>
</tr>
</table>

**Também incluído:**

- **[Três presets integrados](https://anclav.sh/privacy/)**: alterne entre `AI Agent`, `Private Browser` e `Clean Linux` (sem ferramentas de IA, sem navegador, modo offline opcional).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: mova sessões e cookies de navegador de forma limpa entre perfis sem tocar nos perfis de navegador do host.
- **[Pacotes `.anclav` criptografados](https://docs.anclav.sh/cli-reference/)**: exporte e restaure perfis completos como arquivos em streaming com Argon2id + XChaCha20-Poly1305.
- **[Sonda de isolamento e prontidão (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` inspeciona 27 verificações offline de isolamento dentro do guest, `anclav probe <id> --reputation` verifica IP de saída, país e reputação do IP através da saída do perfil, e `anclav ready <id>` executa uma checagem completa de prontidão.
- **[Atualizador automático assinado com Ed25519](https://anclav.sh/download/)**: atualizações verificadas integradas para macOS `.app` e Linux `.AppImage` mantendo as VMs em execução ativas.
- **[MCP bidirecional (`anclav mcp` e `computer-tools`)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** e **[Guia de configuração para agentes (`/agent.md`)](https://anclav.sh/agent.md)**: 7 ferramentas stdio no host (`anclav mcp`, sem acesso a segredos, sem ações de exclusão, controle de navegador opcional com `Stop agent`), `computer-tools` MCP Bridge ao vivo (`rmcp v3`, sandbox do SO, regras de aprovação por ferramenta) mais um guia legível por máquina de instalação e verificação em um único prompt.
- **[Telemetria opt-in e zero root](https://anclav.sh/privacy-policy/)**: estritamente opt-in (desativada por padrão) com prévia JSON ao vivo antes de ativar, zero IP/PII/código/caminhos/chaves, respeita `DO_NOT_TRACK` e `ANCLAV_NO_TELEMETRY`, e relatórios de erro manuais só ao clicar com prévia e edição; sem conta e sem `sudo`.

---

## Funciona com seus editores e agentes

7 IDEs com abertura de pasta SSH em 1 clique, 8 gerenciadores de IA com configuração guiada de SSH, alternador integrado `CLI | Desktop` para Claude Code, Codex e OpenCode, e 7 harnesses CLI integrados (além de qualquer agente SSH / CLI dentro do Debian 13).

<p>
  <strong>IDEs com SSH em 1 clique:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Gerenciadores de IA (SSH guiado):</strong><br />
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
  <strong>7 harnesses CLI integrados na VM (mais alternador <code>CLI | Desktop</code> para Claude Code, Codex e OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ qualquer agente SSH / CLI</kbd>
</p>

---

## Instalação

Disponível para **macOS 15+ (Apple Silicon)** e **Linux (`x86_64` e `arm64` via KVM)**.

- **[Baixe em anclav.sh/download](https://anclav.sh/download/)** (`.dmg` para macOS, `.AppImage` / `.deb` / tarball da CLI para Linux; o atualizador automático integrado com assinatura Ed25519 para macOS `.app` e Linux `.AppImage` mantém as VMs em execução ativas) ou baixe os arquivos diretamente em **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Instalador universal em uma linha (macOS e Linux, app Desktop + CLI, verifica SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Instalador em uma linha somente CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew no macOS (Homebrew 7+, app Desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew somente CLI no macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** os lançamentos atuais não são assinados. Após instalar via `.dmg` ou Homebrew, execute uma vez `xattr -dr com.apple.quarantine /Applications/anclav.app` (ou use o instalador `curl` acima, que remove a quarentena automaticamente).

```bash
# Início rápido
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP bidirecional: `anclav mcp` e ponte de ferramentas do host

**1. `anclav mcp` (controle o anclav de fora):** ative o servidor `anclav mcp` no host em `Settings -> Integrations`, adicione-o a qualquer cliente MCP local (compatível com Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code e Claude Desktop) ou aponte seu agente diretamente para **[anclav.sh/agent.md](https://anclav.sh/agent.md)** para instalação e configuração em 1 prompt:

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

Expõe 7 ferramentas no host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) exclusivamente via stdio local: sem ações de exclusão, acesso zero aos segredos do Vault ou cookies brutos, e controle de navegador opcional por perfil com botão instantâneo `Stop agent`.

**2. `computer-tools` MCP Bridge (chame ferramentas do host de dentro da VM):** servidor MCP stdio `rmcp v3` ao vivo mais shims transparentes no `PATH` do guest para microVMs locais, Remote KVM e Direct VPS. Agentes isolados podem executar ferramentas autorizadas do host (Xcode / `swift`, Blender, `cargo`, `node`, `python3`) dentro de uma sandbox do SO (`seatbelt` no macOS / `bubblewrap` no Linux) sobre uma cópia do projeto, com confirmação compacta na UI (**Perguntar sempre / Nesta sessão / Sempre**) que reinicia automaticamente se os scripts de build mudarem, alertas do sistema e badge na barra de menus.

---

## Roadmap

- [x] **macOS 15+ (Apple Silicon)**: app Desktop + CLI em Rust, microVMs Debian 13 de ~0,5 s, rede fail-closed com smoltcp, Camoufox + Vault, sincronização BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop e CLI (`x86_64` e `arm64`)**: suporte nativo a KVM (`.AppImage`, `.deb`, tarball da CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 ferramentas MCP e CLI `anclav browser`**: controle nativo de navegador RFB/X11 sobre `view.sock` (`isTrusted: true`, zero WebDriver/CDP, ativação opcional por perfil, `Stop agent` em 1 clique)
- [x] **Servidores Linux remotos + cliente leve**: qualquer VPS Linux `x86_64` ou `arm64` via microVMs KVM (`--mode vm`) ou Direct VPS (`--mode direct`, `1 VPS = 1 perfil`, Terminal, Explorador, quarentena de `.git/hooks`, Navegador, Portas, Processos, Registro de Requisições e `anclav mcp`) sem baixar imagem local de VM
- [x] **v0.3.9 — Computer Tools MCP Bridge e paridade no Direct VPS**: `computer-tools` MCP ao vivo (`rmcp v3`) + shims `PATH` (Xcode/`swift`, Blender, `cargo`, `node`, `python3` em sandbox macOS Seatbelt / Linux bubblewrap com cartão compacto de aprovação na UI), paridade Direct VPS `x86_64`/`arm64` + instalação do navegador em 1 clique, interface redesenhada com gráficos fluidos ao vivo, e telemetria anônima estritamente opt-in (desativada por padrão)
- [ ] **v0.4.0 — Windows desktop e CLI** (Próximo lançamento)
- [ ] **VMs confidenciais por hardware (AMD SEV-SNP / Intel TDX)** (Planejado)
- [ ] **Ponte de portas `127.0.0.1` para KVM remoto** (já funciona localmente e no Direct VPS) (Planejado)
- [ ] **Pacotes Linux `.rpm` / AUR** (Planejado)

---

## Comunidade e Links

- **Discussões:** tire dúvidas e compartilhe configurações em [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Issues e Segurança:** reporte bugs em [Issues](https://github.com/anclav-dev/anclav/issues) ou informe vulnerabilidades em sigilo via [SECURITY.md](../../SECURITY.md).
- **Documentação:** arquitetura completa, modelo de ameaças e guias da CLI em [docs.anclav.sh](https://docs.anclav.sh/).
- **Comparativos:** comparações honestas frente a Docker, OrbStack, sandboxes em nuvem e ferramentas de navegador em [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** canal em russo em [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-mail:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licença

anclav é código aberto sob [AGPL-3.0-only](../../LICENSE). Licenciamento comercial para organizações com requisitos fora da AGPL-3.0 está disponível em [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) e em [anclav.sh/pricing](https://anclav.sh/pricing/).
