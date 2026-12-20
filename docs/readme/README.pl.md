<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: prywatne środowiska Linux dla agentów AI (mikroVM ~0,5 s, wyjścia sieciowe fail-closed, własna przeglądarka, brak dostępu do hosta) z podglądem aplikacji desktopowej" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Prywatne microVM Linux dla agentów AI.</strong><br />
  Uruchamiaj agentów kodujących lub izolowaną przeglądarkę w ~0,5 s na macOS, Linux i Windows: sieć fail-closed, własna przeglądarka, zero dostępu do hosta.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetria: opt-in (domyślnie wyłączona)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <b>Polski</b> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Pobierz</a> · <a href="https://docs.anclav.sh/">Dokumentacja</a> · <a href="https://anclav.sh/privacy/">Prywatna przeglądarka</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Porównania</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Strona</a></strong>
</p>

## Funkcje

<table>
<tr>
<td width="50%" valign="middle">

### Własna VM Linux dla każdego profilu.

Każdy profil uruchamia własną mikroVM z Debianem 13 w \~0,5 s. Uruchamiaj kilka jednocześnie na jednym urządzeniu.

- **Zimny start w \~0,5 s.** Oddzielne jądro Linuksa dla każdego profilu na macOS, Linux lub Windows.
- **\~79 MiB na profil.** Dyski copy-on-write i bieżące odzyskiwanie pamięci RAM w blokach 16 KiB utrzymują lekkość nawet przy pięciu VM.
- **Szyfrowane i odtwarzalne.** Dyski AES-256, migawki i klonowanie jednym kliknięciem.

