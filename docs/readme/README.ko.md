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
  <sub><a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">Mac의 AI 에이전트를 위한 프라이빗 Linux microVM.</h2>

<p align="center">
  오픈 소스. ~0.5초 만에 부팅되는 Debian 13 microVM 안에서 Claude Code, Codex, Cursor, OpenCode 또는 격리 브라우저를 실행하세요. 프로필별 fail-closed 네트워크, RAM 전용 API 키, 호스트 Mac 접근 제로.
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>anclav 다운로드</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>격리 브라우저</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>문서 →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-profile.webp" type="image/webp">
    <img src="../../.github/assets/hero-profile.png" alt="claude-api 프로필(Control Hub)의 anclav 데스크톱 화면: WireGuard DE fail-closed 출구, 격리 점검, 동기화 프로젝트, Host build, 연결된 모듈 표시" width="960" />
  </picture>
</p>

## 주요 기능

<table>
<tr>
<td width="50%" valign="middle">

### ~0.5초 부팅 Debian 13 microVM

각 프로필이 Apple Hypervisor.framework 위에서 독립된 Linux 6.12 커널을 부팅합니다. ~79 MiB APFS CoW 델타, 0.03% 유휴 CPU, Apple Silicon M1~M4 실시간 16 KiB RAM 회수를 지원합니다.

