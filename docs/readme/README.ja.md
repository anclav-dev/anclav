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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">Mac 上の AI エージェント向けプライベート Linux microVM。</h2>

<p align="center">
  オープンソース。Claude Code、Codex、Cursor、OpenCode、または隔離ブラウザを約 0.5 秒起動の Debian 13 microVM で実行。プロファイルごとの fail-closed ネットワーク、RAM 専用 API キー、ホスト Mac へのアクセスはゼロ。
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>anclav をダウンロード</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>隔離ブラウザ</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>ドキュメント →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-profile.webp" type="image/webp">
    <img src="../../.github/assets/hero-profile.png" alt="claude-api プロファイル（Control Hub）の anclav デスクトップ画面：WireGuard DE fail-closed 出口、隔離チェック、同期プロジェクト、Host build、接続モジュールを表示" width="960" />
  </picture>
</p>

## 主な機能

<table>
<tr>
<td width="50%" valign="middle">

### 約 0.5 秒で起動する Debian 13 microVM

各プロファイルが Apple Hypervisor.framework 上で独立した Linux 6.12 カーネルを起動。APFS CoW 差分約 79 MiB、アイドル CPU 0.03%、Apple Silicon M1〜M4 で 16 KiB 単位のライブメモリ回収に対応。

[アーキテクチャ](https://docs.anclav.sh/ja/architecture/) · [比較 →](https://anclav.sh/ja/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Agents フィルタから claude-api を開き、4 コア・4 GB RAM・AES-256 ディスク暗号化の System ドロワーを確認する anclav アニメーションデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### プロファイルごとの Fail-Closed ネットワーク

VM ごとに独立したユーザー空間 smoltcp スタックを割り当て。WireGuard、SOCKS5、HTTP、Tor チェーン、完全オフライン（`--exit none`）に対応し、トンネル切断時はホスト経由 0 B で即時停止します。

[ネットワーク](https://docs.anclav.sh/ja/network-exits/) · [セキュリティモデル →](https://docs.anclav.sh/ja/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="WireGuard DE 出口ロックを検証し、トンネル切断時に 0 B ホストフォールバックで fail-closed 停止してから復旧する anclav ネットワークデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### vsock:22 でいつものエディタをそのまま使用

Cursor、Zed、VS Code、Windsurf、Antigravity から 1 クリック SSH 接続。Claude Desktop、Codex、OpenCode、T3 Code、cmux も TCP ポートを開けずローカル virtio-vsock 経由で接続できます。

[エディタと SSH →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Cursor・Zed・VS Code・Windsurf・Antigravity・Claude Desktop・OpenCode・Codex・T3 Code・Orca・herdr・cmux を切り替える anclav エディタピッカーデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM 専用シークレットと安全な双方向同期

API キーは Keychain、1Password、Bitwarden に保持され、ゲスト VM の RAM のみに注入（ディスク書き込み 0 B）。BLAKE3 双方向同期は `.git/hooks` や `.mcp.json` を自動保留してレビューに回します。

[シークレットストア](https://docs.anclav.sh/ja/secrets-and-proxy/) · [リクエストログ →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="web-console を展開し、保留された .git/hooks/post-checkout の BLAKE3 レビュー差分を確認する anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 内蔵隔離ブラウザとデバイスアイデンティティ

同じプロファイルのネットワーク出口を通る内蔵 Camoufox で OAuth ログインやプライベートブラウジングを実行。VM 固有のハードウェア属性（`MIDR_EL1`、OS フォント ISO）とローカル XChaCha20 Vault + TOTP を搭載。

[隔離ブラウザ](https://anclav.sh/ja/privacy/) · [ドキュメント →](https://docs.anclav.sh/ja/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ja/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Camoufox 隔離ブラウザとホスト専用 Vault ポップオーバーから 2FA TOTP コードをコピーする anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### オフライン host-build と anclav CLI

アプリの全機能を 1 つの Rust CLI で自動化可能。Xcode などのネイティブビルドには、ホスト承認後に `vsock:7003` 経由でオフライン macOS Seatbelt サンドボックスを実行する `host-build` を利用できます。

[CLI リファレンス](https://docs.anclav.sh/ja/cli-reference/) · [Host Build →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="host-build cargo test をコピーし、オフライン Seatbelt 用に web-console を承認する anclav Host Build Bridge デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### リモート 24/7 KVM サーバー (Beta)

Linux KVM（カーネル >= 6.15）サーバー上で AES-256 暗号化ディスクと 24/7 systemd 自動起動に対応したリモートプロファイルを同一アプリ・CLI から管理できます。

[リモートサーバー →](https://docs.anclav.sh/ja/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Linux 6.15.2-arm64 と gocryptfs で動作する ch-arm-02 を展開しヘルスチェックを実行する anclav Remote KVM デモ" width="100%" /></picture></a>
</td>
</tr>
</table>

**その他の標準機能:**

- **[3 つのプリセット](https://anclav.sh/ja/privacy/)**: `AI Agent`、`Private Browser`、`Clean Linux`（AI ツール・ブラウザなし、オフライン対応）を切り替え可能。
- **[Session Transfer v2](https://docs.anclav.sh/ja/device-persona-and-browser/)**: ホストのブラウザに触れず、プロファイル間で Cookie やセッションを安全に移行。
- **[暗号化 `.anclav` バンドル](https://docs.anclav.sh/ja/cli-reference/)**: Argon2id + XChaCha20-Poly1305 によるストリーミング暗号化バックアップと復元。
- **[隔離チェック (`anclav probe`)](https://docs.anclav.sh/ja/security-model/)**: 出口ピン、DNS、IPv6、LAN 遮断、ホスト非露出を 20 項目で自動検証。
- **[ホスト MCP ブリッジ (`anclav mcp`)](https://docs.anclav.sh/ja/ssh-and-workspaces/)** & **[エージェント向け手順 (`/agent.md`)](https://anclav.sh/agent.md)**: シークレット非公開・削除操作なしのホスト側 stdio MCP サーバーと、Codex / Antigravity / Cursor / Claude から 1 プロンプトで導入・検証できるセットアップ手順。
- **[ゼロテレメトリ & root 不要](https://anclav.sh/ja/privacy-policy/)**: アプリ・CLI ともテレメトリ送信ゼロ、アカウント不要、`sudo` 不要。

---

## いつものエディタ・エージェントと連携

1 クリック SSH 対応 IDE 7 種、ガイド付き SSH 対応 AI マネージャー 8 種、さらに Debian 13 内のあらゆる CLI エージェントに対応。

<p>
  <strong>1 クリック SSH 対応 IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI マネージャー（SSH ガイド）:</strong><br />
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
  <strong>VM 内 CLI エージェント:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ 任意の SSH / CLI エージェント</kbd>
</p>

---

## インストール

現在 macOS 15+ (Apple Silicon) に対応 · Linux x86_64 & arm64（`.deb`、`.rpm`、`AUR`、`AppImage`、KVM）を次期提供予定。

- **[anclav.sh/ja/download からダウンロード](https://anclav.sh/ja/download/)** または Homebrew でインストール:

```bash
# ワンラインインストーラー（デスクトップ + CLI、SHA-256 検証付き）
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew（Homebrew 7+ 対応、デスクトップ + CLI）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# CLI のみ（デスクトップアプリなし）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# 後日 Homebrew でアップグレード
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### または MCP 経由でエージェントに anclav を設定させる

Cursor や Claude Desktop からホスト専用 `anclav mcp` を 1 クリック接続（`Settings -> Integrations & Labs`）するか、任意の MCP クライアントに追加するだけで、チャットからプロファイル・プロキシ・モジュールを構成できます。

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

ホスト stdio のみで 6 つの非破壊ツール（`profiles`, `network`, `modules`, `folders`, `servers`, `system`）を公開し、削除操作や Vault シークレット・Cookie へのアクセスは一切ありません。

---

## ロードマップ

- [x] **macOS 15+ (Apple Silicon)**: デスクトップアプリ + Rust CLI、約 0.5 秒 Debian 13 microVM、smoltcp fail-closed、Camoufox + Vault、BLAKE3 同期、`host-build`、`anclav mcp`
- [x] **リモート Linux KVM サーバー (Beta)**: Linux KVM >= 6.15 での 24/7 暗号化実行
- [ ] **Linux デスクトップ & CLI（次期）**: `x86_64`・`arm64` ネイティブ KVM（`.deb`、`.rpm`、`AUR`、`AppImage`）

---

## コミュニティとリンク

- **ディスカッション:** 質問や構成共有は [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) へ。
- **Issue とセキュリティ:** バグ報告は [Issues](https://github.com/anclav-dev/anclav/issues)、脆弱性の非公開報告は [SECURITY.md](../../SECURITY.md) を参照。
- **ドキュメント:** アーキテクチャ、脅威モデル、CLI ガイドは [docs.anclav.sh/ja](https://docs.anclav.sh/ja/)。
- **比較:** Docker、OrbStack、クラウドサンドボックスとの客観的な比較は [anclav.sh/ja/comparisons](https://anclav.sh/ja/comparisons/)。

---

## ライセンス

anclav は [AGPL-3.0-only](../../LICENSE) のオープンソースです。AGPL-3.0 外の要件がある企業向け商用ライセンスは [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) および [anclav.sh/ja/pricing](https://anclav.sh/ja/pricing/) をご覧ください。
