<p align="center">
  <a href="https://anclav.sh/ko/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: AI 에이전트를 위한 프라이빗 Linux 워크스페이스(~0.5초 microVM, fail-closed 출구, 전용 브라우저, 호스트 접근 제로) 및 데스크톱 워크스페이스 미리보기" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>AI 에이전트를 위한 프라이빗 Linux microVM.</strong><br />
  macOS 및 Linux에서 ~0.5초 만에 부팅되는 Debian 13 microVM: fail-closed 네트워크, 전용 브라우저, 호스트 접근 제로.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/ko/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="텔레메트리: 옵트인 (기본값 꺼짐)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/ko/download/">다운로드</a> · <a href="https://docs.anclav.sh/ko/">문서</a> · <a href="https://anclav.sh/ko/privacy/">격리 브라우저</a> · <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/ko/cli-reference/">CLI</a> · <a href="https://anclav.sh/ko/comparisons/">비교</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/ko/">웹사이트</a></strong>
</p>

## 주요 기능

<table>
<tr>
<td width="50%" valign="middle">

### 에이전트 하나, 머신 하나.

프로필마다 약 0.5초 만에 전용 Debian 13 microVM이 부팅됩니다. 한 기기에서 여러 개를 나란히 실행하세요.

- **약 0.5초 콜드 부팅.** Apple Silicon이나 Linux KVM에서 프로필마다 별도의 Linux 커널을 씁니다.
- **프로필당 약 79 MiB.** 카피온라이트 디스크와 16 KiB 단위 메모리 회수로 VM 다섯 개도 가볍습니다.
- **암호화, 언제든 복원.** AES-256 디스크 암호화에 스냅샷과 복제도 클릭 한 번이면 됩니다.

