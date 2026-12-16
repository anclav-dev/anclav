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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <b>中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">面向 AI 代理的私密 Linux microVM。</h2>

<p align="center">
  开源。在 macOS 与 Linux 上以 ~0.5 秒启动的 Debian 13 microVM 运行编码代理或隔离浏览器：每个配置独立 fail-closed 网络、宿主机 API 密钥仅驻留 RAM、对宿主机零访问。
</p>

<h3 align="center"><a href="https://anclav.sh/zh/download/"><ins>下载 anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/zh/privacy/"><ins>隔离浏览器</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/zh/"><ins>文档 →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
    <img src="../../.github/assets/hero-banner.png" alt="anclav：面向 AI 代理的私密 Linux 工作区（~0.5 秒 microVM、fail-closed 出口、专属浏览器、零宿主机访问）与桌面工作区预览" width="960" />
  </picture>
</p>

## 核心特性

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5 秒启动 Debian 13 microVM

每个配置基于 Ed25519 签名的 `arm64`/`x86_64` Debian 13 镜像（[anclav-dev/anclav-images](https://github.com/anclav-dev/anclav-images)），在 Apple Hypervisor.framework（Apple Silicon）或原生 Linux KVM（`x86_64` 与 `arm64`）上运行独立 Linux 6.12 内核：~79 MiB 写时复制增量、0.03% 空闲 CPU 以及实时 16 KiB 内存回收。

[架构](https://docs.anclav.sh/zh/architecture/) · [对比 →](https://anclav.sh/zh/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="anclav 动画演示：筛选配置、打开工作区并查看 4 核、4 GB RAM 与 AES-256 磁盘加密的 System 抽屉" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每个配置独立 Fail-Closed 网络

独立用户态 smoltcp 网络栈：支持 WireGuard、SOCKS5、SSH、HTTP、Tor 链或完全离线（`--exit none`），内置 **Quick proxy** 一行粘贴或预设列表即时切换。默认阻断局域网与 IPv6；隧道中断即 fail-closed 停流，`0 leaks` 且 `0 B` 回退到宿主机。

[网络架构](https://docs.anclav.sh/zh/network-exits/) · [安全模型 →](https://docs.anclav.sh/zh/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="anclav 网络动画演示：通过 Quick proxy 应用 Frankfurt SOCKS5，验证 0 leaks fail-closed 隔离，断链时 0 B 回退宿主机并自动恢复" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 通过 vsock:22 继续使用你的编辑器

在本地编辑器或终端中一键通过本地 virtio-vsock 打开任意隔离项目，全程零开放 TCP 端口。

[编辑器与 SSH →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="anclav 控制中心动画演示：通过 virtio-vsock 在本地编辑器中一键打开隔离项目" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 纯 RAM 密钥与安全双向同步

API 密钥保留在宿主机密钥库（默认位于 `~/.config/anclav/keys` 的 `0600` 密钥文件，在全新 macOS 上零 Keychain 弹窗；可选 macOS Keychain、通过 `secret-tool` 的 Linux Secret Service、1Password `anclav` 或 Bitwarden `anclav`），仅在启动时注入访客会话内存（磁盘 0 B 写入）。BLAKE3 双向同步自动拦截 `.git/hooks` 和 `.mcp.json` 等待人工审核。

[密钥库](https://docs.anclav.sh/zh/secrets-and-proxy/) · [请求日志 →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="anclav 项目同步动画演示：展开同步仓库并审查被拦截的 .git/hooks 差异" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 内置隔离浏览器与设备身份

在同一配置网络出口下运行内置 Camoufox 完成 OAuth 登录或独立私密浏览，配备按虚拟机独立的硬件身份（`MIDR_EL1`、系统字体 ISO、时区/语言）与本地 XChaCha20 Vault + TOTP。

[隔离浏览器](https://anclav.sh/zh/privacy/) · [文档 →](https://docs.anclav.sh/zh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/zh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="anclav 隔离浏览器 Camoufox 动画演示：打开宿主机 Vault 并复制实时 2FA TOTP 验证码" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 通过 MCP 控制虚拟机与浏览器

7 个宿主机侧 MCP 工具与 `anclav browser` CLI 统一管理隔离配置、出口网络、模块，并通过 `view.sock` 对内置 Camoufox 浏览器执行原生 RFB/X11 共享窗口控制（`isTrusted: true`，零 WebDriver/CDP）。按配置单独开启，并支持一键 `Stop agent` 立即中止。

[MCP 服务](https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp) · [智能体指南 →](https://anclav.sh/agent.md)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="anclav 动画演示：在浏览器设置中开启 Allow AI agent control，打开显示 Agent active 的 Camoufox 并点击 Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 离线 host-build 与 anclav CLI

桌面端全部能力均可通过单一 Rust CLI 编排。需要 Xcode 或原生 macOS 构建时，`host-build` 在宿主机确认后于离线 Seatbelt 沙箱中通过 `vsock:7003` 执行构建。

[CLI 参考](https://docs.anclav.sh/zh/cli-reference/) · [Host Build →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="anclav Host Build Bridge 动画演示：复制 host-build cargo test 并批准同步项目在离线 Seatbelt 中构建" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 远程 Linux 服务器（KVM 与 Direct VPS）

连接任意 `x86_64` 或 `arm64` Linux VPS：带 `/dev/kvm` 的主机（`--mode vm`）可在单台服务器上运行多个 24/7 加密 microVM；无 KVM 的普通 VPS 自动支持 **Direct VPS 模式**（`--mode direct`，`1 台 VPS = 1 个配置`），提供宿主机 RAM `vault_proxy`（VPS 磁盘 `0 B`）、终端、文件、`.git/hooks` 隔离审查、浏览器、端口、进程、请求日志与 `anclav mcp`。支持 **Thin Client** 模式，无需下载本地镜像。

[远程服务器 →](https://docs.anclav.sh/zh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="anclav 远程服务器动画演示：展示 eu-arm-01 KVM microVM 与 ch-vps-02 Direct VPS，展开 KVM 主机并执行健康检查" width="100%" /></picture></a>
</td>
</tr>
</table>

**同时内置：**

- **[三种预设模式](https://anclav.sh/zh/privacy/)**：在 `AI Agent`、`Private Browser` 与 `Clean Linux`（零 AI 工具、零浏览器、支持离线）间自由切换。
- **[Session Transfer v2](https://docs.anclav.sh/zh/device-persona-and-browser/)**：在配置之间干净迁移浏览器会话与 Cookie，不触碰宿主机浏览器。
- **[加密 `.anclav` 归档](https://docs.anclav.sh/zh/cli-reference/)**：基于 Argon2id + XChaCha20-Poly1305 的流式完整配置导出与恢复。
- **[隔离自检与就绪检查 (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/zh/security-model/)**：`anclav probe` 在访客内验证 27 项离线隔离事实，`anclav probe <id> --reputation` 通过配置出口检测出口 IP、国家与 IP 信誉，`anclav ready <id>` 执行端到端就绪检查。
- **[Ed25519 签名自动更新器](https://anclav.sh/zh/download/)**：内置经签名校验的 macOS `.app` 与 Linux `.AppImage` 更新，更新期间运行中的虚拟机保持运行。
- **[宿主机 MCP 桥接 (`anclav mcp`)](https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** 与 **[智能体安装指南 (`/agent.md`)](https://anclav.sh/agent.md)**：7 个宿主机 stdio 工具（无密钥读取、无删除工具、按配置开启且带 `Stop agent` 的浏览器控制），以及面向智能体的单提示词安装与校验文档。
- **[零遥测、免 Root](https://anclav.sh/zh/privacy-policy/)**：应用与 CLI 零遥测、无需账号、无需 `sudo`。

---

## 无缝配合你的编辑器与 AI 代理

7 款支持一键 SSH 打开目录的 IDE、8 款引导式 SSH 配置的 AI 管理器、针对 Claude Code、Codex 与 OpenCode 的内置 `CLI | Desktop` 切换器，以及 7 款内置 CLI 代理（外加 Debian 13 内任意 SSH / CLI 代理）。

<p>
  <strong>一键 SSH IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI 管理器（引导 SSH）:</strong><br />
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
  <strong>7 款内置虚拟机 CLI 代理（Claude Code、Codex 与 OpenCode 支持 <code>CLI | Desktop</code> 切换器）:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ 任意 SSH / CLI 代理</kbd>
</p>

---

## 安装

现已支持 **macOS 15+ (Apple Silicon)** 与 **Linux（`x86_64` 与 `arm64`，基于 KVM）**。

- **[前往 anclav.sh/zh/download 下载](https://anclav.sh/zh/download/)**（macOS `.dmg`，Linux `.AppImage` / `.deb` / CLI 压缩包；macOS `.app` 与 Linux `.AppImage` 内置 Ed25519 签名自动更新器且不中断运行中的虚拟机），或直接从 **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** 获取构建产物：

```bash
# 通用一键安装脚本（macOS 与 Linux，桌面应用 + CLI，自动校验 SHA-256）
curl -fsSL https://anclav.sh/install.sh | sh

# 仅安装 CLI 的一键脚本（Linux）
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS Homebrew（适配 Homebrew 7+，桌面应用 + CLI）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# macOS 仅安装 CLI（不含桌面应用）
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

### 或者让你的智能体通过 MCP 自动配置 anclav

在 `Settings -> Integrations` 中启用宿主机 `anclav mcp` 或添加到任意本地 MCP 客户端，也可以直接将 **[anclav.sh/agent.md](https://anclav.sh/agent.md)** 提供给智能体完成单提示词安装与配置：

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

仅通过宿主机 stdio 暴露 7 个工具（`profiles`、`network`、`modules`、`browser`、`folders`、`servers`、`system`）：无删除操作，零访问 Vault 密钥或原始 Cookie，浏览器控制按配置显式开启并随时可点击 `Stop agent` 中止。

---

## 路线图

- [x] **macOS 15+ (Apple Silicon)**：桌面应用 + Rust CLI、~0.5 秒 Debian 13 microVM、smoltcp fail-closed 网络、Camoufox + Vault、BLAKE3 同步、`host-build`、`anclav mcp`
- [x] **Linux 桌面端与 CLI（`x86_64` 与 `arm64`）**：原生 KVM 支持（`.AppImage`、`.deb`、CLI 压缩包、`curl -fsSL https://anclav.sh/install.sh | sh`）
- [x] **7 个 MCP 工具与 `anclav browser` CLI**：基于 `view.sock` 的原生 RFB/X11 浏览器控制（`isTrusted: true`、零 WebDriver/CDP、按配置开启、一键 `Stop agent`）
- [x] **远程 Linux 服务器+ Thin Client**：支持任意 `x86_64` 或 `arm64` Linux VPS，提供 KVM microVM（`--mode vm`）与 Direct VPS（`--mode direct`，`1 VPS = 1 配置`，宿主机 RAM `vault_proxy`，VPS 磁盘 `0 B`，含终端、文件、`.git/hooks` 隔离审查、浏览器、端口、进程、请求日志与 `anclav mcp`），无需下载本地镜像
- [ ] **Windows 桌面应用与 CLI**（规划中）
- [ ] **硬件机密虚拟机（AMD SEV-SNP / Intel TDX）**（规划中）
- [ ] **远程 KVM `127.0.0.1` 端口桥接**（本地与 Direct VPS 已支持）（规划中）
- [ ] **Linux `.rpm` / AUR 安装包**（规划中）

---

## 社区与链接

- **讨论区：** 在 [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) 交流配置与经验。
- **问题与安全：** 通过 [Issues](https://github.com/anclav-dev/anclav/issues) 反馈问题，或参阅 [SECURITY.md](../../SECURITY.md) 私密报告漏洞。
- **文档中心：** 完整架构、威胁模型与 CLI 手册请见 [docs.anclav.sh/zh](https://docs.anclav.sh/zh/)。
- **方案对比：** 与 Docker、OrbStack、云沙箱及浏览器方案的客观对比见 [anclav.sh/zh/comparisons](https://anclav.sh/zh/comparisons/)。
- **Telegram (RU)：** 俄语频道 [t.me/anclav_sh](https://t.me/anclav_sh)。
- **邮箱：** [contact@anclav.sh](mailto:contact@anclav.sh)。

---

## 许可证

anclav 基于 [AGPL-3.0-only](../../LICENSE) 开源。如需 AGPL-3.0 之外的商业授权，请参阅 [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) 或访问 [anclav.sh/zh/pricing](https://anclav.sh/zh/pricing/)。
