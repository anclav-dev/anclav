<p align="center">
  <a href="https://anclav.sh/ru/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: приватные Linux-окружения для ИИ-агентов (microVM за ~0.5 с, fail-closed выходы, свой браузер, ноль доступа к хосту) с живым превью интерфейса" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Приватные Linux microVM для ИИ-агентов.</strong><br />
  Запускайте кодинг-агентов или изолированный браузер за ~0.5 с на macOS и Linux: fail-closed сеть, свой браузер, ноль доступа к хосту.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <img src="https://img.shields.io/badge/telemetry-0%20bytes-16a34a?style=flat" alt="Zero telemetry" />
</p>

<p align="center">
  <a href="../../README.md">English</a> · <b>Русский</b> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/ru/download/">Скачать</a> · <a href="https://docs.anclav.sh/ru/">Документация</a> · <a href="https://anclav.sh/ru/privacy/">Приватный браузер</a> · <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/ru/cli-reference/">CLI</a> · <a href="https://anclav.sh/ru/comparisons/">Сравнения</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/ru/">Сайт</a></strong>
</p>

## Возможности

<table>
<tr>
<td width="50%" valign="middle">

### Один агент. Одна машина.

Каждый профиль запускает свою microVM на Debian 13 примерно за 0.5 с. Несколько штук спокойно работают рядом на одном устройстве.

- **Старт за \~0.5 с.** У каждого профиля своё ядро Linux на Apple Silicon или Linux KVM.
- **\~79 MiB на профиль.** Диски copy-on-write и возврат памяти блоками по 16 KiB: пять VM почти не нагружают систему.
- **Шифрование и откат.** Диски AES-256, снимки и клоны в один клик.

