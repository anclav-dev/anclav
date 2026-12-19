<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: مساحات عمل Linux خاصة لوكلاء الذكاء الاصطناعي (آلات microVM تقلع خلال ~0.5 ثانية، مخارج شبكة بنمط fail-closed، متصفح مستقل، ومن دون أي وصول إلى الجهاز المضيف) مع معاينة حية لسطح المكتب" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>أجهزة Linux microVM خاصة لوكلاء الذكاء الاصطناعي.</strong><br />
  شغّل وكلاء البرمجة أو متصفحاً معزولاً خلال ~0.5 ثانية على macOS وLinux: شبكة fail-closed، متصفح مستقل، وصفر وصول إلى جهازك.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="القياسات عن بُعد: اختيارية (معطّلة افتراضياً)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <b>العربية</b> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">تنزيل</a> · <a href="https://docs.anclav.sh/">التوثيق</a> · <a href="https://anclav.sh/privacy/">متصفح خاص</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">مقارنات</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">الموقع</a></strong>
</p>

## الميزات

<table>
<tr>
<td width="50%" valign="middle">

### وكيل واحد. آلة واحدة.

يُقلع كل ملف شخصي آلة Debian 13 microVM خاصة به خلال \~0.5 ثانية. شغّل عدة بيئات جنباً إلى جنب على جهاز واحد.

- **إقلاع بارد خلال \~0.5 ثانية.** نواة Linux مستقلة لكل ملف شخصي على Apple Silicon أو Linux KVM.
- **حوالي \~79 MiB لكل ملف شخصي.** أقراص Copy-on-write واستعادة حية للذاكرة بكتل 16 KiB تُبقي خمس آلات افتراضية خفيفة.
- **مشفّرة وقابلة للاستعادة.** أقراص AES-256 ولقطات فورية ونسخ مستنسخة بنقرة واحدة.

