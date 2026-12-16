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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">AI エージェント向けプライベート Linux microVM。</h2>

<p align="center">
  オープンソース。macOS と Linux 上で約 0.5 秒起動の Debian 13 microVM でコーディングエージェントや隔離ブラウザを実行。プロファイルごとの fail-closed ネットワーク、RAM 専用ホスト API キー、ホストマシンへのアクセスはゼロ。
</p>

<h3 align="center"><a href="https://anclav.sh/ja/download/"><ins>anclav をダウンロード</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/ja/privacy/"><ins>隔離ブラウザ</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/ja/"><ins>ドキュメント →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
    <img src="../../.github/assets/hero-banner.png" alt="anclav: AI エージェント向けプライベート Linux ワークスペース（約 0.5 秒 microVM、fail-closed 出口、専用ブラウザ、ホストアクセスゼロ）とデスクトップ画面プレビュー" width="960" />
  </picture>
</p>

## 主な機能

<table>
<tr>
<td width="50%" valign="middle">

### 約 0.5 秒で起動する Debian 13 microVM

各プロファイルが Ed25519 署名済み `arm64`/`x86_64` Debian 13 イメージ（[anclav-dev/anclav-images](https://github.com/anclav-dev/anclav-images)）から、Apple Hypervisor.framework（Apple Silicon）またはネイティブ Linux KVM（`x86_64`・`arm64`）上で独立した Linux 6.12 カーネルを起動。約 79 MiB の copy-on-write 差分、アイドル CPU 0.03%、16 KiB 単位のライブメモリ回収に対応します。

[アーキテクチャ](https://docs.anclav.sh/ja/architecture/) · [比較 →](https://anclav.sh/ja/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="プロファイルを絞り込み、ワークスペースと 4 コア・4 GB RAM・AES-256 暗号化の System ドロワーを確認する anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### プロファイルごとの Fail-Closed ネットワーク

VM ごとに独立したユーザー空間 smoltcp スタックを割り当て。WireGuard、SOCKS5、SSH、HTTP、Tor チェーン、完全オフライン（`--exit none`）に対応し、**Quick proxy** の 1 行貼り付けや保存済みリストから即時切替できます。LAN と IPv6 を遮断し、トンネル切断時は `0 leaks`・ホスト経由 `0 B` で fail-closed 停止します。

[ネットワーク](https://docs.anclav.sh/ja/network-exits/) · [セキュリティモデル →](https://docs.anclav.sh/ja/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy で Frankfurt SOCKS5 を適用し、0 leaks の fail-closed 隔離を確認、切断時にホストフォールバック 0 B で停止してから復旧する anclav ネットワークデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### vsock:22 でいつものエディタをそのまま使用

ローカルの任意のコードエディタやターミナルから、TCP ポートを開けずローカル virtio-vsock 経由で隔離プロジェクトを 1 クリックで開けます。

[エディタと SSH →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="virtio-vsock 経由でローカルエディタから隔離プロジェクトを 1 クリックで開く anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM 専用シークレットと安全な双方向同期

API キーはホストのシークレットストア（デフォルトは `~/.config/anclav/keys` の `0600` キーファイルで新規 macOS でも Keychain プロンプトゼロ。オプションで macOS Keychain、`secret-tool` 経由の Linux Secret Service、1Password `anclav`、Bitwarden `anclav` に対応）に保持され、ゲスト VM の RAM のみに注入されます（ディスク書き込み 0 B）。BLAKE3 双方向同期は `.git/hooks` や `.mcp.json` を自動保留してレビューに回します。

[シークレットストア](https://docs.anclav.sh/ja/secrets-and-proxy/) · [リクエストログ →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="同期リポジトリを展開し、保留された .git/hooks の BLAKE3 レビュー差分を確認する anclav デモ" width="100%" /></picture></a>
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

### MCP 経由で VM とブラウザを制御

7 つのホスト側 MCP ツールと `anclav browser` CLI で隔離プロファイル、ネットワーク出口、モジュール、さらに `view.sock` 経由で内蔵 Camoufox のネイティブ RFB/X11 操作（`isTrusted: true`、WebDriver/CDP ゼロ）を実行。プロファイルごとのオプトインと 1 クリックの `Stop agent` を備えています。

[MCP サーバー](https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp) · [エージェント手順 →](https://anclav.sh/agent.md)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="ブラウザ設定で Allow AI agent control をオンにし、Agent active 表示の Camoufox を開いて Stop agent を押す anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### オフライン host-build と anclav CLI

アプリの全機能を 1 つの Rust CLI で自動化可能。Xcode などのネイティブビルドには、ホスト承認後に `vsock:7003` 経由でオフライン macOS Seatbelt サンドボックスを実行する `host-build` を利用できます。

[CLI リファレンス](https://docs.anclav.sh/ja/cli-reference/) · [Host Build →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="host-build cargo test をコピーし、オフライン Seatbelt 実行用に同期プロジェクトを承認する anclav Host Build Bridge デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### リモート Linux サーバー（KVM・Direct VPS）

`x86_64`・`arm64` のあらゆる Linux VPS に接続可能。`/dev/kvm` 対応ホスト（`--mode vm`）では 1 台上で複数の暗号化 24/7 microVM を実行し、KVM 非対応 VPS では **Direct VPS モード**（`--mode direct`、`1 VPS = 1 プロファイル`）としてホスト RAM の `vault_proxy`（VPS ディスク `0 B`）、ターミナル、ファイル、`.git/hooks` 隔離レビュー、ブラウザ、ポート、プロセス、リクエストログ、`anclav mcp` を利用できます。ローカルイメージ不要の **Thin Client** にも対応します。

[リモートサーバー →](https://docs.anclav.sh/ja/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM と ch-vps-02 Direct VPS を一覧表示し、KVM ホストを展開してヘルスチェックを実行する anclav リモートサーバーデモ" width="100%" /></picture></a>
</td>
</tr>
</table>

**その他の標準機能:**

- **[3 つのプリセット](https://anclav.sh/ja/privacy/)**: `AI Agent`、`Private Browser`、`Clean Linux`（AI ツール・ブラウザなし、オフライン対応）を切り替え可能。
- **[Session Transfer v2](https://docs.anclav.sh/ja/device-persona-and-browser/)**: ホストのブラウザに触れず、プロファイル間で Cookie やセッションを安全に移行。
- **[暗号化 `.anclav` バンドル](https://docs.anclav.sh/ja/cli-reference/)**: Argon2id + XChaCha20-Poly1305 によるストリーミング暗号化バックアップと復元。
- **[隔離チェック & 準備確認 (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/ja/security-model/)**: `anclav probe` はゲスト内の 27 項目のオフライン隔離ファクトを検証し、`anclav probe <id> --reputation` はプロファイル出口経由で出口 IP・国・IP レピュテーションを確認、`anclav ready <id>` はエンドツーエンドの準備チェックを実行します。
- **[Ed25519 署名付き自動アップデータ](https://anclav.sh/ja/download/)**: macOS `.app` と Linux `.AppImage` に組み込まれた署名検証済みアップデート。稼働中の VM を止めずに更新できます。
- **[ホスト MCP ブリッジ (`anclav mcp`)](https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[エージェント向け手順 (`/agent.md`)](https://anclav.sh/agent.md)**: 7 つのホスト stdio ツール（シークレット非公開、削除操作なし、オプトイン + `Stop agent` ブラウザ制御）と、1 プロンプトで導入・検証できる機械可読ガイド。
- **[ゼロテレメトリ & root 不要](https://anclav.sh/ja/privacy-policy/)**: アプリ・CLI ともテレメトリ送信ゼロ、アカウント不要、`sudo` 不要。

---

## いつものエディタ・エージェントと連携

1 クリック SSH 対応 IDE 7 種、ガイド付き SSH 対応 AI マネージャー 8 種、Claude Code・Codex・OpenCode 向けの組み込み `CLI | Desktop` スイッチャー、さらに 7 つの内蔵 CLI ハーネス（および Debian 13 内の任意の SSH / CLI エージェント）に対応。

<p>
  <strong>1 クリック SSH 対応 IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI マネージャー（SSH ガイド）:</strong><br />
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
  <strong>VM 内蔵 7 CLI ハーネス（Claude Code・Codex・OpenCode は <code>CLI | Desktop</code> スイッチャー対応）:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ 任意の SSH / CLI エージェント</kbd>
</p>

---

## インストール

**macOS 15+ (Apple Silicon)** と **Linux（`x86_64`・`arm64`、KVM）** の両方に対応しています。

- **[anclav.sh/ja/download からダウンロード](https://anclav.sh/ja/download/)**（macOS `.dmg`、Linux `.AppImage` / `.deb` / CLI tarball。macOS `.app` と Linux `.AppImage` は稼働中 VM を止めない Ed25519 署名付き自動アップデータ内蔵）または **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** から直接取得:

```bash
# 共通ワンラインインストーラー（macOS・Linux、デスクトップ + CLI、SHA-256 検証付き）
curl -fsSL https://anclav.sh/install.sh | sh

# CLI のみワンラインインストーラー（Linux）
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS Homebrew（Homebrew 7+ 対応、デスクトップ + CLI）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# macOS CLI のみ（Homebrew）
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

### または MCP 経由でエージェントに anclav を設定させる

`Settings -> Integrations` でホスト専用 `anclav mcp` を有効化するか、任意のローカル MCP クライアントに追加してください。**[anclav.sh/agent.md](https://anclav.sh/agent.md)** をエージェントに渡せば 1 プロンプトで導入・検証まで完了できます。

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

ホスト stdio のみで 7 つのツール（`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`）を公開します。削除操作や Vault シークレット・生 Cookie へのアクセスはなく、ブラウザ操作はプロファイルごとのオプトインと即時の `Stop agent` に対応しています。

---

## ロードマップ

- [x] **macOS 15+ (Apple Silicon)**: デスクトップアプリ + Rust CLI、約 0.5 秒 Debian 13 microVM、smoltcp fail-closed、Camoufox + Vault、BLAKE3 同期、`host-build`、`anclav mcp`
- [x] **Linux デスクトップ & CLI（`x86_64`・`arm64`）**: ネイティブ KVM 対応（`.AppImage`、`.deb`、CLI tarball、`curl -fsSL https://anclav.sh/install.sh | sh`）
- [x] **7 つの MCP ツール & `anclav browser` CLI**: `view.sock` 経由のネイティブ RFB/X11 ブラウザ制御（`isTrusted: true`、WebDriver/CDP ゼロ、オプトイン、1 クリック `Stop agent`）
- [x] **リモート Linux サーバー+ Thin Client**: `x86_64`・`arm64` のあらゆる Linux VPS で KVM microVM（`--mode vm`）または Direct VPS（`--mode direct`、`1 VPS = 1 プロファイル`、ホスト RAM `vault_proxy`、VPS ディスク `0 B`、ターミナル、ファイル、`.git/hooks` 隔離、ブラウザ、ポート、プロセス、リクエストログ、`anclav mcp`）をローカルイメージ不要で利用可能
- [ ] **Windows デスクトップ & CLI**（計画中）
- [ ] **ハードウェア機密 VM（AMD SEV-SNP / Intel TDX）**（計画中）
- [ ] **リモート KVM `127.0.0.1` ポートブリッジ**（ローカルおよび Direct VPS では対応済み）（計画中）
- [ ] **Linux `.rpm` / AUR パッケージ**（計画中）

---

## コミュニティとリンク

- **ディスカッション:** 質問や構成共有は [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) へ。
- **Issue とセキュリティ:** バグ報告は [Issues](https://github.com/anclav-dev/anclav/issues)、脆弱性の非公開報告は [SECURITY.md](../../SECURITY.md) を参照。
- **ドキュメント:** アーキテクチャ、脅威モデル、CLI ガイドは [docs.anclav.sh/ja](https://docs.anclav.sh/ja/)。
- **比較:** Docker、OrbStack、クラウドサンドボックスとの客観的な比較は [anclav.sh/ja/comparisons](https://anclav.sh/ja/comparisons/)。
- **Telegram (RU):** ロシア語チャンネル [t.me/anclav_sh](https://t.me/anclav_sh)。
- **メール:** [contact@anclav.sh](mailto:contact@anclav.sh)。

---

## ライセンス

anclav は [AGPL-3.0-only](../../LICENSE) のオープンソースです。AGPL-3.0 外の要件がある企業向け商用ライセンスは [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) および [anclav.sh/ja/pricing](https://anclav.sh/ja/pricing/) をご覧ください。
