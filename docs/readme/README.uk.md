<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: приватні Linux-середовища для AI-агентів (мікроVM за ~0,5 с, fail-closed виходи, власний браузер, нуль доступу до хоста) з живим превʼю десктопного інтерфейсу" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Приватні Linux microVM для ШІ-агентів.</strong><br />
  Запускайте кодинг-агентів або ізольований браузер за ~0.5 с на macOS, Linux і Windows: fail-closed мережа, власний браузер, нуль доступу до хоста.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Телеметрія: opt-in (вимкнено за замовчуванням)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <b>Українська</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Завантажити</a> · <a href="https://docs.anclav.sh/">Документація</a> · <a href="https://anclav.sh/privacy/">Приватний браузер</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Порівняння</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Сайт</a></strong>
</p>

## Можливості

<table>
<tr>
<td width="50%" valign="middle">

### Власна Linux VM на кожен профіль.

Кожен профіль підіймає власну мікроVM Debian 13 за \~0,5 с. Запускайте кілька поруч на одному пристрої.

- **Холодний старт за \~0,5 с.** Окреме ядро Linux на кожен профіль на macOS, Linux або Windows.
- **\~79 MiB на профіль.** Диски copy-on-write та динамічне повернення RAM сторінками по 16 KiB зберігають пʼять VM легкими.
- **Шифрування та відновлення.** Диски AES-256, знімки та клонування в один клік.

