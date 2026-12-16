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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">AI 에이전트를 위한 프라이빗 Linux microVM.</h2>

<p align="center">
  오픈 소스. macOS 및 Linux에서 ~0.5초 만에 부팅되는 Debian 13 microVM 안에서 코딩 에이전트나 격리 브라우저를 실행하세요. 프로필별 fail-closed 네트워크, RAM 전용 호스트 API 키, 호스트 머신 접근 제로.
</p>

<h3 align="center"><a href="https://anclav.sh/ko/download/"><ins>anclav 다운로드</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/ko/privacy/"><ins>격리 브라우저</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/ko/"><ins>문서 →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
    <img src="../../.github/assets/hero-banner.png" alt="anclav: AI 에이전트를 위한 프라이빗 Linux 워크스페이스(~0.5초 microVM, fail-closed 출구, 전용 브라우저, 호스트 접근 제로) 및 데스크톱 워크스페이스 미리보기" width="960" />
  </picture>
</p>

## 주요 기능

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5초 부팅 Debian 13 microVM

각 프로필이 Ed25519 서명된 `arm64`/`x86_64` Debian 13 이미지([anclav-dev/anclav-images](https://github.com/anclav-dev/anclav-images))로 Apple Hypervisor.framework(Apple Silicon) 또는 네이티브 Linux KVM(`x86_64` 및 `arm64`) 위에서 독립된 Linux 6.12 커널을 부팅합니다. ~79 MiB copy-on-write 델타, 0.03% 유휴 CPU, 실시간 16 KiB RAM 회수를 지원합니다.

[아키텍처](https://docs.anclav.sh/ko/architecture/) · [비교 →](https://anclav.sh/ko/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="프로필 필터에서 워크스페이스를 열고 4코어, 4GB RAM, AES-256 디스크 암호화가 적용된 System 드로어를 확인하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 프로필별 Fail-Closed 네트워크

VM마다 독립된 유저스페이스 smoltcp 스택을 제공합니다. WireGuard, SOCKS5, SSH, HTTP, Tor 체인 또는 완전 오프라인(`--exit none`)을 지원하며 **Quick proxy** 붙여넣기 및 저장 목록으로 즉시 전환할 수 있습니다. LAN과 IPv6를 차단하고 터널이 끊기면 `0 leaks`, 호스트 경유 `0 B`로 fail-closed 정지합니다.

[네트워킹](https://docs.anclav.sh/ko/network-exits/) · [보안 모델 →](https://docs.anclav.sh/ko/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy로 Frankfurt SOCKS5를 적용하고 0 leaks fail-closed 격리를 검증한 뒤 터널 중단 시 호스트 폴백 0 B로 정지하고 복구하는 anclav 네트워크 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### vsock:22로 기존 에디터 그대로 연결

열린 TCP 포트 없이 로컬 virtio-vsock을 통해 사용 중인 로컬 에디터나 터미널에서 격리된 프로젝트를 1클릭으로 엽니다.

[에디터 및 SSH →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="로컬 virtio-vsock을 통해 로컬 에디터에서 격리 프로젝트를 여는 anclav 컨트롤 허브 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM 전용 시크릿과 안전한 양방향 동기화

API 키는 호스트 시크릿 저장소(기본값은 `~/.config/anclav/keys`의 `0600` 키파일로 신규 macOS에서도 Keychain 팝업 제로, 선택적으로 macOS Keychain, `secret-tool` 기반 Linux Secret Service, 1Password `anclav`, Bitwarden `anclav` 지원)에 보관되며 실행 시 게스트 RAM에만 주입됩니다(디스크 0 B). BLAKE3 양방향 동기화는 `.git/hooks`와 `.mcp.json`을 호스트 검토 대기열에 보류합니다.

[시크릿 저장소](https://docs.anclav.sh/ko/secrets-and-proxy/) · [요청 저널 →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="동기화 저장소를 펼쳐 보류된 .git/hooks의 BLAKE3 리뷰 diff를 확인하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 내장 격리 브라우저 및 디바이스 아이덴티티

동일 프로필 출구 네트워크를 타는 내장 Camoufox로 OAuth 로그인이나 프라이빗 브라우징을 수행합니다. VM별 하드웨어 아이덴티티(`MIDR_EL1`, OS 폰트 ISO)와 로컬 XChaCha20 Vault + TOTP를 포함합니다.

[격리 브라우저](https://anclav.sh/ko/privacy/) · [문서 →](https://docs.anclav.sh/ko/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ko/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="격리된 Camoufox 브라우저와 호스트 전용 Vault 팝오버에서 실시간 2FA TOTP 코드를 복사하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP로 VM과 브라우저 제어

7개의 호스트 측 MCP 도구와 `anclav browser` CLI로 격리 프로필, 네트워크 출구, 모듈은 물론 `view.sock` 기반 내장 Camoufox 브라우저의 네이티브 RFB/X11 제어(`isTrusted: true`, WebDriver/CDP 제로)까지 수행합니다. 프로필별 옵트인과 즉시 중단 가능한 `Stop agent` 버튼을 제공합니다.

[MCP 서버](https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp) · [에이전트 가이드 →](https://anclav.sh/agent.md)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="브라우저 설정에서 Allow AI agent control을 켜고 Agent active 상태의 Camoufox를 열어 Stop agent를 클릭하는 anclav 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 오프라인 host-build 및 anclav CLI

데스크톱 앱의 모든 기능을 단일 Rust CLI로 스크립팅할 수 있습니다. 네이티브 Xcode 빌드가 필요하면 `host-build`가 승인 후 `vsock:7003`을 통해 오프라인 macOS Seatbelt 샌드박스에서 실행합니다.

[CLI 레퍼런스](https://docs.anclav.sh/ko/cli-reference/) · [Host Build →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="host-build cargo test를 복사하고 오프라인 Seatbelt 실행을 위해 동기화 프로젝트를 승인하는 anclav Host Build Bridge 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 원격 Linux 서버 (KVM 및 Direct VPS)

모든 `x86_64` 및 `arm64` Linux VPS에 연결합니다. `/dev/kvm`이 있는 호스트(`--mode vm`)는 한 서버에서 여러 암호화 24/7 microVM을 실행하고, KVM이 없는 일반 VPS는 **Direct VPS 모드**(`--mode direct`, `1 VPS = 1 프로필`)로 호스트 RAM `vault_proxy`(VPS 디스크 `0 B`), 터미널, 파일, `.git/hooks` 격리 검토, 브라우저, 포트, 프로세스, 요청 저널 및 `anclav mcp`를 제공합니다. 로컬 이미지 다운로드 없는 **Thin Client**를 지원합니다.

[원격 서버 →](https://docs.anclav.sh/ko/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM과 ch-vps-02 Direct VPS를 표시하고 KVM 호스트를 펼쳐 상태를 점검하는 anclav 원격 서버 데모" width="100%" /></picture></a>
</td>
</tr>
</table>

**기본 포함 기능:**

- **[3가지 내장 프리셋](https://anclav.sh/ko/privacy/)**: `AI Agent`, `Private Browser`, `Clean Linux`(AI 도구 및 브라우저 없음, 오프라인 지원) 전환.
- **[Session Transfer v2](https://docs.anclav.sh/ko/device-persona-and-browser/)**: 호스트 브라우저를 건드리지 않고 프로필 간 쿠키 및 세션을 안전하게 이동.
- **[암호화 `.anclav` 번들](https://docs.anclav.sh/ko/cli-reference/)**: Argon2id + XChaCha20-Poly1305 스트리밍 암호화 백업 및 복원.
- **[격리 진단 및 준비 점검 (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/ko/security-model/)**: `anclav probe`가 게스트 내부의 27개 오프라인 격리 항목을 검증하고, `anclav probe <id> --reputation`이 프로필 출구를 통해 출구 IP·국가·IP 평판을 확인하며, `anclav ready <id>`가 엔드투엔드 준비 상태를 점검합니다.
- **[Ed25519 서명 자동 업데이터](https://anclav.sh/ko/download/)**: macOS `.app` 및 Linux `.AppImage`용 내장 서명 검증 업데이트로, 실행 중인 VM을 중단하지 않고 갱신합니다.
- **[호스트 MCP 브리지 (`anclav mcp`)](https://docs.anclav.sh/ko/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** 및 **[에이전트 설정 가이드 (`/agent.md`)](https://anclav.sh/agent.md)**: 7개 호스트 stdio 도구(시크릿 접근 없음, 삭제 도구 없음, 옵트인 및 `Stop agent` 브라우저 제어)와 1프롬프트 설치·검증용 머신 리더블 가이드.
- **[제로 텔레메트리 & root 불필요](https://anclav.sh/ko/privacy-policy/)**: 앱과 CLI 모두 텔레메트리 없음, 계정 불필요, `sudo` 불필요.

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
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# macOS Homebrew CLI만 설치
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

### 또는 에이전트가 MCP로 anclav를 직접 설정하게 두세요

`Settings -> Integrations`에서 호스트 전용 `anclav mcp`를 켜거나 로컬 MCP 클라이언트에 추가하세요. 또는 **[anclav.sh/agent.md](https://anclav.sh/agent.md)**를 에이전트에 전달해 1프롬프트로 설치와 검증을 끝낼 수 있습니다.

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

---

## 로드맵

- [x] **macOS 15+ (Apple Silicon)**: 데스크톱 앱 + Rust CLI, ~0.5초 Debian 13 microVM, smoltcp fail-closed, Camoufox + Vault, BLAKE3 동기화, `host-build`, `anclav mcp`
- [x] **Linux 데스크톱 및 CLI (`x86_64` 및 `arm64`)**: 네이티브 KVM 지원 (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7개 MCP 도구 및 `anclav browser` CLI**: `view.sock` 기반 네이티브 RFB/X11 브라우저 제어 (`isTrusted: true`, WebDriver/CDP 제로, 프로필별 옵트인, 원클릭 `Stop agent`)
- [x] **원격 Linux 서버 + Thin Client**: 모든 `x86_64`·`arm64` Linux VPS에서 KVM microVM(`--mode vm`) 또는 Direct VPS(`--mode direct`, `1 VPS = 1 프로필`, 호스트 RAM `vault_proxy`, VPS 디스크 `0 B`, 터미널, 파일, `.git/hooks` 격리, 브라우저, 포트, 프로세스, 요청 저널, `anclav mcp`)를 로컬 이미지 다운로드 없이 실행
- [ ] **Windows 데스크톱 및 CLI** (예정)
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
