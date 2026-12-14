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
  <sub><a href="../../README.md">English</a> · <b>Русский</b> · <a href="README.zh-CN.md">中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a></sub>
</p>

<h2 align="center">Приватные Linux microVM для ИИ-агентов на Mac.</h2>

<p align="center">
  Open source. Запускайте Claude Code, Codex, Cursor, OpenCode или приватный изолированный браузер в Debian 13 microVM за ~0.5 с: своя fail-closed сеть на профиль, ключи только в RAM и ноль доступа к хосту Mac.
</p>

<h3 align="center"><a href="https://anclav.sh/download/"><ins>Скачать anclav</ins></a> &nbsp;·&nbsp; <a href="https://anclav.sh/privacy/"><ins>Приватный браузер</ins></a> &nbsp;·&nbsp; <a href="https://docs.anclav.sh/"><ins>Документация →</ins></a></h3>

<p align="center">
  <picture>
    <source srcset="../../.github/assets/hero-profile.webp" type="image/webp">
    <img src="../../.github/assets/hero-profile.png" alt="Интерфейс профиля (Control Hub) anclav для claude-api: fail-closed выход WireGuard DE, проверки изоляции, синхронизированные проекты, Host build и подключённые модули" width="960" />
  </picture>
</p>

## Возможности

<table>
<tr>
<td width="50%" valign="middle">

### Debian 13 microVM за ~0.5 с

Каждый профиль загружает собственное ядро Linux 6.12 на Apple Hypervisor.framework: дельты APFS CoW ~79 MiB, 0.03% idle CPU и живой возврат RAM страницами по 16 KiB на Apple Silicon M1–M4.

