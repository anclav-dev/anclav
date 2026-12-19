<p align="center">
  <a href="https://anclav.sh/ja/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: AI エージェント向けプライベート Linux ワークスペース（約 0.5 秒 microVM、fail-closed 出口、専用ブラウザ、ホストアクセスゼロ）とデスクトップ画面プレビュー" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>AI エージェント向けプライベート Linux microVM。</strong><br />
  macOS と Linux 上で約 0.5 秒起動の Debian 13 microVM：fail-closed ネットワーク、専用ブラウザ、ホストアクセスゼロ。
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/ja/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="テレメトリ: オプトイン（デフォルトでオフ）" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/ja/download/">ダウンロード</a> · <a href="https://docs.anclav.sh/ja/">ドキュメント</a> · <a href="https://anclav.sh/ja/privacy/">隔離ブラウザ</a> · <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/ja/cli-reference/">CLI</a> · <a href="https://anclav.sh/ja/comparisons/">比較</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/ja/">公式サイト</a></strong>
</p>

## 主な機能

<table>
<tr>
<td width="50%" valign="middle">

### エージェントごとに、専用マシン。

プロファイルごとに Debian 13 の microVM が約 0.5 秒で起動。1 台のデバイスで複数を同時に動かせます。

- **約 0.5 秒でコールドブート。** Apple Silicon でも Linux KVM でも、プロファイルごとに独立した Linux カーネル。
- **1 プロファイル約 79 MiB。** コピーオンライトのディスクと 16 KiB 単位のメモリ回収で、5 台同時でも軽快です。
- **暗号化して、すぐ戻せる。** AES-256 ディスク暗号化、スナップショットとクローンもワンクリック。