[Докладніше →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Огляд anclav: пʼять ізольованих профілів Linux мікроVM із живими графіками CPU і RAM, фільтрами папок і окремими виходами" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Власна мережа для кожної VM. Нуль витоків.

WireGuard, SOCKS5, SSH, HTTP, Tor або офлайн. Обрив зупиняє трафік без жодного відкату на хост.

- **Виділений вихід для кожної VM.** Незалежний маршрут WireGuard, SOCKS5, SSH, HTTP, Tor або офлайн-режим із приватним DNS.
- **Жорсткий fail-closed.** Якщо вихід падає, вихідний трафік миттєво зупиняється без жодного fallback через хост.

[Докладніше →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Анімоване мережеве демо anclav із підключенням Frankfurt SOCKS5, фіксацією країни, перевіркою якості IP через 6 API і паузою fail-closed при відхиленні" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Увійдіть один раз. Усередині VM.

Вбудований браузер Camoufox працює у власній мережі профілю, тож вхід за підпискою працює без витрат на API.

- **Вхід за підпискою.** Авторизація в Claude, ChatGPT, Cursor та інших сервісах відбувається через браузер профілю.
- **Сейф + автозаповнення 2FA.** Паролі та TOTP-коди залишаються на хості й підставляються в один клік.
- **Чиста ідентичність для кожного профілю.** Окрема апаратна ідентичність, шрифти та вихідний вузол для кожного профілю.

[Докладніше →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Анімоване демо браузера Camoufox в anclav із входом у Claude OAuth через вихід профілю та завершенням авторизації Claude Code у терміналі VM" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Перенесіть важкі задачі на сервер.

Запускайте профілі 24/7 на будь-якому Linux VPS: повноцінні мікроVM із KVM або режим Direct без KVM.

- **KVM-мікроVM.** Кілька ізольованих профілів на одному Linux-сервері з керуванням із того самого вікна.
- **Direct VPS.** Немає KVM? Один Debian/Ubuntu VPS стає одним повноцінним профілем із браузером, портами та журналом запитів.
- **Тонкий клієнт.** Працює без локального образу VM.

[Докладніше →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Порівняння віддалених серверів anclav: сервер Remote KVM із чотирма ізольованими профілями мікроVM поруч із вузлом Direct VPS як одним повноцінним профілем" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Host Tools Bridge і anclav MCP.

Дозвольте ізольованій VM безпечно викликати дозволені інструменти хоста або керуйте `anclav` ззовні від імені агента.

- **`computer-tools` MCP Bridge (`rmcp v3`, VM → хост).** Запускайте дозволені Xcode / `swift`, Blender, `cargo`, `node` або `python3` у пісочниці macOS Seatbelt / Linux bubblewrap на копії проєкту з компактним підтвердженням у UI (**Питати щоразу / Для цієї сесії / Завжди**), яке автоматично скидається при зміні скриптів збірки.
- **`anclav mcp` (хост → VM).** Підключайте Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code або Claude Desktop через локальний stdio MCP (7 інструментів для локальних VM, KVM і Direct VPS) з опційним керуванням браузером Camoufox і кнопкою `Stop agent`, або автоматизуйте ті самі профілі з CLI.

[Докладніше →](https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-tools-bridge-computer-tools-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Анімована картка підтвердження computer-tools MCP Bridge в anclav для перевірки виклику хостового інструмента в пісочниці зсередини мікроVM із кнопками Питати щоразу, Для цієї сесії та Завжди" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Анімоване демо anclav із увімкненням Allow AI agent control у налаштуваннях браузера, відкриттям Camoufox зі статусом Agent active і натисканням Stop agent" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Чому не Docker?

Контейнери ділять одне ядро Linux, відкочуються на мережу хоста й монтують ваш диск напряму. `anclav` запускає окрему ізольовану мікроVM Linux для кожного профілю.

- **Власне ядро та fail-closed вихід.** Окреме ядро Linux (`libkrun` / KVM) і виділений маршрут WireGuard, SOCKS5, HTTP, SSH або Tor із 0 Б витоків DNS.
- **Вбудований OAuth-браузер.** Camoufox працює за виходом профілю — без браузера хоста та крихких налаштувань VNC.
- **Синхронізація BLAKE3 + карантин хуків.** Нативна швидкість `ext4`; `.git/hooks` та `.mcp.json` чекають вашої перевірки при 0 доступу до `~/.ssh`.

[Повне порівняння →](https://anclav.sh/comparisons/)

</td>
<td width="50%">
  <a href="https://anclav.sh/comparisons/"><picture><source srcset="../../.github/assets/features/why-not-docker.webp" type="image/webp"><img src="../../.github/assets/features/why-not-docker.png" alt="Порівняння архітектури контейнерів Docker зі спільним ядром і мережею хоста проти anclav, що запускає ізольовані мікроVM Linux із власними виходами та межею VM" width="100%" /></picture></a>
</td>
</tr>
</table>

**Також у комплекті:**

- **[Три вбудовані пресети](https://anclav.sh/privacy/)**: перемикайтеся між `AI Agent`, `Private Browser` та `Clean Linux` (без AI-інструментів, без браузера, опційний офлайн-режим).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: акуратно переносьте браузерні сесії та файли cookie між профілями, не торкаючись профілів браузера на хості.
- **[Зашифровані архіви `.anclav`](https://docs.anclav.sh/cli-reference/)**: експортуйте та відновлюйте повні профілі як потокові архіви Argon2id + XChaCha20-Poly1305.
- **[Перевірка ізоляції та готовності (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` перевіряє 27 офлайн-показників ізоляції всередині гостя, `anclav probe <id> --reputation` перевіряє вихідну IP-адресу, країну та репутацію IP через вихід профілю, а `anclav ready <id>` запускає наскрізну перевірку готовності.
- **[Автооновлення з підписом Ed25519](https://anclav.sh/download/)**: вбудовані перевірені оновлення для macOS, Linux і Windows, поки запущені VM продовжують роботу.
- **[Двосторонній MCP (`anclav mcp` та `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** і **[Інструкція налаштування для агентів (`/agent.md`)](https://anclav.sh/agent.md)**: 7 локальних stdio-інструментів (без доступу до секретів, без дій видалення, опційне керування браузером із кнопкою `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) для запуску дозволених інструментів хоста в пісочниці ОС (`seatbelt`/`bubblewrap`) із компактною карткою підтвердження, плюс машиночитний гайд для встановлення й перевірки одним промптом.
- **[Опційна телеметрія та нуль root](https://anclav.sh/privacy-policy/)**: виключно opt-in анонімна телеметрія (вимкнена за замовчуванням) із живим попереднім переглядом JSON до увімкнення, нуль IP/PII/коду/шляхів/ключів, підтримка `DO_NOT_TRACK` і `ANCLAV_NO_TELEMETRY`, ручні звіти про помилки лише по кліку з переглядом і редагуванням; без облікового запису та без `sudo`.

---

## Працює з вашими редакторами та агентами

7 IDE із відкриттям SSH-папки в 1 клік, 8 AI-менеджерів із покроковим налаштуванням SSH, вбудований перемикач `CLI | Desktop` для Claude Code, Codex та OpenCode і 7 вбудованих CLI-агентів (плюс будь-який SSH / CLI-агент усередині Debian 13).

<p>
  <strong>IDE з SSH в 1 клік:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI-менеджери (покроковий SSH):</strong><br />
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
  <strong>7 вбудованих CLI-інструментів усередині VM (плюс перемикач <code>CLI | Desktop</code> для Claude Code, Codex та OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ будь-який SSH / CLI-агент</kbd>
</p>

---

## Встановлення

Доступно для **macOS 15+ (Apple Silicon)**, **Linux (`x86_64` і `arm64` через KVM)** та **Windows (`x64` і `ARM64`)**.

- **[Завантажити з anclav.sh/download](https://anclav.sh/download/)** (`.dmg` для macOS, `.AppImage` / `.deb` / tarball CLI для Linux, `.exe` / `.msi` для Windows; вбудоване автооновлення з підписом Ed25519 не зупиняє запущені VM) або завантажте файли напряму з **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Універсальний однорядковий інсталятор (macOS і Linux, десктопний застосунок + CLI, перевіряє SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Однорядковий інсталятор лише CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew на macOS (Homebrew 7+, десктопний застосунок + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew лише CLI на macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** збірки наразі не підписані. Після встановлення через `.dmg` або Homebrew виконайте один раз `xattr -dr com.apple.quarantine /Applications/anclav.app` (або скористайтеся інсталятором `curl` вище, який знімає карантин автоматично).

```bash
# Швидкий старт
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Двосторонній MCP: `anclav mcp` і `computer-tools` MCP Bridge

#### 1. Керування anclav із хоста (`anclav mcp`)

Увімкніть хостовий сервер `anclav mcp` у `Settings -> Integrations`, додайте його до будь-якого локального MCP-клієнта або просто вкажіть агенту **[anclav.sh/agent.md](https://anclav.sh/agent.md)** для встановлення й налаштування одним промптом:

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

Відкриває 7 хостових інструментів (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) виключно через локальний stdio і працює з Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code та Claude Desktop: без дій видалення, з нульовим доступом до секретів Vault чи сирих файлів cookie та з опційним керуванням браузером для кожного профілю і миттєвим перемикачем `Stop agent`.

#### 2. Запуск інструментів хоста зсередини VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) додає прозорі шими у гостьовий `PATH` для локальних мікроVM, віддаленого KVM і Direct VPS, дозволяючи агентам усередині VM запускати дозволені Xcode / `swift`, Blender, `cargo`, `node` і `python3` на вашому компʼютері. Кожен запуск виконується в пісочниці ОС хоста (`seatbelt`/`bubblewrap`) на копії проєкту, показує компактну картку підтвердження (**Питати щоразу** / **Для цієї сесії** / **Завжди**) з автоматичним скиданням після редагування скриптів збірки, а також системні сповіщення та бейдж у рядку меню.

---

## Дорожня карта

- [x] **macOS 15+ (Apple Silicon)**: десктопний застосунок + Rust CLI, мікроVM Debian 13 за ~0,5 с, fail-closed мережа на smoltcp, Camoufox + Vault, синхронізація BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop і CLI (`x86_64` і `arm64`)**: нативна підтримка KVM (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP-інструментів і `anclav browser` CLI**: нативне керування браузером RFB/X11 через `view.sock` (`isTrusted: true`, нуль WebDriver/CDP, окреме увімкнення на профіль, 1 клік `Stop agent`)
- [x] **Віддалені Linux-сервери + тонкий клієнт**: будь-який Linux VPS `x86_64` або `arm64` через KVM-мікроVM (`--mode vm`) чи Direct VPS (`--mode direct`, `1 VPS = 1 профіль`, Термінал, Провідник, карантин `.git/hooks`, Браузер, Порти, Процеси, Журнал запитів і `anclav mcp`) без завантаження локального образу VM
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, паритет Direct VPS і оновлений UI**: `computer-tools` MCP Bridge (`rmcp v3` + шими `PATH` у пісочниці ОС із компактним підтвердженням у UI), паритет Direct VPS `x86_64`/`arm64` + встановлення браузера в 1 клік, оновлений інтерфейс із плавними графіками та виключно opt-in анонімна телеметрія (вимкнена за замовчуванням)
- [x] **Windows Desktop і CLI (`x64` і `ARM64`)**: нативні інсталятори Windows (`.exe` / `.msi`) та CLI поряд із macOS і Linux
- [ ] **Апаратні конфіденційні VM (AMD SEV-SNP / Intel TDX)** (Заплановано)
- [ ] **Міст портів `127.0.0.1` для віддаленого KVM** (вже працює локально та на Direct VPS) (Заплановано)
- [ ] **Linux-пакунки `.rpm` / AUR** (Заплановано)

---

## Спільнота та посилання

- **Обговорення:** ставте запитання й діліться конфігураціями в [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Помилки та безпека:** повідомляйте про баги в [Issues](https://github.com/anclav-dev/anclav/issues) або приватно розкривайте вразливості через [SECURITY.md](../../SECURITY.md).
- **Документація:** повна архітектура, модель загроз і посібники з CLI на [docs.anclav.sh](https://docs.anclav.sh/).
- **Порівняння:** чесний розбір компромісів проти Docker, OrbStack, хмарних пісочниць і браузерних інструментів на [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** російськомовний канал на [t.me/anclav_sh](https://t.me/anclav_sh).
- **Електронна пошта:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Ліцензія

anclav розповсюджується з відкритим кодом під ліцензією [AGPL-3.0-only](../../LICENSE). Комерційне ліцензування для організацій із вимогами поза межами AGPL-3.0 доступне у [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) та на [anclav.sh/pricing](https://anclav.sh/enterprise/).