[Dowiedz się więcej →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Przegląd anclav z pięcioma izolowanymi profilami mikroVM Linux, wykresami CPU i RAM na żywo, filtrami folderów i osobnymi wyjściami sieciowymi" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Własna sieć na każdą VM. Zero wycieków.

WireGuard, SOCKS5, SSH, HTTP, Tor lub tryb offline. Rozłączenie zatrzymuje ruch bez przełączania na sieć hosta.

- **Dedykowane wyjście dla każdej VM.** Niezależna trasa WireGuard, SOCKS5, SSH, HTTP, Tor lub tryb offline z prywatnym DNS.
- **Ścisły tryb fail-closed.** Jeśli wyjście się rozłączy, ruch wychodzący natychmiast staje bez żadnego fallbacku przez hosta.

[Dowiedz się więcej →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Animowane demo sieci anclav ustawiające Frankfurt SOCKS5, blokujące przypięcie kraju, uruchamiające test jakości IP w 6 API i zatrzymujące ruch fail-closed przy odchyleniu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Zaloguj się raz. Wewnątrz VM.

Wbudowana przeglądarka Camoufox działa we własnej sieci profilu, więc logowanie subskrypcyjne działa bez rachunków za API.

- **Logowanie subskrypcyjne.** Claude, ChatGPT, Cursor i inne usługi logują się bezpośrednio w przeglądarce profilu.
- **Sejf + autouzupełnianie 2FA.** Hasła i kody TOTP zostają na hoście i uzupełniają się jednym kliknięciem.
- **Czysta tożsamość na profil.** Oddzielna tożsamość sprzętowa, czcionki i wyjście sieciowe dla każdego profilu.

[Dowiedz się więcej →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Animowane demo przeglądarki Camoufox w anclav z logowaniem Claude OAuth przez wyjście profilu i zakończeniem logowania Claude Code w terminalu VM" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Przenieś ciężkie zadania na serwer.

Uruchamiaj profile 24/7 na dowolnym serwerze Linux VPS: pełne mikroVM z KVM lub tryb Direct bez KVM.

- **MikroVM KVM.** Wiele izolowanych profili na jednym serwerze Linux, zarządzanych z tego samego okna.
- **Direct VPS.** Brak KVM? Jeden serwer VPS Debian/Ubuntu staje się jednym kompletnym profilem z przeglądarką, portami i dziennikiem żądań.
- **Lekki klient.** Działa bez żadnego lokalnego obrazu VM.

[Dowiedz się więcej →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Porównanie zdalnych serwerów anclav: serwer Remote KVM z czterema izolowanymi mikroVM obok węzła Direct VPS działającego jako jeden kompletny profil" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Host Tools Bridge i anclav MCP.

Pozwól izolowanej VM bezpiecznie wywoływać dozwolone narzędzia hosta lub steruj `anclav` z zewnątrz z poziomu agenta.

- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Uruchamiaj dozwolone Xcode / `swift`, Blender, `cargo`, `node` lub `python3` w piaskownicy macOS Seatbelt / Linux bubblewrap na kopii projektu z kompaktowym potwierdzeniem w UI (**Pytaj za każdym razem / Dla tej sesji / Zawsze**), które automatycznie resetuje się przy zmianie skryptów budowania.
- **`anclav mcp` (host → VM).** Podłącz Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code lub Claude Desktop przez lokalny stdio MCP (7 narzędzi dla lokalnych VM, KVM i Direct VPS) z opcjonalnym sterowaniem przeglądarką Camoufox i przyciskiem `Stop agent`, albo automatyzuj te same profile z CLI.

[Dowiedz się więcej →](https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Animowana karta potwierdzenia computer-tools MCP Bridge w anclav weryfikująca wywołanie narzędzia hosta w piaskownicy z wnętrza mikroVM z opcjami Pytaj za każdym razem, Dla tej sesji i Zawsze" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Animowane demo anclav włączające Allow AI agent control w ustawieniach przeglądarki, otwierające Camoufox ze statusem Agent active i klikające Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Dlaczego nie Docker?

Kontenery współdzielą jedno jądro Linuksa, wracają na sieć hosta i montują Twój dysk bezpośrednio. `anclav` uruchamia osobną izolowaną mikroVM Linux dla każdego profilu.

- **Własne jądro i wyjście fail-closed.** Oddzielne jądro Linux (`libkrun` / KVM) oraz dedykowana trasa WireGuard, SOCKS5, HTTP, SSH lub Tor z 0 B wycieków DNS.
- **Wbudowana przeglądarka OAuth.** Camoufox działa za wyjściem sieciowym profilu — bez przeglądarki hosta i kruchych konfiguracji VNC.
- **Synchronizacja BLAKE3 + kwarantanna hooków.** Natywna szybkość `ext4`; `.git/hooks` i `.mcp.json` czekają na Twoją akceptację przy 0 dostępu do `~/.ssh`.

[Pełne porównanie →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://anclav.sh/comparisons/"><picture><source srcset="../../.github/assets/features/why-not-docker.webp" type="image/webp"><img src="../../.github/assets/features/why-not-docker.png" alt="Porównanie architektury kontenerów Docker współdzielących jedno jądro i sieć hosta z anclav uruchamiającym izolowane mikroVM Linux z wyjściami per profil i granicą VM" width="100%" /></picture></a>
</td>
</tr>
</table>

**Ponadto w pakiecie:**

- **[Trzy wbudowane presety](https://anclav.sh/privacy/)**: przełączaj między `AI Agent`, `Private Browser` i `Clean Linux` (zero narzędzi AI, zero przeglądarki, opcjonalny tryb offline).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: przenoś sesje i pliki cookie przeglądarki między profilami bez naruszania profili przeglądarki na hoście.
- **[Szyfrowane archiwa `.anclav`](https://docs.anclav.sh/cli-reference/)**: eksportuj i przywracaj pełne profile jako strumieniowe archiwa Argon2id + XChaCha20-Poly1305.
- **[Test izolacji i gotowości (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` sprawdza 27 lokalnych wskaźników izolacji wewnątrz gościa, `anclav probe <id> --reputation` weryfikuje wyjściowy adres IP, kraj i reputację IP przez wyjście profilu, a `anclav ready <id>` uruchamia pełny test gotowości.
- **[Autoaktualizacja podpisana kluczem Ed25519](https://anclav.sh/download/)**: wbudowane weryfikowane aktualizacje dla macOS, Linux i Windows, które nie przerywają działania uruchomionych VM.
- **[Dwukierunkowy MCP (`anclav mcp` i `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** oraz **[Przewodnik konfiguracji dla agentów (`/agent.md`)](https://anclav.sh/agent.md)**: 7 narzędzi stdio po stronie hosta (bez dostępu do sekretów, bez akcji usuwania, opcjonalne sterowanie przeglądarką z `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) do uruchamiania dozwolonych narzędzi hosta w piaskownicy OS (`seatbelt`/`bubblewrap`) z kompaktową kartą akceptacji oraz instrukcja maszynowa do instalacji i weryfikacji jednym promptem.
- **[Telemetria opt-in i zero roota](https://anclav.sh/privacy-policy/)**: ściśle opcjonalna anonimowa telemetria (domyślnie wyłączona) z podglądem JSON na żywo przed włączeniem, zero IP/PII/kodu/ścieżek/kluczy, pełne poszanowanie `DO_NOT_TRACK` i `ANCLAV_NO_TELEMETRY`, ręczne raporty błędów wysyłane wyłącznie po kliknięciu z możliwością podglądu i edycji; bez konta i bez `sudo`.

---

## Działa z Twoimi edytorami i agentami

7 środowisk IDE z otwieraniem folderu SSH jednym kliknięciem, 8 menedżerów AI z prowadzoną konfiguracją SSH, wbudowany przełącznik `CLI | Desktop` dla Claude Code, Codex i OpenCode oraz 7 wbudowanych środowisk CLI (plus dowolny agent SSH / CLI wewnątrz Debiana 13).

<p>
  <strong>IDE z SSH w 1 kliknięciu:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Menedżery AI (prowadzone SSH):</strong><br />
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
  <strong>7 wbudowanych narzędzi CLI wewnątrz VM (plus przełącznik <code>CLI | Desktop</code> dla Claude Code, Codex i OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ dowolny agent SSH / CLI</kbd>
</p>

---

## Instalacja

Dostępne dla **macOS 15+ (Apple Silicon)**, **Linux (`x86_64` i `arm64` przez KVM)** oraz **Windows (`x64` i `ARM64`)**.

- **[Pobierz z anclav.sh/download](https://anclav.sh/download/)** (`.dmg` dla macOS, `.AppImage` / `.deb` / archiwum CLI dla Linuksa, `.exe` / `.msi` dla Windows; wbudowana autoaktualizacja podpisana kluczem Ed25519 nie przerywa działania aktywnych VM) albo pobierz paczki bezpośrednio z **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Uniwersalny instalator jednowierszowy (macOS i Linux, aplikacja Desktop + CLI, weryfikuje SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Jednowierszowy instalator samego CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew na macOS (Homebrew 7+, aplikacja Desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew samo CLI na macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** bieżące wydania nie są obecnie podpisane. Po instalacji przez `.dmg` lub Homebrew uruchom raz `xattr -dr com.apple.quarantine /Applications/anclav.app` (lub użyj powyższego instalatora `curl`, który usuwa kwarantannę automatycznie).

```bash
# Szybki start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Dwukierunkowy MCP: `anclav mcp` i `computer-tools` MCP Bridge

#### 1. Steruj anclav z hosta (`anclav mcp`)

Włącz serwer `anclav mcp` po stronie hosta w `Settings -> Integrations` albo dodaj go do dowolnego lokalnego klienta MCP, lub wskaż agentowi bezpośrednio **[anclav.sh/agent.md](https://anclav.sh/agent.md)**, aby zainstalował i skonfigurował wszystko w 1 prompcie:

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

Udostępnia 7 narzędzi hosta (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) wyłącznie po lokalnym stdio i działa z Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code oraz Claude Desktop: bez akcji usuwania, bez dostępu do sekretów w Vault ani surowych plików cookie, z opcjonalnym sterowaniem przeglądarką per profil i natychmiastowym wyłącznikiem `Stop agent`.

#### 2. Uruchamiaj narzędzia hosta z wnętrza VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) dostarcza przezroczyste shimy w `PATH` gościa dla lokalnych mikroVM, zdalnego KVM i Direct VPS, dzięki czemu agenty wewnątrz VM mogą wywoływać dozwolone narzędzia Xcode / `swift`, Blender, `cargo`, `node` i `python3` na Twoim komputerze. Każde wywołanie działa w piaskownicy systemu hosta (`seatbelt`/`bubblewrap`) na kopii projektu, wyświetla kompaktową kartę zatwierdzania (**Pytaj za każdym razem** / **Dla tej sesji** / **Zawsze**) z automatycznym resetem po edycji skryptów budowania, a także powiadomienia systemowe i znacznik na pasku menu.

---

## Plan rozwoju

- [x] **macOS 15+ (Apple Silicon)**: aplikacja desktopowa + CLI w Rust, mikroVM Debian 13 w ~0,5 s, sieć fail-closed na smoltcp, Camoufox + Vault, synchronizacja BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop i CLI (`x86_64` i `arm64`)**: natywne wsparcie KVM (`.AppImage`, `.deb`, archiwum CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 narzędzi MCP i CLI `anclav browser`**: natywne sterowanie przeglądarką RFB/X11 przez `view.sock` (`isTrusted: true`, zero WebDriver/CDP, włączane osobno dla profilu, 1 kliknięcie `Stop agent`)
- [x] **Zdalne serwery Linux + lekki klient**: dowolny serwer Linux VPS `x86_64` lub `arm64` przez mikroVM KVM (`--mode vm`) albo Direct VPS (`--mode direct`, `1 VPS = 1 profil`, Terminal, Eksplorator, kwarantanna `.git/hooks`, Przeglądarka, Porty, Procesy, Dziennik żądań i `anclav mcp`) bez pobierania lokalnego obrazu VM
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, parytet Direct VPS i odświeżony interfejs**: `computer-tools` MCP Bridge (`rmcp v3` + shimy `PATH` w piaskownicy OS z kompaktowym zatwierdzaniem w UI), parytet Direct VPS `x86_64`/`arm64` + instalacja przeglądarki 1 kliknięciem, przeprojektowane UI z płynnymi wykresami oraz ściśle opcjonalna anonimowa telemetria (domyślnie wyłączona)
- [x] **Windows Desktop i CLI (`x64` i `ARM64`)**: natywne instalatory Windows (`.exe` / `.msi`) oraz CLI obok macOS i Linuksa
- [ ] **Sprzętowe poufne VM (AMD SEV-SNP / Intel TDX)** (Planowane)
- [ ] **Most portów `127.0.0.1` dla zdalnego KVM** (działa już lokalnie i na Direct VPS) (Planowane)
- [ ] **Pakiety Linux `.rpm` / AUR** (Planowane)

---

## Społeczność i linki

- **Dyskusje:** zadawaj pytania i dziel się konfiguracjami w [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Zgłoszenia i bezpieczeństwo:** zgłaszaj błędy w [Issues](https://github.com/anclav-dev/anclav/issues) lub zgłaszaj podatności prywatnie przez [SECURITY.md](../../SECURITY.md).
- **Dokumentacja:** pełna architektura, model zagrożeń i instrukcje CLI na [docs.anclav.sh](https://docs.anclav.sh/).
- **Porównania:** uczciwe zestawienie z Dockerem, OrbStackiem, chmurowymi piaskownicami i narzędziami przeglądarkowymi na [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** kanał rosyjskojęzyczny na [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-mail:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Licencja

anclav to oprogramowanie open source na licencji [AGPL-3.0-only](../../LICENSE). Licencja komercyjna dla organizacji o wymaganiach wykraczających poza AGPL-3.0 jest dostępna w pliku [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) oraz na stronie [anclav.sh/pricing](https://anclav.sh/enterprise/).
