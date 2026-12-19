<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav：專為 AI 代理打造的私密 Linux 工作區（約 0.5 秒啟動 microVM、fail-closed 出口、專屬瀏覽器、零主機存取）與即時桌面工作區預覽" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>專為 AI 代理打造的私密 Linux microVM。</strong><br />
  在 macOS 與 Linux 上以 ~0.5 秒啟動 Debian 13 microVM：fail-closed 獨立網路、專屬瀏覽器、零主機存取。
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="遙測：選擇性啟用（預設關閉）" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <b>繁體中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">下載</a> · <a href="https://docs.anclav.sh/">文件</a> · <a href="https://anclav.sh/privacy/">隔離瀏覽器</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">方案比較</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">官網</a></strong>
</p>

## 功能特色

<table>
<tr>
<td width="50%" valign="middle">

### 一個代理，一台機器。

每個設定檔都在約 \~0.5 秒內啟動專屬的 Debian 13 microVM，可在單一裝置上同時並行多組環境。

- **約 \~0.5 秒冷啟動。** 每個設定檔於 Apple Silicon 或 Linux KVM 上執行獨立的 Linux 核心。
- **每個設定檔僅約 \~79 MiB。** 寫時複製（copy-on-write）磁碟與 16 KiB 即時記憶體回收，讓五台 VM 同時執行依然輕巧。
- **加密且可還原。** AES-256 磁碟加密，一鍵建立快照與複製設定檔。

