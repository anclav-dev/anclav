<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: AI एजेंटों के लिए निजी Linux वर्कस्पेस (~0.5 सेकंड microVM, fail-closed नेटवर्क एग्ज़िट, अपना ब्राउज़र, होस्ट मशीन तक शून्य पहुँच) और लाइव डेस्कटॉप प्रीव्यू" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>AI एजेंट्स के लिए प्राइवेट Linux microVMs।</strong><br />
  macOS और Linux पर ~0.5 सेकंड में कोडिंग एजेंट या आइसोलेटेड ब्राउज़र चलाएँ: fail-closed नेटवर्क, अलग ब्राउज़र, होस्ट तक शून्य पहुँच।
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="टेलीमेट्री: ऑप्ट-इन (डिफ़ॉल्ट रूप से बंद)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <b>हिन्दी</b> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">डाउनलोड</a> · <a href="https://docs.anclav.sh/">दस्तावेज़</a> · <a href="https://anclav.sh/privacy/">प्राइवेट ब्राउज़र</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">तुलना</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">वेबसाइट</a></strong>
</p>

## विशेषताएँ

<table>
<tr>
<td width="50%" valign="middle">

### एक एजेंट। एक मशीन।

हर प्रोफ़ाइल \~0.5 सेकंड में अपना Debian 13 microVM बूट करती है। एक ही डिवाइस पर कई प्रोफ़ाइल साथ-साथ चलाएँ।

- **\~0.5 सेकंड कोल्ड बूट।** Apple Silicon या Linux KVM पर हर प्रोफ़ाइल के लिए अलग Linux कर्नेल।
- **प्रति प्रोफ़ाइल \~79 MiB।** Copy-on-write डिस्क और 16 KiB लाइव RAM रिक्लेम पाँच VM को हल्का रखते हैं।
- **एन्क्रिप्टेड और रीस्टोर योग्य।** एक क्लिक में AES-256 डिस्क, स्नैपशॉट और क्लोन।

