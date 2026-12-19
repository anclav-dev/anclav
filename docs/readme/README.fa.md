<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: فضاهای کاری خصوصی Linux برای عامل‌های هوش مصنوعی (microVMهای ~0.5 ثانیه‌ای، خروجی شبکه fail-closed، مرورگر اختصاصی، بدون دسترسی به سیستم میزبان) همراه با پیش‌نمایش زنده دسکتاپ" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>ماشین‌های مجازی سبک و خصوصی Linux برای عامل‌های هوش مصنوعی.</strong><br />
  عامل‌های برنامه‌نویسی یا مرورگر ایزوله را در ~0.5 ثانیه روی macOS و Linux اجرا کنید: شبکه fail-closed، مرورگر اختصاصی و صفر دسترسی به میزبان.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="تله‌متری: اختیاری (به‌صورت پیش‌فرض خاموش)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <b>فارسی</b>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">دانلود</a> · <a href="https://docs.anclav.sh/">مستندات</a> · <a href="https://anclav.sh/privacy/">مرورگر خصوصی</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">مقایسه‌ها</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">وب‌سایت</a></strong>
</p>

## ویژگی‌ها

<table>
<tr>
<td width="50%" valign="middle">

### یک عامل. یک ماشین.

هر پروفایل ظرف \~0.5 ثانیه microVM اختصاصی Debian 13 خود را بوت می‌کند. چندین محیط را هم‌زمان روی یک دستگاه اجرا کنید.

- **بوت سرد \~0.5 ثانیه‌ای.** هسته Linux جداگانه برای هر پروفایل روی Apple Silicon یا Linux KVM.
- **حدود \~79 MiB به ازای هر پروفایل.** دیسک‌های Copy-on-write و بازپس‌گیری زنده حافظه 16 KiB پنج VM را سبک نگه می‌دارد.
- **رمزنگاری‌شده و قابل بازیابی.** دیسک‌های AES-256، اسنپ‌شات و کلون با یک کلیک.