[深入瞭解 →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="anclav 動態示範：篩選設定檔、開啟工作區，並檢視配備 4 核心、4 GB 記憶體與 AES-256 磁碟加密的系統面板" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 每台 VM 獨立網路，零外洩。

支援 WireGuard、SOCKS5、SSH、HTTP、Tor 或離線模式。連線中斷時立即停止所有流量，絕不回退至主機網路。

- **每台 VM 專屬出口。** 獨立配置 WireGuard、SOCKS5、SSH、HTTP、Tor 或離線路由，並搭配私密 DNS。
- **嚴格 fail-closed 機制。** 只要出口斷線，對外流量立即中止，零主機回退。

[深入瞭解 →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="anclav 網路動態示範：透過快速代理套用法蘭克福 SOCKS5、驗證零外洩 fail-closed 隔離、斷線時以 0 B 主機回退停止流量，並乾淨恢復連線" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 登入一次，全程在 VM 內運作。

內建 Camoufox 瀏覽器直接透過設定檔專屬網路執行，讓訂閱制帳號可直接登入使用，無需額外支付 API 費用。

- **訂閱制登入。** Claude、ChatGPT、Cursor 等服務皆可透過設定檔內的瀏覽器完成登入。
- **密碼庫與 2FA 自動填入。** 密碼與 TOTP 驗證碼安全保存在主機端，一鍵即可自動填入。
- **每個設定檔具備獨立識別資訊。** 每個設定檔皆擁有獨立的硬體識別、字型與網路出口。

[深入瞭解 →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="anclav 隔離瀏覽器動態示範：執行 Camoufox 並從僅存於主機的 Vault 彈出視窗複製即時 2FA TOTP 驗證碼" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 保留慣用編輯器，完整隔離每個代理。

直接連接 Orca、T3 Code、VS Code、Claude Desktop 或任意 SSH 用戶端，同時讓代理在專屬的 microVM 內執行。

- **vsock SSH，0 個開放連接埠。** 自動寫入 \~/.ssh/config，無需監聽任何 TCP socket。
- **雙向 BLAKE3 同步。** 程式碼變更在毫秒內完成同步，不直接掛載主機目錄。
- **高風險變更攔截審查。** `.git/hooks`、`.mcp.json` 與編輯器任務變更會先暫停並等待您的審查。

支援 Orca · T3 Code · VS Code · Claude Desktop · herdr · 任意 SSH 用戶端

[深入瞭解 →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="anclav Control Hub 動態示範：透過 virtio-vsock 在本機編輯器開啟隔離專案" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="anclav Projects 動態示範：展開已同步的儲存庫並檢視被攔截的 .git/hooks 差異內容" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 將繁重工作移交給伺服器。

在任意 Linux VPS 上 24/7 全天候執行設定檔：具備 KVM 時啟動完整 microVM，無 KVM 時亦可啟用 Direct 模式。

- **KVM microVM。** 同樣的隔離設定檔，直接執行於您的遠端伺服器上。
- **Direct VPS。** 沒有 KVM？一台 VPS 即可作為一個完整設定檔，內含瀏覽器、連接埠管理與請求日誌。
- **精簡用戶端（Thin client）。** 無需下載本機映像檔即可運作。

[深入瞭解 →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="anclav 遠端伺服器動態示範：顯示 eu-arm-01 KVM microVM 與 ch-vps-02 Direct VPS、展開 KVM 主機並執行健康檢查" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 雙向 MCP：操作 anclav 並呼叫主機工具。

既可讓代理從外部控制 `anclav`，也能讓隔離中的 VM 安全呼叫白名單內的主機工具鏈。

- **`anclav mcp`（主機 → VM）。** 透過本機 stdio MCP 連接 Claude Code、Codex 或 Antigravity（橫跨本機、KVM 與 Direct VPS 的 7 個工具），支援選擇性啟用的 Camoufox 瀏覽器控制與 `Stop agent`，亦可用 CLI 腳本操作相同的設定檔。
- **`computer-tools` MCP Bridge（`rmcp v3`，VM → 主機）。** 在 macOS Seatbelt / Linux bubblewrap 沙盒中的專案複本上執行白名單 Xcode / `swift`、Blender、`cargo`、`node` 或 `python3`，搭配精簡 UI 確認卡片（**每次詢問 / 僅限本次工作階段 / 永遠允許**），建置腳本異動時自動重設。

[深入瞭解 →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="anclav 動態示範：在瀏覽器設定中啟用允許 AI 代理控制、開啟顯示 Agent active 的 Camoufox，並點擊 Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="anclav computer-tools MCP Bridge 確認卡片示範：審查來自 microVM 的沙盒化主機工具呼叫，並提供每次詢問、僅限本次工作階段與永遠允許選項" width="100%" /></picture></a>
</td>
</tr>
</table>

**同時內建以下能力：**

- **[三種內建範本](https://anclav.sh/privacy/)**：自由切換 `AI Agent`、`Private Browser` 與 `Clean Linux`（零 AI 工具、零瀏覽器，並可選用離線模式）。
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**：在設定檔之間乾淨轉移瀏覽器工作階段與 Cookie，完全不觸碰主機瀏覽器設定檔。
- **[加密 `.anclav` 封裝檔](https://docs.anclav.sh/cli-reference/)**：以串流 Argon2id + XChaCha20-Poly1305 封存格式匯出並還原完整設定檔。
- **[隔離檢測與就緒驗證（`anclav probe`、`anclav ready`）](https://docs.anclav.sh/security-model/)**：`anclav probe` 可在客體環境內離線檢查 27 項隔離事實，`anclav probe <id> --reputation` 透過設定檔出口檢查出口 IP、國別與 IP 信譽，`anclav ready <id>` 則執行端對端就緒檢查。
- **[Ed25519 簽章自動更新](https://anclav.sh/download/)**：內建經簽章驗證的 macOS `.app` 與 Linux `.AppImage` 更新機制，更新期間執行中的 VM 不會中斷。
- **[雙向 MCP（`anclav mcp` 與 `computer-tools`）](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** 與 **[代理設定指南（`/agent.md`）](https://anclav.sh/agent.md)**：提供 7 個主機 stdio 工具（`anclav mcp`，無敏感資訊存取權、無刪除工具、搭配 `Stop agent` 的選擇性瀏覽器控制）、即時 `computer-tools` MCP Bridge（`rmcp v3`、系統沙盒、逐工具核准規則），以及可供機器讀取的單一提示安裝與驗證手冊。
- **[選擇性遙測與免 Root 權限](https://anclav.sh/privacy-policy/)**：嚴格採用 opt-in（預設關閉），開啟前提供即時 JSON 預覽，零 IP / 個人識別資訊 / 程式碼 / 路徑 / 金鑰，遵循 `DO_NOT_TRACK` 與 `ANCLAV_NO_TELEMETRY`，錯誤回報僅於手動點擊時送出並可先預覽與編輯；無需註冊帳號，免 `sudo`。

---

## 支援您慣用的編輯器與代理

支援 7 款 IDE 一鍵 SSH 開啟資料夾、8 款 AI 管理器引導式 SSH 設定、內建 Claude Code、Codex 與 OpenCode 的 `CLI | Desktop` 切換器，以及 7 個內建 CLI 代理工具（亦可於 Debian 13 內執行任意 SSH / CLI 代理）。

<p>
  <strong>一鍵 SSH 開啟 IDE：</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI 管理器（引導式 SSH）：</strong><br />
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
  <strong>VM 內建 7 個 CLI 代理工具（另提供 Claude Code、Codex 與 OpenCode 的 <code>CLI | Desktop</code> 切換器）：</strong><br />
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

## 安裝方式

支援 **macOS 15+（Apple Silicon）** 與 **Linux（透過 KVM 支援 `x86_64` 與 `arm64`）**。

- **[前往 anclav.sh/download 下載](https://anclav.sh/download/)**（提供 macOS `.dmg`、Linux `.AppImage` / `.deb` / CLI 壓縮包；內建 Ed25519 簽章自動更新支援 macOS `.app` 與 Linux `.AppImage`，更新時執行中的 VM 不會停止），或直接從 **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** 取得安裝檔案：

```bash
# 通用單行安裝指令（macOS 與 Linux，桌面應用程式 + CLI，含 SHA-256 驗證）
curl -fsSL https://anclav.sh/install.sh | sh

# 僅安裝 CLI 單行指令（Linux）
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS 透過 Homebrew 安裝（Homebrew 7+，桌面應用程式 + CLI）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# macOS 透過 Homebrew 僅安裝 CLI
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS：** 目前版本尚未簽署。透過 `.dmg` 或 Homebrew 安裝後，請執行一次 `xattr -dr com.apple.quarantine /Applications/anclav.app`（或使用上方的 `curl` 安裝腳本，會自動清除隔離屬性）。

```bash
# 快速開始
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### 雙向 MCP：`anclav mcp` 與主機工具橋接

**1. `anclav mcp`（從外部操作 anclav）：** 在 `Settings -> Integrations` 中啟用主機端 `anclav mcp` 伺服器，加入任意本機 MCP 用戶端（支援 Claude Code、Codex、Antigravity、Orca、T3 Code、VS Code 與 Claude Desktop），或直接將代理指向 **[anclav.sh/agent.md](https://anclav.sh/agent.md)** 完成單一提示安裝與設定：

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

僅透過主機 stdio 公開 7 個主機工具（`profiles`、`network`、`modules`、`browser`、`folders`、`servers`、`system`）：不提供刪除操作、零 Vault 敏感資訊或原始 Cookie 存取權，並提供逐設定檔啟用的瀏覽器控制與即時 `Stop agent` 緊急停止開關。

**2. `computer-tools` MCP Bridge（從 VM 內呼叫主機工具）：** 提供即時 `rmcp v3` stdio MCP 伺服器與透明客體 `PATH` 墊片，涵蓋本機 microVM、Remote KVM 與 Direct VPS。隔離中的代理可在主機作業系統沙盒（macOS `seatbelt` / Linux `bubblewrap`）的專案複本上執行白名單 Xcode / `swift`、Blender、`cargo`、`node` 與 `python3`，由精簡 UI 確認卡片（**每次詢問 / 僅限本次工作階段 / 永遠允許**）把關，建置腳本變更時自動重設，並具備系統通知與選單列徽章。

---

## 開發藍圖

- [x] **macOS 15+（Apple Silicon）**：桌面應用程式 + Rust CLI、約 0.5 秒 Debian 13 microVM、smoltcp fail-closed 網路、Camoufox + Vault、BLAKE3 同步、`host-build`、`anclav mcp`
- [x] **Linux 桌面版與 CLI（`x86_64` 與 `arm64`）**：原生 KVM 支援（`.AppImage`、`.deb`、CLI 壓縮包、`curl -fsSL https://anclav.sh/install.sh | sh`）
- [x] **7 個 MCP 工具與 `anclav browser` CLI**：透過 `view.sock` 提供原生 RFB/X11 瀏覽器控制（`isTrusted: true`、零 WebDriver/CDP、逐設定檔選擇性啟用、一鍵 `Stop agent`）
- [x] **遠端 Linux 伺服器 + 精簡用戶端**：透過 KVM microVM（`--mode vm`）或 Direct VPS（`--mode direct`，`1 台 VPS = 1 個設定檔`，支援終端機、檔案總管、`.git/hooks` 隔離審查、瀏覽器、連接埠、處理程序、請求日誌與 `anclav mcp`）在任意 `x86_64` 或 `arm64` Linux VPS 上執行，無需下載本機 VM 映像檔
- [x] **v0.3.9 — Computer Tools MCP Bridge 與 Direct VPS 功能對齊**：即時 `computer-tools` MCP（`rmcp v3`）+ `PATH` 墊片（於 macOS Seatbelt / Linux bubblewrap 沙盒執行 Xcode/`swift`、Blender、`cargo`、`node`、`python3`，搭配精簡 UI 確認卡片）、Direct VPS `x86_64`/`arm64` 對齊 + 一鍵安裝瀏覽器、重新設計的 UI 與流暢即時圖表，以及預設關閉、嚴格採 opt-in 的匿名遙測
- [ ] **v0.4.0 — Windows 桌面版與 CLI**（下一版本）
- [ ] **硬體機密 VM（AMD SEV-SNP / Intel TDX）**（規劃中）
- [ ] **遠端 KVM `127.0.0.1` 連接埠橋接**（本機與 Direct VPS 已支援）（規劃中）
- [ ] **Linux `.rpm` / AUR 套件**（規劃中）

---

## 社群與連結

- **討論區：** 歡迎在 [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) 提問並分享您的設定配置。
- **問題回報與資安通報：** 請透過 [Issues](https://github.com/anclav-dev/anclav/issues) 回報程式錯誤，或參閱 [SECURITY.md](../../SECURITY.md) 私下通報資安漏洞。
- **說明文件：** 完整架構、威脅模型與 CLI 指南請見 [docs.anclav.sh](https://docs.anclav.sh/)。
- **方案比較：** 與 Docker、OrbStack、雲端沙盒及瀏覽器工具的客觀取捨比較，請見 [anclav.sh/comparisons](https://anclav.sh/comparisons/)。
- **Telegram（俄語）：** 俄語頻道位於 [t.me/anclav_sh](https://t.me/anclav_sh)。
- **電子郵件：** [contact@anclav.sh](mailto:contact@anclav.sh)。

---

## 授權條款

anclav 以 [AGPL-3.0-only](../../LICENSE) 授權條款開源釋出。若貴組織有 AGPL-3.0 以外的商業授權需求，請參閱 [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) 與 [anclav.sh/pricing](https://anclav.sh/pricing/)。