[詳しく見る →](https://docs.anclav.sh/ja/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="プロファイルを絞り込み、ワークスペースと 4 コア・4 GB RAM・AES-256 暗号化の System ドロワーを確認する anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 環境ごとに独立ネットワーク。漏洩ゼロ。

WireGuard、SOCKS5、SSH、HTTP、Tor、オフライン。切断時は即停止。

- **VM ごとに専用出口。** WireGuard、SOCKS5、SSH、HTTP、Tor、オフラインと専用 DNS を独立設定。
- **厳格なフェイルクローズ。** 出口が落ちるとホスト回線へフォールバックせず通信を停止。

[詳しく見る →](https://docs.anclav.sh/ja/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy で Frankfurt SOCKS5 を適用し、0 leaks の fail-closed 隔離を確認、切断時にホストフォールバック 0 B で停止してから復旧する anclav ネットワークデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### ログインは一度、VM の中で。

内蔵の Camoufox ブラウザはプロファイル自身のネットワークを通るので、サブスクリプションのままログインでき API 料金は不要です。

- **サブスクでログイン。** Claude、ChatGPT、Cursor などにプロファイルのブラウザからサインイン。
- **Vault と 2FA 自動入力。** パスワードと TOTP コードはホストに保管され、ワンクリックで入力。
- **プロファイルごとに別の顔。** ハードウェア識別子、フォント、出口をプロファイルごとに分離。

[詳しく見る →](https://docs.anclav.sh/ja/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ja/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Camoufox 隔離ブラウザとホスト専用 Vault ポップオーバーから 2FA TOTP コードをコピーする anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### いつものエディタで、すべてのエージェントを隔離。

Orca、T3 Code、VS Code、Claude Desktop や任意の SSH クライアントで接続し、エージェントは専用の microVM で動かします。

- **vsock SSH、開放ポート 0。** \~/.ssh/config に自動登録され、TCP の待ち受けは一切なし。
- **BLAKE3 双方向同期。** コードの変更はミリ秒で同期。ホストのフォルダは直接マウントしません。
- **危険な変更は保留。** .git/hooks、.mcp.json、エディタのタスクはあなたの確認を待ちます。

対応: Orca · T3 Code · VS Code · Claude Desktop · herdr · 任意の SSH クライアント

[詳しく見る →](https://docs.anclav.sh/ja/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="virtio-vsock 経由でローカルエディタから隔離プロジェクトを 1 クリックで開く anclav デモ" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="同期リポジトリを展開し、保留された .git/hooks の BLAKE3 レビュー差分を確認する anclav デモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 重い作業はサーバーへ。

どの Linux VPS でもプロファイルを 24 時間稼働。KVM があれば完全な microVM、なければ Direct モードで。

- **KVM の microVM。** 同じ隔離プロファイルを、そのままあなたのサーバーで。
- **Direct VPS。** KVM がなくても OK。1 台の VPS がブラウザ、ポート、ジャーナル付きの 1 プロファイルに。
- **シンクライアント。** ローカルイメージ不要。

[詳しく見る →](https://docs.anclav.sh/ja/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM と ch-vps-02 Direct VPS を一覧表示し、KVM ホストを展開してヘルスチェックを実行する anclav リモートサーバーデモ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 双方向 MCP：anclav の操作もホストツールの呼び出しも。

外部からエージェントに `anclav` を操作させることも、隔離された VM 内から許可済みホストツールを安全に呼び出すこともできます。

- **`anclav mcp`（ホスト → VM）。** Claude Code、Codex、Antigravity をローカル stdio MCP で接続（ローカル・KVM・Direct VPS 横断の 7 ツール）。オプトインの Camoufox ブラウザ制御と `Stop agent` に対応し、CLI からも同じプロファイルを操作できます。
- **`computer-tools` MCP Bridge（`rmcp v3`、VM → ホスト）。** 許可リストの Xcode / `swift`、Blender、`cargo`、`node`、`python3` をプロジェクトのコピー上で macOS Seatbelt / Linux bubblewrap サンドボックス実行。コンパクトな UI 確認カード（**毎回確認 / このセッション / 常に許可**）付きで、ビルドスクリプト変更時は自動リセットされます。

[詳しく見る →](https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="ブラウザ設定で Allow AI agent control をオンにし、Agent active 表示の Camoufox を開いて Stop agent を押す anclav デモ" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="microVM 内からのサンドボックス実行ホストツール呼び出しを毎回確認・このセッション・常に許可で承認する anclav computer-tools MCP Bridge の承認カードデモ" width="100%" /></picture></a>
</td>
</tr>
</table>

**その他の標準機能:**

- **[3 つのプリセット](https://anclav.sh/ja/privacy/)**: `AI Agent`、`Private Browser`、`Clean Linux`（AI ツール・ブラウザなし、オフライン対応）を切り替え可能。
- **[Session Transfer v2](https://docs.anclav.sh/ja/device-persona-and-browser/)**: ホストのブラウザに触れず、プロファイル間で Cookie やセッションを安全に移行。
- **[暗号化 `.anclav` バンドル](https://docs.anclav.sh/ja/cli-reference/)**: Argon2id + XChaCha20-Poly1305 によるストリーミング暗号化バックアップと復元。
- **[隔離チェック & 準備確認 (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/ja/security-model/)**: `anclav probe` はゲスト内の 27 項目のオフライン隔離ファクトを検証し、`anclav probe <id> --reputation` はプロファイル出口経由で出口 IP・国・IP レピュテーションを確認、`anclav ready <id>` はエンドツーエンドの準備チェックを実行します。
- **[Ed25519 署名付き自動アップデータ](https://anclav.sh/ja/download/)**: macOS `.app` と Linux `.AppImage` に組み込まれた署名検証済みアップデート。稼働中の VM を止めずに更新できます。
- **[双方向 MCP（`anclav mcp` & `computer-tools`）](https://docs.anclav.sh/ja/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[エージェント向け手順 (`/agent.md`)](https://anclav.sh/agent.md)**: 7 つのホスト stdio ツール（`anclav mcp`、シークレット非公開、削除操作なし、オプトイン + `Stop agent` ブラウザ制御）、ライブ `computer-tools` MCP Bridge（`rmcp v3`、OS サンドボックス、ツール別承認ルール）、および 1 プロンプトで導入・検証できる機械可読ガイド。
- **[オプトイン・テレメトリ & root 不要](https://anclav.sh/ja/privacy-policy/)**: 厳格なオプトイン（デフォルトでオフ）、有効化前のライブ JSON プレビュー、IP・PII・コード・パス・キー送信ゼロ、`DO_NOT_TRACK` と `ANCLAV_NO_TELEMETRY` を尊重、プレビュー・編集可能な手動クリック限定のエラーレポート。アカウントも `sudo` も不要。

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
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# macOS CLI のみ（Homebrew）
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** 現在のリリースは未署名です。`.dmg` または Homebrew でインストールしたあと、`xattr -dr com.apple.quarantine /Applications/anclav.app` を一度実行してください（上の `curl` インストーラーを使えば隔離属性は自動で解除されます）。

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### 双方向 MCP：`anclav mcp` とホストツールブリッジ

**1. `anclav mcp`（外部から anclav を操作）：** `Settings -> Integrations` でホスト専用 `anclav mcp` を有効化するか、任意のローカル MCP クライアント（Claude Code、Codex、Antigravity、Orca、T3 Code、VS Code、Claude Desktop に対応）に追加してください。**[anclav.sh/agent.md](https://anclav.sh/agent.md)** をエージェントに渡せば 1 プロンプトで導入・検証まで完了できます。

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

**2. `computer-tools` MCP Bridge（VM 内からホストツールを呼び出す）：** ローカル microVM、Remote KVM、Direct VPS に対応したライブ `rmcp v3` stdio MCP サーバーと透過的なゲスト `PATH` シム。隔離されたエージェントは許可リストの Xcode / `swift`、Blender、`cargo`、`node`、`python3` をプロジェクトのコピー上でホスト OS サンドボックス（macOS `seatbelt` / Linux `bubblewrap`）実行でき、コンパクトな UI 確認（**毎回確認 / このセッション / 常に許可**）、ビルドスクリプト変更時の自動リセット、OS 通知とメニューバーバッジで管理できます。

---

## ロードマップ

- [x] **macOS 15+ (Apple Silicon)**: デスクトップアプリ + Rust CLI、約 0.5 秒 Debian 13 microVM、smoltcp fail-closed、Camoufox + Vault、BLAKE3 同期、`host-build`、`anclav mcp`
- [x] **Linux デスクトップ & CLI（`x86_64`・`arm64`）**: ネイティブ KVM 対応（`.AppImage`、`.deb`、CLI tarball、`curl -fsSL https://anclav.sh/install.sh | sh`）
- [x] **7 つの MCP ツール & `anclav browser` CLI**: `view.sock` 経由のネイティブ RFB/X11 ブラウザ制御（`isTrusted: true`、WebDriver/CDP ゼロ、オプトイン、1 クリック `Stop agent`）
- [x] **リモート Linux サーバー+ Thin Client**: `x86_64`・`arm64` のあらゆる Linux VPS で KVM microVM（`--mode vm`）または Direct VPS（`--mode direct`、`1 VPS = 1 プロファイル`、ターミナル、エクスプローラー、`.git/hooks` 隔離、ブラウザ、ポート、プロセス、リクエストログ、`anclav mcp`）をローカルイメージ不要で利用可能
- [x] **v0.3.9 — Computer Tools MCP Bridge & Direct VPS パリティ**: ライブ `computer-tools` MCP（`rmcp v3`）+ `PATH` シム（macOS Seatbelt / Linux bubblewrap サンドボックス内で Xcode/`swift`、Blender、`cargo`、`node`、`python3` を実行するコンパクト UI 承認カード付き）、Direct VPS `x86_64`/`arm64` パリティ + 1 クリックブラウザ導入、刷新 UI と滑らかなライブチャート、デフォルトオフ・厳格オプトインの匿名テレメトリ
- [ ] **v0.4.0 — Windows デスクトップ & CLI**（次期リリース）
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