[और जानें →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="प्रोफ़ाइल फ़िल्टर करते हुए, वर्कस्पेस खोलते हुए और 4 कोर, 4 GB RAM तथा AES-256 डिस्क एन्क्रिप्शन के साथ सिस्टम ड्रॉअर दिखाता एनिमेटेड anclav डेमो" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### हर VM का अपना नेटवर्क। शून्य लीक।

WireGuard, SOCKS5, SSH, HTTP, Tor, या ऑफ़लाइन। कनेक्शन टूटने पर बिना किसी फ़ॉलबैक के ट्रैफ़िक रुक जाता है।

- **हर VM के लिए समर्पित एग्ज़िट।** निजी DNS के साथ स्वतंत्र WireGuard, SOCKS5, SSH, HTTP, Tor, या ऑफ़लाइन रूट।
- **सख्त fail-closed।** यदि कोई एग्ज़िट ड्रॉप होता है, तो होस्ट नेटवर्क पर शून्य फ़ॉलबैक के साथ आउटबाउंड ट्रैफ़िक बंद हो जाता है।

[और जानें →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy के ज़रिए Frankfurt SOCKS5 लागू करते हुए, शून्य-लीक fail-closed आइसोलेशन सत्यापित करते हुए, ड्रॉप पर 0 B होस्ट फ़ॉलबैक के साथ रुकते हुए और स्वच्छ रूप से रीस्टोर होते हुए एनिमेटेड anclav नेटवर्क डेमो" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### एक बार साइन इन करें। VM के भीतर।

बिल्ट-इन Camoufox ब्राउज़र प्रोफ़ाइल के अपने नेटवर्क पर चलता है, जिससे सब्सक्रिप्शन लॉगिन बिना अलग API बिल के काम करते हैं।

- **सब्सक्रिप्शन लॉगिन।** Claude, ChatGPT, Cursor और अन्य सेवाएँ प्रोफ़ाइल ब्राउज़र के माध्यम से साइन इन करती हैं।
- **Vault + 2FA ऑटोफ़िल।** पासवर्ड और TOTP कोड होस्ट पर रहते हैं और एक क्लिक में भर जाते हैं।
- **हर प्रोफ़ाइल के लिए स्वच्छ पहचान।** हर प्रोफ़ाइल के लिए अलग हार्डवेयर पहचान, फ़ॉन्ट और नेटवर्क एग्ज़िट।

[और जानें →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Camoufox चलाते हुए और केवल-होस्ट Vault पॉपओवर से लाइव 2FA TOTP कोड कॉपी करते हुए एनिमेटेड anclav आइसोलेटेड ब्राउज़र डेमो" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### अपना एडिटर रखें। हर एजेंट को आइसोलेट करें।

एजेंट अपने microVM में चलता रहे, और आप Orca, T3 Code, VS Code, Claude Desktop या किसी भी SSH क्लाइंट को कनेक्ट करें।

- **vsock SSH, 0 ओपन पोर्ट।** बिना किसी लिसनिंग TCP सॉकेट के \~/.ssh/config में स्वतः जुड़ जाता है।
- **दो-तरफ़ा BLAKE3 सिंक।** बिना किसी सीधे होस्ट माउंट के कोड बदलाव मिलीसेकंड में सिंक होते हैं।
- **जोखिम भरे बदलाव रोके जाते हैं।** .git/hooks, .mcp.json और एडिटर टास्क आपकी समीक्षा की प्रतीक्षा करते हैं।

इनके साथ काम करता है: Orca · T3 Code · VS Code · Claude Desktop · herdr · कोई भी SSH क्लाइंट

[और जानें →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="virtio-vsock के ज़रिए स्थानीय एडिटर में एक आइसोलेटेड प्रोजेक्ट खोलता एनिमेटेड anclav Control Hub डेमो" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="सिंक किए गए रिपॉज़िटरी को खोलते हुए और रोके गए .git/hooks डिफ़ की समीक्षा करते हुए एनिमेटेड anclav Projects डेमो" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### भारी काम सर्वर पर ले जाएँ।

किसी भी Linux VPS पर प्रोफ़ाइल 24/7 चलाएँ: KVM के साथ पूर्ण microVM, या उसके बिना Direct मोड।

- **KVM microVM।** वही आइसोलेटेड प्रोफ़ाइल, बस आपके सर्वर पर चलते हुए।
- **Direct VPS।** KVM नहीं है? एक VPS ब्राउज़र, पोर्ट और जर्नल के साथ एक प्रोफ़ाइल बन जाता है।
- **थिन क्लाइंट।** स्थानीय VM इमेज डाउनलोड किए बिना काम करता है।

[और जानें →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM और ch-vps-02 Direct VPS दिखाते हुए, KVM होस्ट को विस्तृत करते हुए और हेल्थ चेक चलाते हुए एनिमेटेड anclav रिमोट सर्वर डेमो" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### दो-तरफ़ा MCP: anclav नियंत्रित करें या होस्ट टूल चलाएँ।

स्थानीय MCP के ज़रिए Claude Code, Codex या Antigravity कनेक्ट करें, CLI से प्रोफ़ाइल स्क्रिप्ट करें, और VM के अंदर मौजूद एजेंटों को अपने कंप्यूटर के चुनिंदा टूल्स तक सुरक्षित पहुँच दें।

- **`anclav mcp` (होस्ट → VM)।** स्थानीय microVM, रिमोट KVM और Direct VPS पर 7 होस्ट टूल, साथ ही `Stop agent` के साथ ऑप्ट-इन Camoufox नियंत्रण।
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → होस्ट)।** आइसोलेटेड VM के भीतर से आपके कंप्यूटर पर अनुमति-सूची वाले Xcode / `swift`, Blender, `cargo`, `node`, `python3` को प्रोजेक्ट की कॉपी पर होस्ट OS सैंडबॉक्स (`seatbelt`/`bubblewrap`) में चलाता है।
- **कॉम्पैक्ट स्वीकृति कार्ड।** **हर बार पूछें**, **इस सेशन के लिए**, या **हमेशा** चुनें; बिल्ड स्क्रिप्ट बदलने पर अनुमति स्वतः रीसेट हो जाती है।

[और जानें →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="ब्राउज़र सेटिंग्स में Allow AI agent control सक्षम करते हुए, Agent active के साथ Camoufox खोलते हुए और Stop agent पर क्लिक करते हुए एनिमेटेड anclav डेमो" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="प्रोजेक्ट की कॉपी पर OS सैंडबॉक्स में होस्ट टूल चलाने के लिए कॉम्पैक्ट स्वीकृति कार्ड दिखाता एनिमेटेड anclav Computer Tools MCP Bridge डेमो" width="100%" /></picture></a>
</td>
</tr>
</table>

**इसके अलावा शामिल है:**

- **[तीन बिल्ट-इन प्रीसेट](https://anclav.sh/privacy/)**: `AI Agent`, `Private Browser`, और `Clean Linux` (शून्य AI टूल, शून्य ब्राउज़र, वैकल्पिक ऑफ़लाइन मोड) के बीच स्विच करें।
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: होस्ट ब्राउज़र प्रोफ़ाइल को छुए बिना प्रोफ़ाइल के बीच ब्राउज़र सेशन और कुकीज़ को स्वच्छ रूप से स्थानांतरित करें।
- **[एन्क्रिप्टेड `.anclav` बंडल](https://docs.anclav.sh/cli-reference/)**: पूर्ण प्रोफ़ाइल को स्ट्रीमिंग Argon2id + XChaCha20-Poly1305 आर्काइव के रूप में एक्सपोर्ट और रीस्टोर करें।
- **[आइसोलेशन प्रोब और रेडीनेस (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` गेस्ट के भीतर 27 ऑफ़लाइन आइसोलेशन तथ्यों की जाँच करता है, `anclav probe <id> --reputation` प्रोफ़ाइल के एग्ज़िट के माध्यम से एग्ज़िट IP, देश और IP प्रतिष्ठा जाँचता है, और `anclav ready <id>` एंड-टू-एंड रेडीनेस जाँच चलाता है।
- **[Ed25519-हस्ताक्षरित ऑटो-अपडेटर](https://anclav.sh/download/)**: macOS `.app` और Linux `.AppImage` के लिए बिल्ट-इन सत्यापित अपडेट, जबकि चल रहे VM निरंतर चलते रहते हैं।
- **[दो-तरफ़ा MCP (`anclav mcp` और `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** और **[एजेंट सेटअप गाइड (`/agent.md`)](https://anclav.sh/agent.md)**: 7 होस्ट stdio टूल (कोई सीक्रेट पहुँच नहीं, कोई डिलीट टूल नहीं, `Stop agent` के साथ ऑप्ट-इन ब्राउज़र नियंत्रण), कॉम्पैक्ट UI स्वीकृति के साथ होस्ट OS सैंडबॉक्स (`seatbelt`/`bubblewrap`) में अनुमति-सूची वाले होस्ट टूल चलाने वाला `computer-tools` MCP Bridge (`rmcp v3`), तथा मशीन द्वारा पठनीय 1-प्रॉम्प्ट इंस्टॉल और सत्यापन प्लेबुक।
- **[ऑप्ट-इन टेलीमेट्री और शून्य रूट](https://anclav.sh/privacy-policy/)**: पूर्णतः ऑप्ट-इन गुमनाम टेलीमेट्री (डिफ़ॉल्ट रूप से बंद), चालू करने से पहले लाइव JSON प्रीव्यू, शून्य IP/PII/कोड/पाथ/कुंजियाँ, `DO_NOT_TRACK` और `ANCLAV_NO_TELEMETRY` का सम्मान, तथा प्रीव्यू और संपादन के साथ केवल मैनुअल क्लिक से भेजी जाने वाली एरर रिपोर्ट; किसी खाते या `sudo` की आवश्यकता नहीं।

---

## आपके एडिटर और एजेंट के साथ काम करता है

1-क्लिक SSH फ़ोल्डर ओपनिंग वाले 7 IDE, गाइडेड SSH सेटअप वाले 8 AI मैनेजर, Claude Code, Codex और OpenCode के लिए बिल्ट-इन `CLI | Desktop` स्विचर, और 7 बिल्ट-इन CLI हार्नेस (साथ ही Debian 13 के भीतर कोई भी SSH / CLI एजेंट)।

<p>
  <strong>1-क्लिक SSH IDE:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI मैनेजर (गाइडेड SSH):</strong><br />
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
  <strong>VM के भीतर 7 बिल्ट-इन CLI हार्नेस (साथ ही Claude Code, Codex और OpenCode के लिए <code>CLI | Desktop</code> स्विचर):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ कोई भी SSH / CLI एजेंट</kbd>
</p>

---

## इंस्टॉल करें

**macOS 15+ (Apple Silicon)** और **Linux (KVM के ज़रिए `x86_64` और `arm64`)** के लिए उपलब्ध है।

- **[anclav.sh/download से डाउनलोड करें](https://anclav.sh/download/)** (macOS के लिए `.dmg`, Linux के लिए `.AppImage` / `.deb` / CLI tarball; macOS `.app` और Linux `.AppImage` के लिए बिल्ट-इन Ed25519-हस्ताक्षरित ऑटो-अपडेटर चल रहे VM को चालू रखता है) या सीधे **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** से एसेट प्राप्त करें:

```bash
# यूनिवर्सल वन-लाइन इंस्टॉलर (macOS और Linux, डेस्कटॉप ऐप + CLI, SHA-256 सत्यापित करता है)
curl -fsSL https://anclav.sh/install.sh | sh

# केवल CLI वन-लाइन इंस्टॉलर (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS पर Homebrew (Homebrew 7+, डेस्कटॉप ऐप + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# macOS पर केवल CLI के लिए Homebrew
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** वर्तमान रिलीज़ अभी अनसाइन्ड हैं। `.dmg` या Homebrew से इंस्टॉल करने के बाद एक बार `xattr -dr com.apple.quarantine /Applications/anclav.app` चलाएं (या ऊपर दिए `curl` इंस्टॉलर का उपयोग करें, जो क्वारंटाइन अपने आप हटा देता है)।

```bash
# त्वरित शुरुआत
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### दो-तरफ़ा MCP: `anclav mcp` और `computer-tools` MCP Bridge

#### 1. होस्ट से anclav नियंत्रित करें (`anclav mcp`)

`Settings -> Integrations` में होस्ट-साइड `anclav mcp` सर्वर सक्षम करें या इसे किसी स्थानीय MCP क्लाइंट में जोड़ें, या 1-प्रॉम्प्ट इंस्टॉल और सेटअप के लिए अपने एजेंट को सीधे **[anclav.sh/agent.md](https://anclav.sh/agent.md)** पर इंगित करें:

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

यह केवल होस्ट stdio पर 7 होस्ट टूल (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) उपलब्ध कराता है और Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code तथा Claude Desktop के साथ काम करता है: कोई डिलीट क्रिया नहीं, Vault सीक्रेट या रॉ कुकीज़ तक शून्य पहुँच, और तत्काल `Stop agent` स्विच के साथ प्रति-प्रोफ़ाइल ऑप्ट-इन ब्राउज़र नियंत्रण।

#### 2. VM के भीतर से होस्ट टूल चलाएँ (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) स्थानीय microVM, रिमोट KVM और Direct VPS के लिए गेस्ट के `PATH` में पारदर्शी शिम जोड़ता है, ताकि VM के अंदर के एजेंट आपके कंप्यूटर पर अनुमति-सूची वाले Xcode / `swift`, Blender, `cargo`, `node` और `python3` चला सकें। प्रत्येक रन प्रोजेक्ट की कॉपी पर होस्ट OS सैंडबॉक्स (`seatbelt`/`bubblewrap`) में चलता है, **हर बार पूछें** / **इस सेशन के लिए** / **हमेशा** विकल्पों वाला कॉम्पैक्ट स्वीकृति कार्ड दिखाता है, बिल्ड स्क्रिप्ट संपादित होने पर स्वतः रीसेट हो जाता है, और OS अलर्ट व मेनू बार बैज प्रदान करता है।

---

## रोडमैप

- [x] **macOS 15+ (Apple Silicon)**: डेस्कटॉप ऐप + Rust CLI, ~0.5 सेकंड Debian 13 microVM, smoltcp fail-closed नेटवर्किंग, Camoufox + Vault, BLAKE3 सिंक, `host-build`, `anclav mcp`
- [x] **Linux डेस्कटॉप और CLI (`x86_64` और `arm64`)**: नेटिव KVM समर्थन (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP टूल और `anclav browser` CLI**: `view.sock` पर नेटिव RFB/X11 ब्राउज़र नियंत्रण (`isTrusted: true`, शून्य WebDriver/CDP, प्रति-प्रोफ़ाइल ऑप्ट-इन, 1-क्लिक `Stop agent`)
- [x] **रिमोट Linux सर्वर + थिन क्लाइंट**: स्थानीय VM इमेज डाउनलोड किए बिना KVM microVM (`--mode vm`) या Direct VPS (`--mode direct`, `1 VPS = 1 प्रोफ़ाइल`, टर्मिनल, एक्सप्लोरर, `.git/hooks` क्वारंटाइन, ब्राउज़र, पोर्ट्स, प्रोसेस, रिक्वेस्ट जर्नल और `anclav mcp`) के माध्यम से कोई भी `x86_64` या `arm64` Linux VPS
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, Direct VPS समतुल्यता और नया UI**: `computer-tools` MCP Bridge (कॉम्पैक्ट UI स्वीकृति के साथ OS सैंडबॉक्स में `rmcp v3` + `PATH` शिम), Direct VPS `x86_64`/`arm64` समतुल्यता + 1-क्लिक ब्राउज़र इंस्टॉल, पुनर्डिज़ाइन किया गया UI व स्मूद चार्ट, और पूर्णतः ऑप्ट-इन गुमनाम टेलीमेट्री (डिफ़ॉल्ट रूप से बंद)
- [ ] **`v0.4.0` — Windows डेस्कटॉप और CLI** (अगला रिलीज़)
- [ ] **हार्डवेयर गोपनीय VM (AMD SEV-SNP / Intel TDX)** (योजनाबद्ध)
- [ ] **रिमोट KVM `127.0.0.1` पोर्ट ब्रिज** (स्थानीय रूप से और Direct VPS पर पहले से काम करता है) (योजनाबद्ध)
- [ ] **Linux `.rpm` / AUR पैकेज** (योजनाबद्ध)

---

## समुदाय और लिंक

- **चर्चाएँ:** [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) में प्रश्न पूछें और अपने सेटअप साझा करें।
- **समस्याएँ और सुरक्षा:** बग्स की रिपोर्ट [Issues](https://github.com/anclav-dev/anclav/issues) में करें या सुरक्षा कमजोरियों की निजी जानकारी [SECURITY.md](../../SECURITY.md) के माध्यम से दें।
- **दस्तावेज़ीकरण:** पूर्ण आर्किटेक्चर, थ्रेट मॉडल और CLI गाइड [docs.anclav.sh](https://docs.anclav.sh/) पर उपलब्ध हैं।
- **तुलनाएँ:** Docker, OrbStack, क्लाउड सैंडबॉक्स और ब्राउज़र टूल्स के साथ स्पष्ट तुलना [anclav.sh/comparisons](https://anclav.sh/comparisons/) पर देखें।
- **Telegram (RU):** रूसी-भाषा चैनल [t.me/anclav_sh](https://t.me/anclav_sh) पर।
- **ईमेल:** [contact@anclav.sh](mailto:contact@anclav.sh)।

---

## लाइसेंस

anclav [AGPL-3.0-only](../../LICENSE) के अंतर्गत ओपन सोर्स है। AGPL-3.0 के बाहर की आवश्यकताओं वाले संगठनों के लिए वाणिज्यिक लाइसेंसिंग [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) और [anclav.sh/pricing](https://anclav.sh/pricing/) पर उपलब्ध है।