[Архитектура](https://docs.anclav.sh/ru/architecture/) · [Сравнения →](https://anclav.sh/ru/comparisons/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Анимация anclav: фильтрация папки Agents, открытие claude-api и шторка System с 4 ядрами, 4 GB RAM и шифрованием диска AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Fail-closed сеть на каждый профиль

Свой userspace-стек smoltcp на каждую ВМ: WireGuard, SOCKS5, HTTP, цепочки Tor или полный офлайн (`--exit none`). LAN и IPv6 заблокированы; при обрыве туннеля трафик останавливается с 0 B через хост Mac.

[Сеть](https://docs.anclav.sh/ru/network-exits/) · [Модель безопасности →](https://docs.anclav.sh/ru/security-model/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Анимация сети anclav: проверка WireGuard DE, остановка fail-closed при обрыве туннеля с 0 B через хост и восстановление" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Любой редактор через vsock:22

Открывайте изолированные проекты в 1 клик из Cursor, Zed, VS Code, Windsurf, Antigravity или подключайте Claude Desktop, Codex, OpenCode, T3 Code и cmux через локальный virtio-vsock без открытых TCP-портов.

[Редакторы и SSH →](https://docs.anclav.sh/ru/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Анимация anclav Control Hub: выбор редактора или менеджера (Cursor, Zed, VS Code, Windsurf, Antigravity, Claude Desktop, OpenCode, Codex, T3 Code, Orca, herdr, cmux)" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Ключи только в RAM и безопасная синхронизация

API-ключи хранятся в Keychain, 1Password или Bitwarden и загружаются только в RAM гостя (0 B на диске ВМ). Двусторонняя синхронизация BLAKE3 ставит `.git/hooks` и `.mcp.json` в очередь ручного ревью.

[Сейфы ключей](https://docs.anclav.sh/ru/secrets-and-proxy/) · [Журнал запросов →](https://docs.anclav.sh/ru/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Анимация синхронизации BLAKE3: раскрытие web-console и просмотр диффа задержанного файла .git/hooks/post-checkout" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Изолированный браузер и аппаратная идентичность

Проходите OAuth-логин или работайте в изолированном Camoufox внутри сети того же профиля, с чистой аппаратной идентичностью ВМ (`MIDR_EL1`, ISO шрифтов ОС, часовой пояс/локаль) и локальным Vault + TOTP на XChaCha20.

[Приватный браузер](https://anclav.sh/ru/privacy/) · [Документация →](https://docs.anclav.sh/ru/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ru/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Анимация изолированного браузера Camoufox в anclav и копирование живого 2FA TOTP-кода из локального Vault" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Офлайн host-build и CLI anclav

Всё, что есть в десктоп-приложении, доступно в одном Rust CLI. Нужна сборка под Xcode или macOS? `host-build` собирает проект в офлайн-песочнице macOS Seatbelt через `vsock:7003` после подтверждения на хосте.

[Справочник CLI](https://docs.anclav.sh/ru/cli-reference/) · [Host Build →](https://docs.anclav.sh/ru/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="Анимация Host Build Bridge в anclav: копирование host-build cargo test и одобрение web-console для офлайн-сборки в Seatbelt" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Удалённые KVM-серверы 24/7 (Beta)

Запускайте профили круглосуточно на собственных Linux KVM-серверах (ядро >= 6.15) с шифрованием AES-256 и автозапуском через systemd из того же интерфейса и CLI.

[Удалённые серверы →](https://docs.anclav.sh/ru/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Анимация Remote KVM Servers в anclav: раскрытие сервера ch-arm-02 на Linux 6.15.2-arm64 с gocryptfs и проверка готовности" width="100%" /></picture></a>
</td>
</tr>
</table>

**Также в комплекте:**

- **[Три встроенных пресета](https://anclav.sh/ru/privacy/)**: `AI Agent`, `Private Browser` и `Clean Linux` (без ИИ-инструментов и браузера, с режимом офлайн).
- **[Session Transfer v2](https://docs.anclav.sh/ru/device-persona-and-browser/)**: перенос кук и сессий между профилями без привязки к основному браузеру хоста.
- **[Зашифрованные архивы `.anclav`](https://docs.anclav.sh/ru/cli-reference/)**: потоковый экспорт и восстановление профилей с Argon2id + XChaCha20-Poly1305.
- **[Проверка изоляции (`anclav probe`)](https://docs.anclav.sh/ru/security-model/)**: 20 автоматических проверок выхода, DNS, IPv6, LAN и отсутствия утечек хоста.
- **[Хост-мост MCP (`anclav mcp`)](https://docs.anclav.sh/ru/ssh-and-workspaces/)** и **[Гайд для агентов (`/agent.md`)](https://anclav.sh/agent.md)**: компактный host stdio MCP-сервер (без доступа к секретам и без удаления) плюс машиночитаемая инструкция для установки и проверки `anclav` за 1 промпт из Codex, Antigravity, Cursor или Claude.
- **[Ноль телеметрии и без root](https://anclav.sh/ru/privacy-policy/)**: приложение и CLI не отправляют телеметрию, не требуют аккаунта и работают без `sudo`.

---

## Работает с вашими редакторами и агентами

7 IDE с открытием папки по SSH в 1 клик, 8 ИИ-менеджеров с пошаговой настройкой SSH и любые CLI-агенты внутри Debian 13.

<p>
  <strong>IDE (SSH в 1 клик):</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>ИИ-менеджеры (настройка SSH):</strong><br />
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
  <strong>CLI-агенты внутри ВМ:</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi" width="16" valign="middle" /></picture> Kimi</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot" width="16" valign="middle" /></picture> GitHub Copilot</kbd></a> &nbsp;
  <kbd>+ любой SSH / CLI агент</kbd>
</p>

---

## Установка

macOS 15+ (Apple Silicon) уже сейчас · Linux x86_64 и arm64 (`.deb`, `.rpm`, `AUR`, `AppImage` через KVM) следующим релизом.

- **[Скачать на anclav.sh/ru/download](https://anclav.sh/ru/download/)** или установить через Homebrew:

```bash
# Установка в одну строку (десктоп + CLI, проверка SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Homebrew (с учётом Homebrew 7+, десктоп + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app

# Только CLI (без десктопного приложения)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav

# Обновление позже через Homebrew
brew upgrade --cask anclav && xattr -dr com.apple.quarantine /Applications/anclav.app
```

```bash
# Quick start
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav probe work
anclav ssh work
```

### Или пусть агент сам настроит anclav через MCP

Подключите локальный сервер `anclav mcp` в 1 клик для Cursor или Claude Desktop (`Settings -> Integrations & Labs`), либо добавьте его в любой MCP-клиент и опишите агенту нужные профили, прокси и модули:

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

Сервер открывает 6 безопасных host-инструментов (`profiles`, `network`, `modules`, `folders`, `servers`, `system`) только по host stdio: без удаления и без доступа к секретам Vault или кукам.

---

## Дорожная карта

- [x] **macOS 15+ (Apple Silicon)**: приложение + Rust CLI, Debian 13 microVM за ~0.5 с, fail-closed сеть smoltcp, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Удалённые серверы Linux KVM (Beta)**: круглосуточные профили 24/7 на Linux KVM >= 6.15 с шифрованием диска
- [ ] **Linux Desktop и CLI (Далее)**: нативный KVM на `x86_64` и `arm64` в форматах `.deb`, `.rpm`, `AUR` и `AppImage`

---

## Сообщество и ссылки

- **Обсуждения:** задавайте вопросы и делитесь конфигами в [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Баги и безопасность:** создавайте [Issues](https://github.com/anclav-dev/anclav/issues) или сообщайте об уязвимостях через [SECURITY.md](../../SECURITY.md).
- **Документация:** архитектура, модель угроз и CLI-справочник на [docs.anclav.sh/ru](https://docs.anclav.sh/ru/).
- **Сравнения:** честный разбор отличий от Docker, OrbStack, облачных песочниц и браузеров на [anclav.sh/ru/comparisons](https://anclav.sh/ru/comparisons/).

---

## Лицензия

anclav распространяется под лицензией [AGPL-3.0-only](../../LICENSE). Коммерческая лицензия для компаний доступна в [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) и на [anclav.sh/ru/pricing](https://anclav.sh/ru/pricing/).