[بیشتر بدانید ←](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="دموی متحرک anclav شامل فیلتر کردن پروفایل‌ها، باز کردن فضای کاری و بررسی بخش سیستم با 4 هسته، 4 GB رم و رمزنگاری دیسک AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### شبکه اختصاصی برای هر VM. صفر نشت.

WireGuard، SOCKS5، SSH، HTTP، Tor یا حالت آفلاین. در صورت قطع خروجی، ترافیک بدون هیچ بازگشتی به میزبان متوقف می‌شود.

- **خروجی اختصاصی برای هر VM.** مسیر مستقل WireGuard، SOCKS5، SSH، HTTP، Tor یا آفلاین با DNS اختصاصی.
- **حالت fail-closed سخت‌گیرانه.** اگر خروجی قطع شود، ترافیک خروجی با صفر بازگشت به شبکه میزبان متوقف می‌شود.

[بیشتر بدانید ←](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="دموی متحرک شبکه anclav که Frankfurt SOCKS5 را از طریق Quick proxy اعمال می‌کند، ایزوله‌سازی fail-closed بدون نشت را بررسی می‌کند، در قطعی با 0 B بازگشت به میزبان متوقف می‌شود و به‌درستی بازیابی می‌شود" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### یک‌بار وارد شوید. درون VM.

مرورگر داخلی Camoufox روی شبکه اختصاصی همان پروفایل اجرا می‌شود، بنابراین ورود با اشتراک بدون هزینه جداگانه API کار می‌کند.

- **ورود با اشتراک.** Claude، ChatGPT، Cursor و سایر سرویس‌ها از طریق مرورگر پروفایل وارد می‌شوند.
- **تکمیل خودکار Vault + 2FA.** گذرواژه‌ها و کدهای TOTP روی میزبان باقی می‌مانند و با یک کلیک پر می‌شوند.
- **هویت مستقل برای هر پروفایل.** هویت سخت‌افزاری، فونت‌ها و خروجی شبکه جداگانه برای هر پروفایل.

[بیشتر بدانید ←](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="دموی متحرک مرورگر ایزوله anclav که Camoufox را اجرا می‌کند و کد زنده 2FA TOTP را از پنجره Vault روی میزبان کپی می‌کند" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### ویرایشگر خود را نگه دارید. هر عامل را ایزوله کنید.

در حالی که عامل درون microVM اختصاصی خود اجرا می‌شود، Orca، T3 Code، VS Code، Claude Desktop یا هر کلاینت SSH را متصل کنید.

- **اتصال vsock SSH، صفر پورت باز.** به‌طور خودکار در \~/.ssh/config ثبت می‌شود و هیچ سوکت TCP شنوده‌ای باز نمی‌کند.
- **همگام‌سازی دوطرفه BLAKE3.** تغییرات کد در چند میلی‌ثانیه بدون مانت مستقیم دیسک میزبان همگام می‌شوند.
- **توقف ویرایش‌های پرخطر.** فایل‌های .git/hooks، .mcp.json و تسک‌های ویرایشگر منتظر بررسی شما می‌مانند.

سازگار با Orca · T3 Code · VS Code · Claude Desktop · herdr · هر کلاینت SSH

[بیشتر بدانید ←](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="دموی متحرک Control Hub در anclav که یک پروژه ایزوله را از طریق virtio-vsock در ویرایشگر محلی باز می‌کند" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="دموی متحرک بخش پروژه‌ها در anclav که مخزن همگام‌شده را باز می‌کند و تغییرات متوقف‌شده .git/hooks را بررسی می‌کند" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### کارهای سنگین را به سرور منتقل کنید.

پروفایل‌ها را به‌صورت ۲۴ ساعته روی هر Linux VPS اجرا کنید: microVMهای کامل با KVM، یا حالت Direct بدون آن.

- **microVMهای KVM.** همان پروفایل‌های ایزوله، فقط روی سرور شما اجرا می‌شوند.
- **حالت Direct VPS.** سرور KVM ندارد؟ یک VPS با مرورگر، پورت‌ها و گزارش درخواست‌ها به یک پروفایل تبدیل می‌شود.
- **کلاینت سبک.** بدون نیاز به دانلود ایمیج محلی VM کار می‌کند.

[بیشتر بدانید ←](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="دموی متحرک سرورهای راه دور anclav که eu-arm-01 برای microVMهای KVM و ch-vps-02 برای Direct VPS را نشان می‌دهد، میزبان KVM را باز می‌کند و بررسی سلامت اجرا می‌کند" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP دوطرفه: کنترل anclav یا اجرای ابزارهای میزبان.

Claude Code، Codex یا Antigravity را از طریق MCP محلی متصل کنید، پروفایل‌ها را با CLI خودکار کنید و به عامل‌های درون VM دسترسی کنترل‌شده به ابزارهای رایانه خود بدهید.

- **`anclav mcp` (میزبان ← VM).** ۷ ابزار سمت میزبان روی microVMهای محلی، KVM راه دور و Direct VPS به همراه کنترل اختیاری Camoufox با دکمه `Stop agent`.
- **پل MCP `computer-tools` (`rmcp v3`، از VM ← میزبان).** ابزارهای مجاز فهرست‌شده مانند Xcode / `swift`، Blender، `cargo`، `node` و `python3` را از درون یک VM ایزوله روی رایانه شما، درون سندباکس سیستم‌عامل میزبان (`seatbelt`/`bubblewrap`) و روی یک کپی از پروژه اجرا می‌کند.
- **کارت تایید فشرده.** بین **هر بار بپرس**، **برای این نشست** یا **همیشه** انتخاب کنید؛ در صورت تغییر اسکریپت‌های بیلد، مجوز به‌طور خودکار بازنشانی می‌شود.

[بیشتر بدانید ←](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="دموی متحرک anclav که گزینه Allow AI agent control را در تنظیمات مرورگر فعال می‌کند، Camoufox را با وضعیت Agent active باز می‌کند و روی Stop agent کلیک می‌کند" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="دموی متحرک پل MCP ابزارهای رایانه anclav با کارت تایید فشرده برای اجرای ابزارهای میزبان در سندباکس سیستم‌عامل روی کپی پروژه" width="100%" /></picture></a>
</td>
</tr>
</table>

**امکانات دیگر موجود در بسته:**

- **[سه پیش‌تنظیم داخلی](https://anclav.sh/privacy/)**: جابه‌جایی بین `AI Agent`، `Private Browser` و `Clean Linux` (بدون ابزار هوش مصنوعی، بدون مرورگر، با حالت آفلاین اختیاری).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: انتقال تمیز نشست‌های مرورگر و کوکی‌ها میان پروفایل‌ها بدون دست زدن به پروفایل‌های مرورگر میزبان.
- **[بسته‌های رمزنگاری‌شده `.anclav`](https://docs.anclav.sh/cli-reference/)**: خروجی گرفتن و بازیابی کامل پروفایل‌ها به‌صورت آرشیوهای جریانی Argon2id + XChaCha20-Poly1305.
- **[بررسی ایزوله‌سازی و آمادگی (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: دستور `anclav probe` تعداد ۲۷ مورد ایزوله‌سازی آفلاین درون مهمان را بررسی می‌کند، `anclav probe <id> --reputation` آدرس IP خروجی، کشور و اعتبار IP را از طریق خروجی پروفایل بررسی می‌کند و `anclav ready <id>` آزمون آمادگی سرتاسری اجرا می‌کند.
- **[به‌روزرسانی خودکار با امضای Ed25519](https://anclav.sh/download/)**: به‌روزرسانی‌های تاییدشده داخلی برای `.app` در macOS و `.AppImage` در Linux در حالی که VMهای در حال اجرا به کار خود ادامه می‌دهند.
- **[MCP دوطرفه (`anclav mcp` و `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** و **[راهنمای راه‌اندازی عامل (`/agent.md`)](https://anclav.sh/agent.md)**: ۷ ابزار stdio روی میزبان (بدون دسترسی به اسرار، بدون ابزار حذف، کنترل اختیاری مرورگر با `Stop agent`)، پل `computer-tools` MCP (`rmcp v3`) برای اجرای ابزارهای مجاز میزبان در سندباکس سیستم‌عامل (`seatbelt`/`bubblewrap`) با کارت تایید فشرده، به همراه راهنمای نصب و تایید تک‌پرامپتی قابل خواندن توسط ماشین.
- **[تله‌متری اختیاری و بدون نیاز به root](https://anclav.sh/privacy-policy/)**: تله‌متری ناشناس کاملاً اختیاری (به‌صورت پیش‌فرض خاموش) با پیش‌نمایش زنده JSON پیش از فعال‌سازی، بدون جمع‌آوری IP، اطلاعات هویتی، کد، مسیرها یا کلیدها، احترام به `DO_NOT_TRACK` و `ANCLAV_NO_TELEMETRY` و گزارش‌های خطای صرفاً دستی با پیش‌نمایش و ویرایش؛ بدون نیاز به حساب کاربری یا `sudo`.

---

## سازگار با ویرایشگرها و عامل‌های شما

۷ IDE با باز کردن پوشه SSH با یک کلیک، ۸ مدیر هوش مصنوعی با راه‌اندازی راهنمایی‌شده SSH، سوییچ داخلی `CLI | Desktop` برای Claude Code، Codex و OpenCode و ۷ محیط CLI داخلی (به علاوه هر عامل SSH / CLI درون Debian 13).

<p>
  <strong>IDEهای SSH با یک کلیک:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>مدیران هوش مصنوعی (راه‌اندازی راهنمایی‌شده SSH):</strong><br />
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
  <strong>۷ محیط CLI داخلی درون VM (به همراه سوییچ <code>CLI | Desktop</code> برای Claude Code، Codex و OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ هر عامل SSH / CLI</kbd>
</p>

---

## نصب

موجود برای **macOS 15+ (Apple Silicon)** و **Linux (`x86_64` و `arm64` از طریق KVM)**.

- **[دانلود از anclav.sh/download](https://anclav.sh/download/)** (فایل `.dmg` برای macOS، بسته‌های `.AppImage` / `.deb` / آرشیو CLI برای Linux؛ به‌روزرسانی خودکار داخلی با امضای Ed25519 برای `.app` در macOS و `.AppImage` در Linux بدون متوقف کردن VMهای در حال اجرا) یا دریافت مستقیم فایل‌ها از **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# نصب‌کننده یک‌خطی همه‌منظوره (macOS و Linux، اپلیکیشن دسکتاپ + CLI، همراه با بررسی SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# نصب‌کننده یک‌خطی فقط CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# نصب با Homebrew در macOS (Homebrew 7+، اپلیکیشن دسکتاپ + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# نصب فقط CLI با Homebrew در macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** نسخه‌های فعلی هنوز امضا نشده‌اند. پس از نصب با `.dmg` یا Homebrew، یک بار دستور `xattr -dr com.apple.quarantine /Applications/anclav.app` را اجرا کنید (یا از نصب‌کننده `curl` بالا استفاده کنید که قرنطینه را خودکار برمی‌دارد).

```bash
# شروع سریع
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP دوطرفه: `anclav mcp` و `computer-tools` MCP Bridge

#### ۱. کنترل anclav از میزبان (`anclav mcp`)

سرور سمت میزبان `anclav mcp` را از مسیر `Settings -> Integrations` فعال کنید یا به هر کلاینت MCP محلی اضافه کنید، یا برای نصب و راه‌اندازی با یک پرامپت، عامل خود را مستقیماً به **[anclav.sh/agent.md](https://anclav.sh/agent.md)** هدایت کنید:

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

۷ ابزار میزبان (`profiles`، `network`، `modules`، `browser`، `folders`، `servers`، `system`) را فقط روی stdio میزبان ارائه می‌دهد و با Claude Code، Codex، Antigravity، Orca، T3 Code، VS Code و Claude Desktop کار می‌کند: بدون عملیات حذف، بدون هیچ دسترسی به اسرار Vault یا کوکی‌های خام، و کنترل اختیاری مرورگر برای هر پروفایل همراه با کلید توقف فوری `Stop agent`.

#### ۲. اجرای ابزارهای میزبان از درون VM (`computer-tools` MCP Bridge)

پل `computer-tools` MCP (`rmcp v3`) شیم‌های شفاف در `PATH` مهمان برای microVMهای محلی، KVM راه دور و Direct VPS فراهم می‌کند تا عامل‌های درون VM بتوانند ابزارهای مجاز فهرست‌شده مانند Xcode / `swift`، Blender، `cargo`، `node` و `python3` را روی رایانه شما اجرا کنند. هر اجرا درون سندباکس سیستم‌عامل میزبان (`seatbelt`/`bubblewrap`) روی یک کپی از پروژه انجام می‌شود، کارت تایید فشرده (**هر بار بپرس** / **برای این نشست** / **همیشه**) با بازنشانی خودکار هنگام ویرایش اسکریپت‌های بیلد نمایش می‌دهد و اعلان‌های سیستم‌عامل و نشان نوار منو را ارائه می‌کند.

---

## نقشه راه

- [x] **macOS 15+ (Apple Silicon)**: اپلیکیشن دسکتاپ + Rust CLI، microVMهای ~0.5 ثانیه‌ای Debian 13، شبکه fail-closed با smoltcp، Camoufox + Vault، همگام‌سازی BLAKE3، `host-build`، `anclav mcp`
- [x] **دسکتاپ و CLI لینوکس (`x86_64` و `arm64`)**: پشتیبانی بومی KVM (`.AppImage`، `.deb`، آرشیو CLI، `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **۷ ابزار MCP و CLI `anclav browser`**: کنترل بومی مرورگر از طریق RFB/X11 روی `view.sock` (`isTrusted: true`، صفر WebDriver/CDP، فعال‌سازی اختیاری برای هر پروفایل، دکمه یک‌کلیکی `Stop agent`)
- [x] **سرورهای راه دور Linux + کلاینت سبک**: هر Linux VPS با معماری `x86_64` یا `arm64` از طریق microVMهای KVM (`--mode vm`) یا Direct VPS (`--mode direct`، `1 VPS = 1 پروفایل`، ترمینال، کاوشگر، قرنطینه `.git/hooks`، مرورگر، پورت‌ها، پردازش‌ها، گزارش درخواست‌ها و `anclav mcp`) بدون دانلود ایمیج محلی VM
- [x] **`v0.3.9` — پل `computer-tools` MCP، برابری Direct VPS و رابط کاربری تازه**: پل `computer-tools` MCP (`rmcp v3` + شیم‌های `PATH` در سندباکس سیستم‌عامل با کارت تایید فشرده)، برابری Direct VPS در `x86_64`/`arm64` + نصب مرورگر با یک کلیک، رابط کاربری بازطراحی‌شده با نمودارهای روان و تله‌متری ناشناس کاملاً اختیاری (به‌صورت پیش‌فرض خاموش)
- [ ] **`v0.4.0` — دسکتاپ و CLI ویندوز** (نسخه بعدی)
- [ ] **ماشین‌های مجازی محرمانه سخت‌افزاری (AMD SEV-SNP / Intel TDX)** (برنامه‌ریزی‌شده)
- [ ] **پل پورت `127.0.0.1` برای KVM راه دور** (در حال حاضر به‌صورت محلی و روی Direct VPS کار می‌کند) (برنامه‌ریزی‌شده)
- [ ] **بسته‌های `.rpm` / AUR برای Linux** (برنامه‌ریزی‌شده)

---

## جامعه و پیوندها

- **گفتگوها:** پرسش‌های خود را مطرح کنید و پیکربندی‌هایتان را در [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) به اشتراک بگذارید.
- **گزارش خطا و امنیت:** خطاها را در [Issues](https://github.com/anclav-dev/anclav/issues) ثبت کنید یا آسیب‌پذیری‌های امنیتی را به‌صورت خصوصی از طریق [SECURITY.md](../../SECURITY.md) گزارش دهید.
- **مستندات:** معماری کامل، مدل تهدید و راهنماهای CLI در [docs.anclav.sh](https://docs.anclav.sh/).
- **مقایسه‌ها:** مقایسه صادقانه با Docker، OrbStack، سندباکس‌های ابری و ابزارهای مرورگر در [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **تلگرام (RU):** کانال روسی‌زبان در [t.me/anclav_sh](https://t.me/anclav_sh).
- **ایمیل:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## مجوز

anclav تحت مجوز [AGPL-3.0-only](../../LICENSE) متن‌باز است. مجوز تجاری برای سازمان‌هایی که نیازمندی‌های خارج از AGPL-3.0 دارند در [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) و [anclav.sh/pricing](https://anclav.sh/pricing/) در دسترس است.