[Подробнее →](https://docs.anclav.sh/ru/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Анимация anclav: фильтрация профилей, открытие рабочей области и шторка System с 4 ядрами, 4 GB RAM и шифрованием диска AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Своя сеть для каждой среды. Ноль утечек.

WireGuard, SOCKS5, SSH, HTTP, Tor или офлайн. При обрыве трафик сразу стоп.

- **Свой выход на каждую VM.** Независимый WireGuard, SOCKS5, SSH, HTTP, Tor или офлайн с приватным DNS.
- **Строгий fail-closed.** При обрыве выхода трафик останавливается без отката на сеть хоста.

[Подробнее →](https://docs.anclav.sh/ru/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Анимация сети anclav: применение Frankfurt SOCKS5 через Quick proxy, проверка fail-closed изоляции с 0 leaks, остановка при обрыве с 0 B через хост и восстановление" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Войдите один раз. Прямо в VM.

Встроенный браузер Camoufox ходит в сеть через выход самого профиля, поэтому вход по подписке работает без оплаты API.

- **Вход по подписке.** Claude, ChatGPT, Cursor и другие сервисы входят через браузер профиля.
- **Сейф и автозаполнение 2FA.** Пароли и TOTP-коды хранятся на хосте и подставляются в один клик.
- **Чистая личность у профиля.** Свои параметры железа, шрифты и выход в сеть у каждого профиля.

[Подробнее →](https://docs.anclav.sh/ru/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/ru/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Анимация изолированного браузера Camoufox в anclav и копирование живого 2FA TOTP-кода из локального Vault" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Оставьте свой редактор. Изолируйте каждого агента.

Подключайте Orca, T3 Code, VS Code, Claude Desktop или любой SSH-клиент, пока агент работает в своей microVM.

- **SSH через vsock, 0 открытых портов.** Сам прописывается в \~/.ssh/config, ни одного слушающего TCP-сокета.
- **Двусторонний синк BLAKE3.** Код синхронизируется за миллисекунды, без прямого монтирования папок хоста.
- **Рискованные правки на паузе.** .git/hooks, .mcp.json и задачи редактора ждут вашей проверки.

Работает с Orca · T3 Code · VS Code · Claude Desktop · herdr · любым SSH-клиентом

[Подробнее →](https://docs.anclav.sh/ru/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Анимация anclav Control Hub: открытие изолированного проекта в локальном редакторе через virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Анимация синхронизации BLAKE3: просмотр диффа задержанного файла .git/hooks перед применением" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Тяжёлую работу отдайте серверу.

Профили работают круглосуточно на любом Linux VPS: полноценные microVM с KVM или режим Direct без него.

- **microVM на KVM.** Те же изолированные профили, только запущены на вашем сервере.
- **Direct VPS.** Нет KVM? Один VPS становится одним профилем с браузером, портами и журналом.
- **Тонкий клиент.** Работает без локального образа.

[Подробнее →](https://docs.anclav.sh/ru/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Анимация удалённых серверов в anclav: сервер eu-arm-01 с KVM microVM и ch-vps-02 в режиме Direct VPS, раскрытие KVM-хоста и проверка готовности" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Пусть агент управляет anclav.

Подключите Claude Code, Codex или Antigravity через локальный MCP или управляйте теми же профилями из CLI.

[Подробнее →](https://docs.anclav.sh/ru/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ru/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Анимация anclav: включение Allow AI agent control в настройках браузера, открытие Camoufox с панелью Agent active и нажатие Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ru/cli-reference/"><picture><source srcset="../../.github/assets/features/cli.webp" type="image/webp"><img src="../../.github/assets/features/cli.png" alt="Анимация Host Build Bridge в anclav: копирование host-build cargo test и одобрение проекта для офлайн-сборки в Seatbelt" width="100%" /></picture></a>
</td>
</tr>
</table>

**Также в комплекте:**

- **[Три встроенных пресета](https://anclav.sh/ru/privacy/)**: `AI Agent`, `Private Browser` и `Clean Linux` (без ИИ-инструментов и браузера, с режимом офлайн).
- **[Session Transfer v2](https://docs.anclav.sh/ru/device-persona-and-browser/)**: перенос кук и сессий между профилями без привязки к основному браузеру хоста.
- **[Зашифрованные архивы `.anclav`](https://docs.anclav.sh/ru/cli-reference/)**: потоковый экспорт и восстановление профилей с Argon2id + XChaCha20-Poly1305.
- **[Проверка изоляции и готовности (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/ru/security-model/)**: `anclav probe` проверяет 27 офлайн-фактов изоляции внутри гостя, `anclav probe <id> --reputation` оценивает IP выхода, страну и репутацию IP через выход профиля, а `anclav ready <id>` выполняет сквозную проверку готовности.
- **[Автообновление с подписью Ed25519](https://anclav.sh/ru/download/)**: встроенные проверенные обновления для macOS `.app` и Linux `.AppImage` без остановки запущенных ВМ.
- **[Хост-мост MCP (`anclav mcp`)](https://docs.anclav.sh/ru/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** и **[Гайд для агентов (`/agent.md`)](https://anclav.sh/agent.md)**: 7 host stdio инструментов (без доступа к секретам, без удаления, opt-in управление браузером с `Stop agent`) плюс машиночитаемая инструкция установки и проверки за 1 промпт.
- **[Ноль телеметрии и без root](https://anclav.sh/ru/privacy-policy/)**: приложение и CLI не отправляют телеметрию, не требуют аккаунта и работают без `sudo`.

---

## Работает с вашими редакторами и агентами

7 IDE с открытием папки по SSH в 1 клик, 8 ИИ-менеджеров с пошаговой настройкой SSH, встроенный переключатель `CLI | Desktop` для Claude Code, Codex и OpenCode и 7 встроенных CLI-харнесов (плюс любые SSH / CLI агенты внутри Debian 13).

<p>
  <strong>IDE (SSH в 1 клик):</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>ИИ-менеджеры (настройка SSH):</strong><br />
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
  <strong>7 встроенных CLI-харнесов внутри ВМ (плюс переключатель <code>CLI | Desktop</code> для Claude Code, Codex и OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ любой SSH / CLI агент</kbd>
</p>

---

## Установка

Доступно для **macOS 15+ (Apple Silicon)** и **Linux (`x86_64` и `arm64` через KVM)**.

- **[Скачать на anclav.sh/ru/download](https://anclav.sh/ru/download/)** (`.dmg` для macOS, `.AppImage` / `.deb` / CLI-архив для Linux; встроенное автообновление с подписью Ed25519 для macOS `.app` и Linux `.AppImage` не останавливает запущенные ВМ) или напрямую в **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Универсальный установщик в одну строку (macOS и Linux, десктоп + CLI, проверка SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Только CLI в одну строку (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew на macOS (Homebrew 7+, десктоп + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask --no-quarantine anclav-dev/tap/anclav

# Только CLI через Homebrew на macOS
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

### Или пусть агент сам настроит anclav через MCP

Включите локальный сервер `anclav mcp` в `Settings -> Integrations` или добавьте конфиг в любой MCP-клиент, либо передайте агенту ссылку **[anclav.sh/agent.md](https://anclav.sh/agent.md)** для установки и настройки за 1 промпт:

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

Сервер открывает 7 host-инструментов (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) только по host stdio: без удаления, без доступа к секретам Vault или сырым кукам и с opt-in управлением браузером и мгновенной кнопкой `Stop agent`.

---

## Дорожная карта

- [x] **macOS 15+ (Apple Silicon)**: приложение + Rust CLI, Debian 13 microVM за ~0.5 с, fail-closed сеть smoltcp, Camoufox + Vault, BLAKE3 sync, `host-build`, `anclav mcp`
- [x] **Linux Desktop и CLI (`x86_64` и `arm64`)**: нативный KVM (`.AppImage`, `.deb`, CLI-архив, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 инструментов MCP и CLI `anclav browser`**: нативный RFB/X11 контроль браузера через `view.sock` (`isTrusted: true`, 0 WebDriver/CDP, opt-in на профиль, `Stop agent` в 1 клик)
- [x] **Удалённые Linux-серверы + Thin Client**: любой Linux VPS (`x86_64` или `arm64`) в режиме KVM microVM (`--mode vm`) или Direct VPS (`--mode direct`, `1 VPS = 1 профиль`, Терминал, Файлы, карантин `.git/hooks`, Браузер, Порты, Процессы, Журнал запросов и `anclav mcp`) без скачивания локального образа
- [ ] **Десктоп-приложение и CLI для Windows** (Запланировано)
- [ ] **Аппаратные конфиденциальные ВМ (AMD SEV-SNP / Intel TDX)** (Запланировано)
- [ ] **Проброс портов `127.0.0.1` для удалённых KVM microVM** (уже работает локально и на Direct VPS) (Запланировано)
- [ ] **Пакеты Linux `.rpm` и AUR** (Запланировано)

---

## Сообщество и ссылки

- **Обсуждения:** задавайте вопросы и делитесь конфигами в [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Баги и безопасность:** создавайте [Issues](https://github.com/anclav-dev/anclav/issues) или сообщайте об уязвимостях через [SECURITY.md](../../SECURITY.md).
- **Документация:** архитектура, модель угроз и CLI-справочник на [docs.anclav.sh/ru](https://docs.anclav.sh/ru/).
- **Сравнения:** честный разбор отличий от Docker, OrbStack, облачных песочниц и браузеров на [anclav.sh/ru/comparisons](https://anclav.sh/ru/comparisons/).
- **Telegram:** русскоязычный канал [t.me/anclav_sh](https://t.me/anclav_sh).
- **Почта:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Лицензия

anclav распространяется под лицензией [AGPL-3.0-only](../../LICENSE). Коммерческая лицензия для компаний доступна в [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) и на [anclav.sh/ru/pricing](https://anclav.sh/ru/pricing/).
