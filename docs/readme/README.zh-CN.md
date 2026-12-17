<p align="center">
  <a href="https://anclav.sh/zh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav：面向 AI 代理的私密 Linux 工作区（~0.5 秒 microVM、fail-closed 出口、专属浏览器、零宿主机访问）与桌面工作区预览" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>面向 AI 代理的私密 Linux microVM。</strong><br />
  在 macOS 与 Linux 上约 0.5 秒启动 Debian 13 microVM：fail-closed 独立网络、专属浏览器、零宿主机访问。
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
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <b>简体中文</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/zh/download/">下载</a> · <a href="https://docs.anclav.sh/zh/">文档</a> · <a href="https://anclav.sh/zh/privacy/">隔离浏览器</a> · <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/zh/cli-reference/">CLI</a> · <a href="https://anclav.sh/zh/comparisons/">方案对比</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/zh/">官网</a></strong>
</p>

## 核心特性

<table>
<tr>
<td width="50%" valign="middle">

### 一个代理，一台机器。

每个配置文件约 0.5 s 即可启动自己的 Debian 13 microVM，一台设备上可同时运行多个。

- **约 0.5 s 冷启动。** 在 Apple Silicon 或 Linux KVM 上，每个配置文件都有独立的 Linux 内核。
- **每个配置文件约 79 MiB。** 写时复制磁盘加上 16 KiB 粒度的内存实时回收，同时运行五台也很轻。
- **加密，随时可恢复。** AES-256 磁盘加密，快照与克隆一键完成。

[了解更多 →](https://docs.anclav.sh/zh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="anclav 动画演示：筛选配置、打开工作区并查看 4 核、4 GB RAM 与 AES-256 磁盘加密的 System 抽屉" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每个环境独立网络，零泄漏。

WireGuard、SOCKS5、SSH、HTTP、Tor 或离线。断线即停流，绝不回落。

- **每台 VM 独立出口。** 独立配置 WireGuard、SOCKS5、SSH、HTTP、Tor 或离线与私有 DNS。
- **严格断线阻断。** 出口断开即刻停止出站流量，绝不回落至宿主机网络。

[了解更多 →](https://docs.anclav.sh/zh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="anclav 网络动画演示：通过 Quick proxy 应用 Frankfurt SOCKS5，验证 0 leaks fail-closed 隔离，断链时 0 B 回退宿主机并自动恢复" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 只需登录一次，就在 VM 里。

内置 Camoufox 浏览器走配置文件自己的网络出口，订阅账号直接登录，无需另付 API 费用。

- **订阅账号登录。** Claude、ChatGPT、Cursor 等服务都通过配置文件内的浏览器登录。
- **密码库与 2FA 自动填充。** 密码和 TOTP 验证码保存在宿主机上，一键填入。
- **每个配置文件身份独立。** 每个配置文件都有独立的硬件标识、字体和网络出口。

[了解更多 →](https://docs.anclav.sh/zh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/zh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="anclav 隔离浏览器 Camoufox 动画演示：打开宿主机 Vault 并复制实时 2FA TOTP 验证码" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 保留熟悉编辑器，隔离每个代理。

用 Orca、T3 Code、VS Code、Claude Desktop 或任意 SSH 客户端连接，代理则在自己的 microVM 中运行。

- **vsock SSH，0 开放端口。** 自动写入 \~/.ssh/config，没有任何监听中的 TCP 端口。
- **BLAKE3 双向同步。** 代码改动毫秒级同步，不直接挂载宿主机目录。
- **高风险改动先拦下。** .git/hooks、.mcp.json 和编辑器任务需经你审核才会生效。

兼容 Orca · T3 Code · VS Code · Claude Desktop · herdr · 任意 SSH 客户端

[了解更多 →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="anclav 控制中心动画演示：通过 virtio-vsock 在本地编辑器中一键打开隔离项目" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="anclav 项目同步动画演示：展开同步仓库并审查被拦截的 .git/hooks 差异" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 把繁重任务交给服务器。

在任意 Linux VPS 上全天候运行配置文件：有 KVM 用完整 microVM，没有则用 Direct 模式。

- **KVM microVM。** 同样隔离的配置文件，只是运行在你的服务器上。
- **Direct VPS。** 没有 KVM？一台 VPS 就是一个配置文件，带浏览器、端口和请求日志。
- **瘦客户端。** 无需本地镜像即可使用。

[了解更多 →](https://docs.anclav.sh/zh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="anclav 远程服务器动画演示：展示 eu-arm-01 KVM microVM 与 ch-vps-02 Direct VPS，展开 KVM 主机并执行健康检查" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 让代理来操作 anclav。

通过本地 MCP 连接 Claude Code、Codex 或 Antigravity，也可以用 CLI 脚本管理同样的配置文件。

[了解更多 →](https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="anclav 动画演示：在浏览器设置中开启 Allow AI agent control，打开显示 Agent active 的 Camoufox 并点击 Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/zh/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="anclav Host Build Bridge 动画演示：复制 host-build cargo test 并批准同步项目在离线 Seatbelt 中构建" width="100%" /></picture></a>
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
- [x] **远程 Linux 服务器+ Thin Client**：支持任意 `x86_64` 或 `arm64` Linux VPS，提供 KVM microVM（`--mode vm`）与 Direct VPS（`--mode direct`，`1 VPS = 1 配置`，含终端、文件、`.git/hooks` 隔离审查、浏览器、端口、进程、请求日志与 `anclav mcp`），无需下载本地镜像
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
