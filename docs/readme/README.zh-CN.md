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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <b>中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">为 Mac 上的 AI 代理打造的私密 Linux microVM。</h2>

<p align="center">
  开源。在 ~0.5 秒启动的 Debian 13 microVM 中运行 Claude Code、Codex、Cursor、OpenCode 或隔离浏览器：每个配置独立 fail-closed 网络、API 密钥仅驻留 RAM、对宿主机 Mac 零访问。
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>下载 anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>隔离浏览器</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>文档 →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-profile.webp" type="image/webp">
    <img src="../../.github/assets/hero-profile.png" alt="anclav 桌面端 claude-api 配置文件（Control Hub）界面：展示 WireGuard DE 故障关闭出口、隔离状态、同步项目、Host build 桥接与已启用模块" width="960" />
  </picture>
</p>

## 核心特性

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5 秒启动 Debian 13 microVM

每个配置在 Apple Hypervisor.framework 上运行独立 Linux 6.12 内核：~79 MiB APFS 写时复制增量、0.03% 空闲 CPU，以及覆盖 M1 至 M4 的实时 16 KiB 内存回收。

[架构](https://docs.anclav.sh/zh/architecture/) · [对比 →](https://anclav.sh/zh/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="anclav 动画演示：按 Agents 筛选、打开 claude-api 并查看 4 核、4 GB RAM 与 AES-256 磁盘加密的 System 抽屉" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每个配置独立 Fail-Closed 网络

独立用户态 smoltcp 网络栈：支持 WireGuard、SOCKS5、HTTP、Tor 链或完全离线（`--exit none`）。默认阻断局域网与 IPv6；隧道中断即暂停流量，0 B 回退到宿主机。

[网络架构](https://docs.anclav.sh/zh/network-exits/) · [安全模型 →](https://docs.anclav.sh/zh/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="anclav 网络动画演示：验证 WireGuard DE 出口锁、隧道断开时 fail-closed 停流且 0 B 回退宿主机并恢复连接" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 通过 vsock:22 继续使用你的编辑器

支持 Cursor、Zed、VS Code、Windsurf、Antigravity 一键 SSH 打开项目，并引导连接 Claude Desktop、Codex、OpenCode、T3 Code 与 cmux，全程走本地 virtio-vsock，零开放 TCP 端口。

[编辑器与 SSH →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="anclav 控制中心动画演示：打开编辑器列表，支持 Cursor、Zed、VS Code、Windsurf、Antigravity、Claude Desktop、OpenCode、Codex、T3 Code、Orca、herdr 和 cmux" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 纯 RAM 密钥与安全双向同步

API 密钥保留在 Keychain、1Password 或 Bitwarden，仅在启动时注入访客会话内存（磁盘 0 B 写入）。BLAKE3 双向同步自动拦截 `.git/hooks` 和 `.mcp.json` 等待人工审核。

[密钥库](https://docs.anclav.sh/zh/secrets-and-proxy/) · [请求日志 →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="anclav 项目同步动画演示：展开 web-console 并审查被拦截的 .git/hooks/post-checkout 差异" width="100%" /></picture></a>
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

### 离线 host-build 与 anclav CLI

桌面端全部能力均可通过单一 Rust CLI 编排。需要 Xcode 或原生 macOS 构建时，`host-build` 在宿主机确认后于离线 Seatbelt 沙箱中通过 `vsock:7003` 执行构建。

[CLI 参考](https://docs.anclav.sh/zh/cli-reference/) · [Host Build →](https://docs.anclav.sh/zh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="anclav Host Build Bridge 动画演示：复制 host-build cargo test 并批准 web-console 在离线 Seatbelt 中构建" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 远程 24/7 KVM 服务器 (Beta)

将配置迁移至自有 Linux KVM 服务器（内核 >= 6.15），支持静态 AES-256 加密与 24/7 systemd 自启动，由同一应用与 CLI 统一管理。

[远程服务器 →](https://docs.anclav.sh/zh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/zh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="anclav 远程 KVM 服务器动画演示：展开运行 Linux 6.15.2-arm64 与 gocryptfs 的 ch-arm-02 并执行健康检查" width="100%" /></picture></a>
</td>
</tr>
</table>

**同时内置：**

- **[三种预设模式](https://anclav.sh/zh/privacy/)**：在 `AI Agent`、`Private Browser` 与 `Clean Linux`（零 AI 工具、零浏览器、支持离线）间自由切换。
- **[Session Transfer v2](https://docs.anclav.sh/zh/device-persona-and-browser/)**：在配置之间干净迁移浏览器会话与 Cookie，不触碰宿主机浏览器。
- **[加密 `.anclav` 归档](https://docs.anclav.sh/zh/cli-reference/)**：基于 Argon2id + XChaCha20-Poly1305 的流式完整配置导出与恢复。
- **[隔离自检 (`anclav probe`)](https://docs.anclav.sh/zh/security-model/)**：20 项自动化检查，验证出口锁定、DNS、IPv6、局域网阻断与零宿主泄露。
- **[宿主机 MCP 桥接 (`anclav mcp`)](https://docs.anclav.sh/zh/ssh-and-workspaces/)** 与 **[智能体安装指南 (`/agent.md`)](https://anclav.sh/agent.md)**：运行于宿主机的精简 stdio MCP 服务（无密钥读取且无删除工具），以及面向 Codex、Antigravity、Cursor 和 Claude 的单提示词安装与校验文档。
- **[零遥测、免 Root](https://anclav.sh/zh/privacy-policy/)**：应用与 CLI 零遥测、无需账号、无需 `sudo`。

---

## 无缝配合你的编辑器与 AI 代理

7 款支持一键 SSH 打开目录的 IDE、8 款引导式 SSH 配置的 AI 管理器，以及 Debian 13 内任意 CLI 代理。

<p>
  <strong>一键 SSH IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI 管理器（引导 SSH）:</strong><br />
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
  <strong>虚拟机内 CLI 代理:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ 任意 SSH / CLI 代理</kbd>
</p>

---

## 安装

现已支持 macOS 15+ (Apple Silicon) · Linux x86_64 与 arm64（`.deb`、`.rpm`、`AUR`、`AppImage`，基于 KVM）即将推出。

- **[前往 anclav.sh/zh/download 下载](https://anclav.sh/zh/download/)** 或通过 Homebrew 安装：

```bash
# 一键安装脚本（桌面应用 + CLI，自动校验 SHA-256）
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew（适配 Homebrew 7+，桌面应用 + CLI）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# 仅安装 CLI（不含桌面应用）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# 后续通过 Homebrew 升级
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### 或者让你的智能体通过 MCP 自动配置 anclav

在 Cursor 或 Claude Desktop 中一键开启宿主机 `anclav mcp`（`Settings -> Integrations & Labs`），或将配置添加到任意 MCP 客户端，直接用自然语言让智能体创建配置、出口代理与模块：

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

仅通过宿主机 stdio 暴露 6 个非破坏性工具（`profiles`、`network`、`modules`、`folders`、`servers`、`system`）：无删除操作，零访问 Vault 密钥或浏览器 Cookie。

---

## 路线图

- [x] **macOS 15+ (Apple Silicon)**：桌面应用 + Rust CLI、~0.5 秒 Debian 13 microVM、smoltcp fail-closed 网络、Camoufox + Vault、BLAKE3 同步、`host-build`、`anclav mcp`
- [x] **远程 Linux KVM 服务器 (Beta)**：基于 Linux KVM >= 6.15 的 24/7 加密远程运行
- [ ] **Linux 桌面端与 CLI（下一阶段）**：支持 `x86_64` 与 `arm64` 原生 KVM，提供 `.deb`、`.rpm`、`AUR` 与 `AppImage`

---

## 社区与链接

- **讨论区：** 在 [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) 交流配置与经验。
- **问题与安全：** 通过 [Issues](https://github.com/anclav-dev/anclav/issues) 反馈问题，或参阅 [SECURITY.md](../../SECURITY.md) 私密报告漏洞。
- **文档中心：** 完整架构、威胁模型与 CLI 手册请见 [docs.anclav.sh/zh](https://docs.anclav.sh/zh/)。
- **方案对比：** 与 Docker、OrbStack、云沙箱及浏览器方案的客观对比见 [anclav.sh/zh/comparisons](https://anclav.sh/zh/comparisons/)。

---

## 许可证

anclav 基于 [AGPL-3.0-only](../../LICENSE) 开源。如需 AGPL-3.0 之外的商业授权，请参阅 [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) 或访问 [anclav.sh/zh/pricing](https://anclav.sh/zh/pricing/)。