[자세히 보기 →](https://docs.anclav.sh/ko/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="프로필 필터에서 워크스페이스를 열고 4코어, 4GB RAM, AES-256 디스크 암호화가 적용된 System 드로어를 확인하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 환경마다 독립 네트워크. 유출 제로.

WireGuard, SOCKS5, SSH, HTTP, Tor 또는 오프라인. 끊기면 즉시 차단.

- **VM별 전용 출구.** WireGuard, SOCKS5, SSH, HTTP, Tor, 오프라인과 전용 DNS를 독립 설정.
- **엄격한 페일클로즈.** 출구가 내려가면 호스트 폴백 없이 트래픽이 즉시 멈춥니다.

[자세히 보기 →](https://docs.anclav.sh/ko/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy로 Frankfurt SOCKS5를 적용하고 0 leaks fail-closed 격리를 검증한 뒤 터널 중단 시 호스트 폴백 0 B로 정지하고 복구하는 anclav 네트워크 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 로그인은 한 번, VM 안에서.

내장 Camoufox 브라우저가 프로필 자체 네트워크로 접속하므로 API 요금 없이 구독 계정으로 로그인할 수 있습니다.

- **구독 계정 로그인.** Claude, ChatGPT, Cursor 등은 프로필 브라우저에서 로그인합니다.
- **Vault와 2FA 자동 입력.** 비밀번호와 TOTP 코드는 호스트에 두고 클릭 한 번으로 입력합니다.
- **프로필마다 깨끗한 신원.** 하드웨어 식별 정보, 글꼴, 네트워크 출구가 프로필마다 따로입니다.

[자세히 보기 →](https://docs.anclav.sh/ko/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ko/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="격리된 Camoufox 브라우저와 호스트 전용 Vault 팝오버에서 실시간 2FA TOTP 코드를 복사하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 익숙한 에디터는 그대로, 모든 에이전트는 격리.

Orca, T3 Code, VS Code, Claude Desktop 또는 아무 SSH 클라이언트로 접속하고, 에이전트는 자기 microVM에서 실행됩니다.

- **vsock SSH, 열린 포트 0.** \~/.ssh/config에 자동 등록되며 대기 중인 TCP 소켓이 하나도 없습니다.
- **BLAKE3 양방향 동기화.** 코드 변경은 밀리초 단위로 동기화되고 호스트 폴더는 직접 마운트하지 않습니다.
- **위험한 변경은 보류.** .git/hooks, .mcp.json, 에디터 작업은 검토를 거쳐야 적용됩니다.

지원: Orca · T3 Code · VS Code · Claude Desktop · herdr · 모든 SSH 클라이언트

[자세히 보기 →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="로컬 virtio-vsock을 통해 로컬 에디터에서 격리 프로젝트를 여는 anclav 컨트롤 허브 데모" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="동기화 저장소를 펼쳐 보류된 .git/hooks의 BLAKE3 리뷰 diff를 확인하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 무거운 작업은 서버로.

어떤 Linux VPS에서든 프로필을 24시간 실행하세요. KVM이 있으면 완전한 microVM, 없으면 Direct 모드로.

- **KVM microVM.** 똑같이 격리된 프로필을 내 서버에서 그대로 실행합니다.
- **Direct VPS.** KVM이 없나요? VPS 한 대가 브라우저, 포트, 저널을 갖춘 프로필 하나가 됩니다.
- **씬 클라이언트.** 로컬 이미지 없이도 동작합니다.

[자세히 보기 →](https://docs.anclav.sh/ko/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM과 ch-vps-02 Direct VPS를 표시하고 KVM 호스트를 펼쳐 상태를 점검하는 anclav 원격 서버 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 양방향 MCP: anclav 제어와 호스트 도구 호출.

외부 에이전트에서 `anclav`를 제어하거나, 격리된 VM 안에서 허용 목록의 호스트 툴체인을 안전하게 호출하세요.

- **`anclav mcp` (호스트 → VM).** 로컬 stdio MCP로 Claude Code, Codex, Antigravity를 연결(로컬·KVM·Direct VPS 전반의 7개 도구)해 옵트인 Camoufox 브라우저 제어와 `Stop agent`를 사용하거나, 같은 프로필을 CLI 스크립트로 다룹니다.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → 호스트).** 허용 목록의 Xcode / `swift`, Blender, `cargo`, `node`, `python3`를 프로젝트 복사본의 macOS Seatbelt / Linux bubblewrap 샌드박스에서 실행하며, 빌드 스크립트 변경 시 자동 초기화되는 간결한 UI 승인 카드(**매번 묻기 / 이 세션 동안 / 항상 허용**)로 제어합니다.

[자세히 보기 →](https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="브라우저 설정에서 Allow AI agent control을 켜고 Agent active 상태의 Camoufox를 열어 Stop agent를 클릭하는 anclav 데모" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="microVM 내부의 샌드박스 호스트 도구 호출을 매번 묻기, 이 세션 동안, 항상 허용으로 승인하는 anclav computer-tools MCP Bridge 승인 카드 데모" width="100%" /></picture></a>
</td>
</tr>
</table>

**기본 포함 기능:**

- **[3가지 내장 프리셋](https://anclav.sh/ko/privacy/)**: `AI Agent`, `Private Browser`, `Clean Linux`(AI 도구 및 브라우저 없음, 오프라인 지원) 전환.
- **[Session Transfer v2](https://docs.anclav.sh/ko/device-persona-and-browser/)**: 호스트 브라우저를 건드리지 않고 프로필 간 쿠키 및 세션을 안전하게 이동.
- **[암호화 `.anclav` 번들](https://docs.anclav.sh/ko/cli-reference/)**: Argon2id + XChaCha20-Poly1305 스트리밍 암호화 백업 및 복원.
- **[격리 진단 및 준비 점검 (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/ko/security-model/)**: `anclav probe`가 게스트 내부의 27개 오프라인 격리 항목을 검증하고, `anclav probe <id> --reputation`이 프로필 출구를 통해 출구 IP·국가·IP 평판을 확인하며, `anclav ready <id>`가 엔드투엔드 준비 상태를 점검합니다.
- **[Ed25519 서명 자동 업데이터](https://anclav.sh/ko/download/)**: macOS `.app` 및 Linux `.AppImage`용 내장 서명 검증 업데이트로, 실행 중인 VM을 중단하지 않고 갱신합니다.
- **[양방향 MCP (`anclav mcp` 및 `computer-tools`)](https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** 및 **[에이전트 설정 가이드 (`/agent.md`)](https://anclav.sh/agent.md)**: 7개 호스트 stdio 도구(`anclav mcp`, 시크릿 접근 없음, 삭제 도구 없음, 옵트인 및 `Stop agent` 브라우저 제어), 실시간 `computer-tools` MCP Bridge(`rmcp v3`, OS 샌드박스, 도구별 승인 규칙)와 1프롬프트 설치·검증용 머신 리더블 가이드.
- **[옵트인 텔레메트리 & root 불필요](https://anclav.sh/ko/privacy-policy/)**: 엄격한 옵트인(기본값 꺼짐)으로 켜기 전 실시간 JSON 미리보기를 제공하며 IP·PII·코드·경로·키는 수집하지 않고 `DO_NOT_TRACK`과 `ANCLAV_NO_TELEMETRY`를 준수합니다. 오류 리포트도 미리보기·편집 후 수동 클릭 시에만 전송되며 계정과 `sudo`가 불필요합니다.

---

## 사용 중인 에디터 및 에이전트와 바로 연동

원클릭 SSH 폴더 열기를 지원하는 7개 IDE, 가이드 SSH 설정 8개 AI 매니저, Claude Code·Codex·OpenCode용 내장 `CLI | Desktop` 스위처, 그리고 7개의 기본 내장 CLI 하네스(및 Debian 13 내부의 모든 SSH / CLI 에이전트).

<p>
  <strong>원클릭 SSH IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI 매니저 (가이드 SSH):</strong><br />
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
  <strong>VM 내부 기본 내장 CLI 하네스 7종 (Claude Code, Codex, OpenCode용 <code>CLI | Desktop</code> 스위처 포함):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ 모든 SSH / CLI 에이전트</kbd>
</p>

---

## 설치

**macOS 15+ (Apple Silicon)** 및 **Linux(`x86_64` 및 `arm64`, KVM)**에서 바로 사용할 수 있습니다.

- **[anclav.sh/ko/download에서 다운로드](https://anclav.sh/ko/download/)**(macOS `.dmg`, Linux `.AppImage` / `.deb` / CLI tarball; macOS `.app` 및 Linux `.AppImage`는 실행 중인 VM을 유지하는 Ed25519 서명 자동 업데이터 내장)하거나 **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**에서 직접 받으세요:

```bash
# 통합 한 줄 설치 스크립트 (macOS 및 Linux, 데스크톱 앱 + CLI, SHA-256 검증)
curl -fsSL https://anclav.sh/install.sh | sh

# CLI 전용 한 줄 설치 스크립트 (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS Homebrew (Homebrew 7+ 지원, 데스크톱 앱 + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# macOS Homebrew CLI만 설치
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** 현재 릴리스는 서명되지 않았습니다. `.dmg` 또는 Homebrew로 설치한 뒤 `xattr -dr com.apple.quarantine /Applications/anclav.app`을 한 번 실행하세요(위의 `curl` 설치 스크립트를 사용하면 격리 속성이 자동으로 해제됩니다).

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### 양방향 MCP: `anclav mcp` 및 호스트 도구 브리지

**1. `anclav mcp` (외부에서 anclav 제어):** `Settings -> Integrations`에서 호스트 전용 `anclav mcp`를 켜거나 로컬 MCP 클라이언트(Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code, Claude Desktop 지원)에 추가하세요. 또는 **[anclav.sh/agent.md](https://anclav.sh/agent.md)**를 에이전트에 전달해 1프롬프트로 설치와 검증을 끝낼 수 있습니다.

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

호스트 stdio 전용으로 7개 도구(`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`)를 노출합니다. 삭제 작업이나 Vault 비밀값·원본 쿠키 접근은 없으며 브라우저 제어는 프로필별 옵트인과 즉시 중단 `Stop agent`를 지원합니다.

**2. `computer-tools` MCP Bridge (VM 내부에서 호스트 도구 호출):** 로컬 microVM, Remote KVM, Direct VPS를 지원하는 실시간 `rmcp v3` stdio MCP 서버와 투명한 게스트 `PATH` 심(shim)을 제공합니다. 격리된 에이전트가 허용 목록의 Xcode / `swift`, Blender, `cargo`, `node`, `python3`를 프로젝트 복사본의 호스트 OS 샌드박스(macOS `seatbelt` / Linux `bubblewrap`)에서 실행하며, 간결한 UI 확인(**매번 묻기 / 이 세션 동안 / 항상 허용**), 빌드 스크립트 수정 시 자동 초기화, OS 알림 및 메뉴 막대 배지로 보호됩니다.

---

## 로드맵

- [x] **macOS 15+ (Apple Silicon)**: 데스크톱 앱 + Rust CLI, ~0.5초 Debian 13 microVM, smoltcp fail-closed, Camoufox + Vault, BLAKE3 동기화, `host-build`, `anclav mcp`
- [x] **Linux 데스크톱 및 CLI (`x86_64` 및 `arm64`)**: 네이티브 KVM 지원 (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7개 MCP 도구 및 `anclav browser` CLI**: `view.sock` 기반 네이티브 RFB/X11 브라우저 제어 (`isTrusted: true`, WebDriver/CDP 제로, 프로필별 옵트인, 원클릭 `Stop agent`)
- [x] **원격 Linux 서버 + Thin Client**: 모든 `x86_64`·`arm64` Linux VPS에서 KVM microVM(`--mode vm`) 또는 Direct VPS(`--mode direct`, `1 VPS = 1 프로필`, 터미널, 탐색기, `.git/hooks` 격리, 브라우저, 포트, 프로세스, 요청 저널, `anclav mcp`)를 로컬 이미지 다운로드 없이 실행
- [x] **v0.3.9 — Computer Tools MCP Bridge 및 Direct VPS 패리티**: 실시간 `computer-tools` MCP(`rmcp v3`) + `PATH` 심(macOS Seatbelt / Linux bubblewrap 샌드박스 내 Xcode/`swift`, Blender, `cargo`, `node`, `python3` 실행 및 간결한 UI 승인 카드), Direct VPS `x86_64`/`arm64` 패리티 + 원클릭 브라우저 설치, 개편된 UI 및 부드러운 실시간 차트, 기본값 꺼짐의 엄격한 옵트인 익명 텔레메트리
- [ ] **v0.4.0 — Windows 데스크톱 및 CLI** (다음 릴리스)
- [ ] **하드웨어 기밀 VM (AMD SEV-SNP / Intel TDX)** (예정)
- [ ] **원격 KVM `127.0.0.1` 포트 브리지** (로컬 및 Direct VPS는 이미 지원) (예정)
- [ ] **Linux `.rpm` / AUR 패키지** (예정)

---

## 커뮤니티 및 링크

- **토론:** [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions)에서 질문하고 설정을 공유하세요.
- **이슈 및 보안:** 버그는 [Issues](https://github.com/anclav-dev/anclav/issues)에 제보하고, 보안 취약점은 [SECURITY.md](../../SECURITY.md)를 통해 비공개로 알려주세요.
- **문서:** 아키텍처, 위협 모델, CLI 가이드는 [docs.anclav.sh/ko](https://docs.anclav.sh/ko/)에서 확인하세요.
- **비교:** Docker, OrbStack, 클라우드 샌드박스와의 비교는 [anclav.sh/ko/comparisons](https://anclav.sh/ko/comparisons/)에 있습니다.
- **Telegram (RU):** 러시아어 채널 [t.me/anclav_sh](https://t.me/anclav_sh)
- **이메일:** [contact@anclav.sh](mailto:contact@anclav.sh)

---

## 라이선스

anclav는 [AGPL-3.0-only](../../LICENSE) 오픈 소스입니다. AGPL-3.0 외 상용 라이선스가 필요한 조직은 [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) 및 [anclav.sh/ko/pricing](https://anclav.sh/ko/pricing/)을 참고하세요.