[아키텍처](https://docs.anclav.sh/ko/architecture/) · [비교 →](https://anclav.sh/ko/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Agents 필터에서 claude-api를 열고 4코어, 4GB RAM, AES-256 디스크 암호화가 적용된 System 드로어를 확인하는 anclav 애니메이션 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 프로필별 Fail-Closed 네트워크

VM마다 독립된 유저스페이스 smoltcp 스택을 제공합니다. WireGuard, SOCKS5, HTTP, Tor 체인 또는 완전 오프라인(`--exit none`)을 지원하며 터널이 끊기면 호스트 경유 0 B로 즉시 차단됩니다.

[네트워킹](https://docs.anclav.sh/ko/network-exits/) · [보안 모델 →](https://docs.anclav.sh/ko/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="WireGuard DE 출구 잠금을 검증하고 터널 중단 시 호스트 우회 0 B로 fail-closed 정지 후 복구하는 anclav 네트워크 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### vsock:22로 기존 에디터 그대로 연결

Cursor, Zed, VS Code, Windsurf, Antigravity에서 원클릭 SSH로 열고, Claude Desktop, Codex, OpenCode, T3 Code, cmux를 열린 TCP 포트 없이 로컬 virtio-vsock으로 연결합니다.

[에디터 및 SSH →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Cursor, Zed, VS Code, Windsurf, Antigravity, Claude Desktop, OpenCode, Codex, T3 Code, Orca, herdr, cmux를 여는 anclav 에디터 선택 메뉴 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### RAM 전용 시크릿과 안전한 양방향 동기화

API 키는 Keychain, 1Password, Bitwarden에 보관되며 실행 시 게스트 RAM에만 주입됩니다(디스크 0 B). BLAKE3 양방향 동기화는 `.git/hooks`와 `.mcp.json`을 호스트 검토 대기열에 보류합니다.

[시크릿 저장소](https://docs.anclav.sh/ko/secrets-and-proxy/) · [요청 저널 →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="web-console을 펼쳐 보류된 .git/hooks/post-checkout의 BLAKE3 리뷰 diff를 확인하는 anclav 데모" width="100%" /></picture></a>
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

### 오프라인 host-build 및 anclav CLI

데스크톱 앱의 모든 기능을 단일 Rust CLI로 스크립팅할 수 있습니다. 네이티브 Xcode 빌드가 필요하면 `host-build`가 승인 후 `vsock:7003`을 통해 오프라인 macOS Seatbelt 샌드박스에서 실행합니다.

[CLI 레퍼런스](https://docs.anclav.sh/ko/cli-reference/) · [Host Build →](https://docs.anclav.sh/ko/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="host-build cargo test를 복사하고 오프라인 Seatbelt 빌드를 위해 web-console을 승인하는 anclav Host Build Bridge 데모" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 원격 24/7 KVM 서버 (Beta)

Linux KVM(커널 >= 6.15) 서버로 프로필을 옮겨 AES-256 암호화 스토리지와 24/7 systemd 자동 시작으로 운영하며 동일한 앱과 CLI에서 관리합니다.

[원격 서버 →](https://docs.anclav.sh/ko/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ko/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Linux 6.15.2-arm64 및 gocryptfs가 실행 중인 ch-arm-02를 펼쳐 상태를 확인하는 anclav Remote KVM 데모" width="100%" /></picture></a>
</td>
</tr>
</table>

**기본 포함 기능:**

- **[3가지 내장 프리셋](https://anclav.sh/ko/privacy/)**: `AI Agent`, `Private Browser`, `Clean Linux`(AI 도구 및 브라우저 없음, 오프라인 지원) 전환.
- **[Session Transfer v2](https://docs.anclav.sh/ko/device-persona-and-browser/)**: 호스트 브라우저를 건드리지 않고 프로필 간 쿠키 및 세션을 안전하게 이동.
- **[암호화 `.anclav` 번들](https://docs.anclav.sh/ko/cli-reference/)**: Argon2id + XChaCha20-Poly1305 스트리밍 암호화 백업 및 복원.
- **[격리 진단 (`anclav probe`)](https://docs.anclav.sh/ko/security-model/)**: 출구 고정, DNS, IPv6, LAN 차단, 호스트 무노출을 20개 항목으로 자동 검증.
- **[호스트 MCP 브리지 (`anclav mcp`)](https://docs.anclav.sh/ko/ssh-and-workspaces/)** 및 **[에이전트 설정 가이드 (`/agent.md`)](https://anclav.sh/agent.md)**: 시크릿 접근 및 삭제 도구가 없는 경량 호스트 stdio MCP 서버와 Codex, Antigravity, Cursor, Claude에서 1프롬프트로 설치·검증하는 자동 설정 문서.
- **[제로 텔레메트리 & root 불필요](https://anclav.sh/ko/privacy-policy/)**: 앱과 CLI 모두 텔레메트리 없음, 계정 불필요, `sudo` 불필요.

---

## 사용 중인 에디터 및 에이전트와 바로 연동

원클릭 SSH 폴더 열기를 지원하는 7개 IDE, 가이드 SSH 설정 8개 AI 매니저, 그리고 Debian 13 내부의 모든 CLI 에이전트.

<p>
  <strong>원클릭 SSH IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI 매니저 (가이드 SSH):</strong><br />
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
  <strong>VM 내부 CLI 에이전트:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ 모든 SSH / CLI 에이전트</kbd>
</p>

---

## 설치

현재 macOS 15+ (Apple Silicon) 지원 · Linux x86_64 및 arm64(`.deb`, `.rpm`, `AUR`, `AppImage`, KVM 기반) 다음 출시 예정.

- **[anclav.sh/ko/download에서 다운로드](https://anclav.sh/ko/download/)** 또는 Homebrew로 설치:

```bash
# 한 줄 설치 스크립트 (데스크톱 앱 + CLI, SHA-256 검증)
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew (Homebrew 7+ 지원, 데스크톱 앱 + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# CLI만 설치 (데스크톱 앱 제외)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# 이후 Homebrew로 업그레이드
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### 또는 에이전트가 MCP로 anclav를 직접 설정하게 두세요

Cursor나 Claude Desktop에서 호스트 전용 `anclav mcp`를 1클릭으로 연결(`Settings -> Integrations & Labs`)하거나 아무 MCP 클라이언트에 추가한 뒤 원하는 프로필, 출구 프록시, 모듈을 요청하세요.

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

호스트 stdio 전용으로 비파괴 도구 6종(`profiles`, `network`, `modules`, `folders`, `servers`, `system`)만 제공하며 삭제 작업이나 Vault 비밀값·쿠키 접근 권한은 전혀 없습니다.

---

## 로드맵

- [x] **macOS 15+ (Apple Silicon)**: 데스크톱 앱 + Rust CLI, ~0.5초 Debian 13 microVM, smoltcp fail-closed, Camoufox + Vault, BLAKE3 동기화, `host-build`, `anclav mcp`
- [x] **원격 Linux KVM 서버 (Beta)**: Linux KVM >= 6.15 기반 24/7 암호화 프로필
- [ ] **Linux 데스크톱 및 CLI (다음)**: `x86_64` 및 `arm64` 네이티브 KVM (`.deb`, `.rpm`, `AUR`, `AppImage`)

---

## 커뮤니티 및 링크

- **토론:** [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions)에서 질문하고 설정을 공유하세요.
- **이슈 및 보안:** 버그는 [Issues](https://github.com/anclav-dev/anclav/issues)에 제보하고, 보안 취약점은 [SECURITY.md](../../SECURITY.md)를 통해 비공개로 알려주세요.
- **문서:** 아키텍처, 위협 모델, CLI 가이드는 [docs.anclav.sh/ko](https://docs.anclav.sh/ko/)에서 확인하세요.
- **비교:** Docker, OrbStack, 클라우드 샌드박스와의 비교는 [anclav.sh/ko/comparisons](https://anclav.sh/ko/comparisons/)에 있습니다.

---

## 라이선스

anclav는 [AGPL-3.0-only](../../LICENSE) 오픈 소스입니다. AGPL-3.0 외 상용 라이선스가 필요한 조직은 [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) 및 [anclav.sh/ko/pricing](https://anclav.sh/ko/pricing/)을 참고하세요.