[اعرف المزيد ←](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="عرض متحرك لتطبيق anclav يوضح تصفية الملفات الشخصية وفتح مساحة عمل وفحص لوحة النظام مع 4 أنوية و 4 GB ذاكرة وتشفير قرص AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### شبكة مستقلة لكل آلة. صفر تسريب.

WireGuard أو SOCKS5 أو SSH أو HTTP أو Tor أو وضع غير متصل. عند انقطاع المخرج تتوقف حركة البيانات فوراً دون رجوع إلى المضيف.

- **مخرج مخصص لكل آلة افتراضية.** مسار مستقل عبر WireGuard أو SOCKS5 أو SSH أو HTTP أو Tor أو وضع غير متصل مع DNS خاص.
- **حماية fail-closed صارمة.** إذا انقطع المخرج تتوقف حركة البيانات الصادرة مع صفر رجوع إلى شبكة المضيف.

[اعرف المزيد ←](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="عرض متحرك لشبكة anclav يطبق بروكسي Frankfurt SOCKS5 عبر Quick proxy ويتحقق من عزل fail-closed بصفر تسريب ويتوقف عند الانقطاع بصفر بايت رجوع للمضيف ثم يستعيد الاتصال بنظافة" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### سجّل الدخول مرة واحدة. داخل الآلة الافتراضية.

يعمل متصفح Camoufox المدمج عبر شبكة الملف الشخصي نفسها، لتعمل تسجيلات الدخول بالاشتراك من دون فاتورة API إضافية.

- **تسجيل دخول بالاشتراك.** سجّل الدخول إلى Claude و ChatGPT و Cursor وغيرها عبر متصفح الملف الشخصي.
- **ملء تلقائي عبر Vault + 2FA.** تبقى كلمات المرور ورموز TOTP على المضيف وتُملأ بنقرة واحدة.
- **هوية نظيفة لكل ملف شخصي.** هوية عتاد وخطوط ومخرج شبكة مستقل لكل ملف شخصي.

[اعرف المزيد ←](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="عرض متحرك للمتصفح المعزول في anclav يشغّل Camoufox وينسخ رمز 2FA TOTP حي من نافذة Vault المحفوظة على المضيف فقط" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### احتفظ بمحررك. واعزل كل وكيل.

صل Orca أو T3 Code أو VS Code أو Claude Desktop أو أي عميل SSH بينما يعمل الوكيل داخل آلة microVM الخاصة به.

- **اتصال vsock SSH، صفر منافذ مفتوحة.** يُضاف تلقائياً إلى \~/.ssh/config دون أي مقابس TCP مستمعة.
- **مزامنة BLAKE3 ثنائية الاتجاه.** تتزامن تعديلات الشيفرة خلال أجزاء من الثانية من دون ربط مباشر بأقراص المضيف.
- **تعليق التعديلات الحساسة.** تنتظر ملفات .git/hooks و .mcp.json ومهام المحرر مراجعتك قبل التنفيذ.

يعمل مع Orca · T3 Code · VS Code · Claude Desktop · herdr · أي عميل SSH

[اعرف المزيد ←](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="عرض متحرك لمركز التحكم في anclav يفتح مشروعاً معزولاً في محرر محلي عبر virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="عرض متحرك لمشاريع anclav يعرض مستودعاً متزامناً ويراجع فرق .git/hooks المعلّق" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### انقل الأحمال الثقيلة إلى خادم.

شغّل الملفات الشخصية على مدار الساعة على أي خادم Linux VPS: آلات microVM كاملة عبر KVM، أو وضع Direct من دونه.

- **آلات KVM microVM.** نفس الملفات الشخصية المعزولة، لكنها تعمل على خادمك.
- **وضع Direct VPS.** لا يوجد KVM؟ يصبح كل VPS ملفاً شخصياً واحداً مع المتصفح والمنافذ وسجل الطلبات.
- **عميل خفيف.** يعمل من دون تنزيل صورة آلة افتراضية محلية.

[اعرف المزيد ←](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="عرض متحرك للخوادم البعيدة في anclav يعرض eu-arm-01 لآلات KVM microVM و ch-vps-02 لوضع Direct VPS مع توسيع مضيف KVM وإجراء فحص صحة" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### جسر MCP ثنائي الاتجاه: أدِر anclav أو شغّل أدوات المضيف.

اربط Claude Code أو Codex أو Antigravity عبر خادم MCP المحلي، وأتمت الملفات الشخصية من سطر الأوامر CLI، وامنح الوكلاء داخل الآلة الافتراضية وصولاً مضبوطاً لأدوات جهازك.

- **`anclav mcp` (المضيف ← VM).** 7 أدوات على المضيف عبر microVM المحلية و KVM البعيد و Direct VPS، مع تحكم اختياري في Camoufox وزر `Stop agent`.
- **جسر `computer-tools` MCP (`rmcp v3`، من VM ← المضيف).** يشغّل الأدوات المدرجة في قائمة السماح مثل Xcode / `swift` و Blender و `cargo` و `node` و `python3` على جهازك من داخل آلة افتراضية معزولة — داخل بيئة العزل في نظام المضيف (`seatbelt`/`bubblewrap`) على نسخة من المشروع.
- **بطاقة موافقة مدمجة.** اختر **اسأل في كل مرة** أو **لهذه الجلسة** أو **دائماً**، مع إعادة ضبط تلقائية عند تعديل نصوص البناء.

[اعرف المزيد ←](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="عرض متحرك لتطبيق anclav يفعّل Allow AI agent control في إعدادات المتصفح ويفتح Camoufox مع حالة Agent active ثم ينقر على Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="عرض متحرك لجسر anclav Computer Tools MCP يعرض بطاقة الموافقة المدمجة لتشغيل أدوات المضيف داخل عزل نظام التشغيل على نسخة من المشروع" width="100%" /></picture></a>
</td>
</tr>
</table>

**مضمّن أيضاً في الحزمة:**

- **[ثلاثة أوضاع جاهزة](https://anclav.sh/privacy/)**: بدّل بين `AI Agent` و `Private Browser` و `Clean Linux` (دون أدوات ذكاء اصطناعي، دون متصفح، مع وضع غير متصل اختياري).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: انقل جلسات المتصفح وملفات تعريف الارتباط بنظافة بين الملفات الشخصية من دون المساس بملفات متصفح المضيف.
- **[حزم `.anclav` المشفّرة](https://docs.anclav.sh/cli-reference/)**: صدّر واستعد ملفات شخصية كاملة كأرشيفات متدفقة بتشفير Argon2id + XChaCha20-Poly1305.
- **[فحص العزل والجاهزية (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: يفحص `anclav probe` عدد 27 حقيقة عزل غير متصلة داخل الضيف، ويتحقق `anclav probe <id> --reputation` من عنوان IP المخرج والبلد وسمعة IP عبر مخرج الملف الشخصي، بينما يجري `anclav ready <id>` فحص جاهزية شامل.
- **[محدّث تلقائي موقّع بـ Ed25519](https://anclav.sh/download/)**: تحديثات مدمجة ومتحقّق منها لحزم `.app` على macOS و `.AppImage` على Linux مع استمرار عمل الآلات الافتراضية المشغّلة.
- **[جسر MCP ثنائي الاتجاه (`anclav mcp` و `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** و **[دليل إعداد الوكيل (`/agent.md`)](https://anclav.sh/agent.md)**: 7 أدوات stdio على المضيف (دون وصول للأسرار، دون أدوات حذف، وتحكم اختياري بالمتصفح مع زر `Stop agent`)، وجسر `computer-tools` MCP (`rmcp v3`) لتشغيل أدوات المضيف المصرّح بها داخل عزل نظام التشغيل (`seatbelt`/`bubblewrap`) مع بطاقة موافقة مدمجة، بالإضافة إلى دليل تثبيت وتحقق مقروء آلياً بأمر واحد.
- **[قياسات اختيارية وصفر صلاحيات root](https://anclav.sh/privacy-policy/)**: قياسات مجهولة اختيارية بالكامل (معطّلة افتراضياً) مع معاينة JSON فورية قبل التفعيل، وصفر عناوين IP أو بيانات شخصية أو شيفرة أو مسارات أو مفاتيح، مع احترام `DO_NOT_TRACK` و `ANCLAV_NO_TELEMETRY`، وتقارير أخطاء يدوية بالنقر فقط مع معاينة وتعديل؛ دون حساب أو `sudo`.

---

## يعمل مع محرراتك ووكلائك

7 بيئات تطوير IDE تفتح مجلدات SSH بنقرة واحدة، و 8 مديري ذكاء اصطناعي بإعداد SSH إرشادي، ومبدّل `CLI | Desktop` مدمج لكل من Claude Code و Codex و OpenCode، و 7 أطر CLI مدمجة (بالإضافة إلى أي وكيل SSH أو CLI داخل Debian 13).

<p>
  <strong>بيئات IDE عبر SSH بنقرة واحدة:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>مديرو الذكاء الاصطناعي (إعداد SSH إرشادي):</strong><br />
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
  <strong>7 أطر CLI مدمجة داخل الآلة الافتراضية (مع مبدّل <code>CLI | Desktop</code> لـ Claude Code و Codex و OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ أي وكيل SSH / CLI</kbd>
</p>

---

## التثبيت

متاح لنظامي **macOS 15+ (Apple Silicon)** و **Linux (`x86_64` و `arm64` عبر KVM)**.

- **[نزّل من anclav.sh/download](https://anclav.sh/download/)** (حزمة `.dmg` لنظام macOS، و `.AppImage` / `.deb` / أرشيف CLI لنظام Linux؛ مع محدّث تلقائي مدمج موقّع بـ Ed25519 لحزم `.app` على macOS و `.AppImage` على Linux يبقي الآلات الافتراضية المشغّلة قيد العمل) أو احصل على الملفات مباشرة من **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# المثبّت الشامل بسطر واحد (macOS و Linux، تطبيق سطح المكتب + CLI، يتحقق من SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# مثبّت CLI فقط بسطر واحد (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# عبر Homebrew على macOS (Homebrew 7+، تطبيق سطح المكتب + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# عبر Homebrew لـ CLI فقط على macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** الإصدارات الحالية غير موقعة. بعد التثبيت عبر `.dmg` أو Homebrew، نفّذ الأمر `xattr -dr com.apple.quarantine /Applications/anclav.app` مرة واحدة (أو استخدم مثبّت `curl` أعلاه الذي يزيل الحجر تلقائياً).

```bash
# بداية سريعة
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### جسر MCP ثنائي الاتجاه: `anclav mcp` و `computer-tools` MCP Bridge

#### 1. إدارة anclav من المضيف (`anclav mcp`)

فعّل خادم `anclav mcp` على المضيف من `Settings -> Integrations` أو أضفه إلى أي عميل MCP محلي، أو وجّه وكيلك مباشرة إلى **[anclav.sh/agent.md](https://anclav.sh/agent.md)** للتثبيت والإعداد بأمر واحد:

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

يوفّر 7 أدوات على المضيف (`profiles` و `network` و `modules` و `browser` و `folders` و `servers` و `system`) عبر stdio على المضيف فقط ويعمل مع Claude Code و Codex و Antigravity و Orca و T3 Code و VS Code و Claude Desktop: دون عمليات حذف، ودون أي وصول إلى أسرار Vault أو ملفات تعريف الارتباط الخام، ومع تحكم اختياري بالمتصفح لكل ملف شخصي مع مفتاح إيقاف فوري `Stop agent`.

#### 2. تشغيل أدوات المضيف من داخل الآلة الافتراضية (`computer-tools` MCP Bridge)

يوفّر جسر `computer-tools` MCP (`rmcp v3`) وصلات `PATH` شفافة داخل الضيف لآلات microVM المحلية و KVM البعيد و Direct VPS، ليتمكن الوكلاء داخل الآلة الافتراضية من تشغيل أدوات قائمة السماح مثل Xcode / `swift` و Blender و `cargo` و `node` و `python3` على جهازك. يجري كل تنفيذ داخل عزل نظام التشغيل على المضيف (`seatbelt`/`bubblewrap`) على نسخة من المشروع، مع بطاقة موافقة مدمجة (**اسأل في كل مرة** / **لهذه الجلسة** / **دائماً**) تُعاد تلقائياً عند تعديل نصوص البناء، إلى جانب تنبيهات النظام وشارة شريط القوائم.

---

## خارطة الطريق

- [x] **macOS 15+ (Apple Silicon)**: تطبيق سطح المكتب + أداة Rust CLI، آلات Debian 13 microVM خلال ~0.5 ثانية، شبكة smoltcp بنمط fail-closed، Camoufox + Vault، مزامنة BLAKE3، `host-build`، `anclav mcp`
- [x] **Linux سطح المكتب و CLI (`x86_64` و `arm64`)**: دعم KVM أصلي (`.AppImage`، `.deb`، أرشيف CLI، `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 أدوات MCP وأداة `anclav browser` CLI**: تحكم أصلي بالمتصفح عبر RFB/X11 من خلال `view.sock` (`isTrusted: true`، صفر WebDriver/CDP، تفعيل اختياري لكل ملف شخصي، زر `Stop agent` بنقرة واحدة)
- [x] **خوادم Linux البعيدة + العميل الخفيف**: أي Linux VPS بمعمارية `x86_64` أو `arm64` عبر آلات KVM microVM (`--mode vm`) أو وضع Direct VPS (`--mode direct`، `1 VPS = 1 ملف شخصي`، الطرفية، المستكشف، عزل `.git/hooks`، المتصفح، المنافذ، العمليات، سجل الطلبات، و `anclav mcp`) دون تنزيل صورة VM محلية
- [x] **`v0.3.9` — جسر `computer-tools` MCP وتكافؤ Direct VPS وواجهة محدثة**: جسر `computer-tools` MCP (`rmcp v3` + وصلات `PATH` داخل عزل نظام التشغيل مع بطاقة موافقة مدمجة)، وتكافؤ Direct VPS لمعماريتي `x86_64`/`arm64` مع تثبيت المتصفح بنقرة واحدة، وواجهة معاد تصميمها مع رسوم بيانية سلسة، وقياسات مجهولة اختيارية بالكامل (معطّلة افتراضياً)
- [ ] **`v0.4.0` — تطبيق Windows لسطح المكتب و CLI** (الإصدار القادم)
- [ ] **آلات افتراضية سرية مدعومة بالعتاد (AMD SEV-SNP / Intel TDX)** (مخطط له)
- [ ] **جسر منفذ `127.0.0.1` لـ KVM البعيد** (يعمل بالفعل محلياً وعلى Direct VPS) (مخطط له)
- [ ] **حزم `.rpm` / AUR لنظام Linux** (مخطط له)

---

## المجتمع والروابط

- **النقاشات:** اطرح الأسئلة وشارك إعداداتك في [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **البلاغات والأمان:** أبلغ عن الأخطاء عبر [Issues](https://github.com/anclav-dev/anclav/issues) أو أفصح عن الثغرات الأمنية بسرية عبر [SECURITY.md](../../SECURITY.md).
- **الوثائق:** المعمارية الكاملة، نموذج التهديد، وأدلة CLI متوفرة في [docs.anclav.sh](https://docs.anclav.sh/).
- **المقارنات:** مقارنة صريحة مقابل Docker و OrbStack وبيئات السحابة المعزولة وأدوات المتصفح في [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **تيليجرام (RU):** القناة باللغة الروسية على [t.me/anclav_sh](https://t.me/anclav_sh).
- **البريد الإلكتروني:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## الترخيص

anclav برنامج مفتوح المصدر بموجب ترخيص [AGPL-3.0-only](../../LICENSE). يتوفر الترخيص التجاري للمؤسسات ذات المتطلبات خارج نطاق AGPL-3.0 في [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) وعلى [anclav.sh/pricing](https://anclav.sh/pricing/).
