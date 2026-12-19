<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: AI ajanları için özel Linux çalışma alanları (~0.5 sn microVM'ler, fail-closed çıkışlar, kendi tarayıcısı, ana makineye sıfır erişim) ve canlı masaüstü önizlemesi" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>Yapay zeka ajanları için özel Linux microVM'ler.</strong><br />
  macOS ve Linux'ta ~0,5 sn içinde kodlama ajanları veya izole tarayıcı çalıştırın: fail-closed ağ, özel tarayıcı, ana sisteme sıfır erişim.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetri: isteğe bağlı (varsayılan olarak kapalı)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <b>Türkçe</b> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">İndir</a> · <a href="https://docs.anclav.sh/">Belgeler</a> · <a href="https://anclav.sh/privacy/">Özel Tarayıcı</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Karşılaştırmalar</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Web Sitesi</a></strong>
</p>

## Özellikler

<table>
<tr>
<td width="50%" valign="middle">

### Tek ajan. Tek makine.

Her profil kendi Debian 13 microVM'ini \~0.5 sn içinde başlatır. Tek bir cihazda birden fazlasını yan yana çalıştırın.

- **\~0.5 sn soğuk başlatma.** Apple Silicon veya Linux KVM üzerinde her profil için ayrı Linux çekirdeği.
- **Profil başına \~79 MiB.** Copy-on-write diskler ve 16 KiB canlı RAM geri kazanımı beş VM'i hafif tutar.
- **Şifreli ve geri yüklenebilir.** Tek tıkla AES-256 diskler, anlık görüntüler ve klonlar.

[Daha fazla bilgi →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Profilleri filtreleyen, bir çalışma alanı açan ve 4 çekirdek, 4 GB RAM ve AES-256 disk şifreleme ile Sistem çekmecesini inceleyen animasyonlu anclav demosu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Her VM'e kendi ağı. Sıfır sızıntı.

WireGuard, SOCKS5, SSH, HTTP, Tor veya çevrimdışı. Bağlantı koptuğunda ana makineye geçiş olmadan trafik durur.

- **Her VM için özel çıkış.** Özel DNS ile bağımsız WireGuard, SOCKS5, SSH, HTTP, Tor veya çevrimdışı rota.
- **Kesin fail-closed.** Bir çıkış düşerse, giden trafik ana makineye sıfır geri dönüşle durdurulur.

[Daha fazla bilgi →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Quick proxy üzerinden Frankfurt SOCKS5 uygulayan, sıfır sızıntılı fail-closed izolasyonunu doğrulayan, bağlantı kopmasında 0 B ana makine geri dönüşüyle duran ve temiz şekilde geri yüklenen animasyonlu anclav Ağ demosu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Bir kez oturum açın. VM'in içinde.

Yerleşik Camoufox tarayıcısı profilin kendi ağında çalışır; böylece abonelik girişleri ek API faturası olmadan çalışır.

- **Abonelik girişi.** Claude, ChatGPT, Cursor ve diğerleri profil tarayıcısı üzerinden oturum açar.
- **Vault + 2FA otomatik doldurma.** Parolalar ve TOTP kodları ana makinede kalır ve tek tıkla doldurulur.
- **Profil başına temiz kimlik.** Her profil için ayrı donanım kimliği, yazı tipleri ve çıkış noktası.

[Daha fazla bilgi →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Camoufox çalıştıran ve yalnızca ana makinede tutulan Vault penceresinden canlı 2FA TOTP kodu kopyalayan animasyonlu anclav İzole Tarayıcı demosu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Editörünüzü koruyun. Her ajanı izole edin.

Ajan kendi microVM'inde çalışırken Orca, T3 Code, VS Code, Claude Desktop veya herhangi bir SSH istemcisini bağlayın.

- **vsock SSH, 0 açık port.** Dinleyen hiçbir TCP soketi olmadan \~/.ssh/config dosyasına otomatik bağlanır.
- **Çift yönlü BLAKE3 senkronizasyonu.** Doğrudan ana makine bağlaması olmadan kod değişiklikleri milisaniyeler içinde eşitlenir.
- **Riskli düzenlemeler bekletilir.** .git/hooks, .mcp.json ve editör görevleri onayınızı bekler.

Şunlarla çalışır: Orca · T3 Code · VS Code · Claude Desktop · herdr · herhangi bir SSH istemcisi

[Daha fazla bilgi →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="virtio-vsock üzerinden izole bir projeyi yerel bir editörde açan animasyonlu anclav Control Hub demosu" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Senkronize bir depoyu genişleten ve bekletilen bir .git/hooks farkını inceleyen animasyonlu anclav Projeler demosu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Ağır işleri sunucuya taşıyın.

Herhangi bir Linux VPS üzerinde profilleri 7/24 çalıştırın: KVM ile tam microVM'ler veya KVM olmadan Direct modu.

- **KVM microVM'leri.** Aynı izole profiller, yalnızca kendi sunucunuzda çalışır.
- **Direct VPS.** KVM yok mu? Tek bir VPS; tarayıcı, portlar ve günlükle tek bir profile dönüşür.
- **İnce istemci.** Yerel VM imajı indirmeden çalışır.

[Daha fazla bilgi →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="eu-arm-01 KVM microVM'lerini ve ch-vps-02 Direct VPS'i gösteren, KVM sunucusunu genişleten ve sağlık kontrolü çalıştıran animasyonlu anclav Uzak Sunucular demosu" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Çift yönlü MCP: anclav'ı yönetin veya ana makine araçlarını çalıştırın.

Yerel MCP üzerinden Claude Code, Codex veya Antigravity bağlayın, aynı profilleri CLI ile betikleştirin ve VM içindeki ajanlara bilgisayarınızdaki araçlara kontrollü erişim verin.

- **`anclav mcp` (ana makine → VM).** Yerel microVM, Uzak KVM ve Direct VPS genelinde 7 ana makine aracı artı `Stop agent` ile isteğe bağlı Camoufox kontrolü.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → ana makine).** İzin listesindeki Xcode / `swift`, Blender, `cargo`, `node`, `python3` araçlarını izole bir VM içinden bilgisayarınızda, ana işletim sistemi sanal alanında (`seatbelt`/`bubblewrap`) bir proje kopyası üzerinde çalıştırır.
- **Kompakt onay kartı.** **Her seferinde sor**, **Bu oturum için** veya **Her zaman** seçeneklerini kullanın; derleme betikleri değiştiğinde onay otomatik sıfırlanır.

[Daha fazla bilgi →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Tarayıcı ayarlarında Allow AI agent control seçeneğini etkinleştiren, Agent active durumunda Camoufox açan ve Stop agent düğmesine tıklayan animasyonlu anclav demosu" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Proje kopyası üzerinde işletim sistemi sanal alanında ana makine araçlarını çalıştırmak için kompakt onay kartını gösteren animasyonlu anclav Computer Tools MCP Bridge demosu" width="100%" /></picture></a>
</td>
</tr>
</table>

**Kutudan çıkan diğer özellikler:**

- **[Üç Yerleşik Ön Ayar](https://anclav.sh/privacy/)**: `AI Agent`, `Private Browser` ve `Clean Linux` (sıfır AI aracı, sıfır tarayıcı, isteğe bağlı çevrimdışı mod) arasında geçiş yapın.
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: ana makine tarayıcı profillerine dokunmadan tarayıcı oturumlarını ve çerezleri profiller arasında temiz şekilde taşıyın.
- **[Şifreli `.anclav` Paketleri](https://docs.anclav.sh/cli-reference/)**: tam profilleri akan Argon2id + XChaCha20-Poly1305 arşivleri olarak dışa aktarın ve geri yükleyin.
- **[İzolasyon Denetimi ve Hazırlık Kontrolü (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` misafir sistem içindeki 27 çevrimdışı izolasyon bilgisini denetler, `anclav probe <id> --reputation` profilin çıkışı üzerinden çıkış IP'sini, ülkesini ve IP itibarını kontrol eder, `anclav ready <id>` ise uçtan uca hazırlık kontrolü çalıştırır.
- **[Ed25519 İmzalı Otomatik Güncelleyici](https://anclav.sh/download/)**: çalışan VM'ler kesintiye uğramadan macOS `.app` ve Linux `.AppImage` için yerleşik doğrulanmış güncellemeler.
- **[Çift Yönlü MCP (`anclav mcp` ve `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** ve **[Ajan Kurulum Rehberi (`/agent.md`)](https://anclav.sh/agent.md)**: 7 ana makine stdio aracı (gizli anahtarlara erişim yok, silme aracı yok, `Stop agent` ile isteğe bağlı tarayıcı kontrolü), izin listesindeki ana makine araçlarını işletim sistemi sanal alanında (`seatbelt`/`bubblewrap`) kompakt onay kartıyla çalıştıran `computer-tools` MCP Bridge (`rmcp v3`) ve tek istemli makine tarafından okunabilir kurulum ve doğrulama kılavuzu.
- **[İsteğe Bağlı Telemetri ve Sıfır Root](https://anclav.sh/privacy-policy/)**: tamamen isteğe bağlı (varsayılan olarak kapalı) anonim telemetri, açmadan önce canlı JSON önizlemesi, sıfır IP/PII/kod/dosya yolu/anahtar, `DO_NOT_TRACK` ve `ANCLAV_NO_TELEMETRY` desteği, önizleme ve düzenleme ile yalnızca manuel tıklamayla gönderilen hata raporları; hesap veya `sudo` gerekmez.

---

## Editörleriniz ve ajanlarınızla çalışır

Tek tıkla SSH klasörü açan 7 IDE, rehberli SSH kurulumuna sahip 8 AI yöneticisi, Claude Code, Codex ve OpenCode için yerleşik `CLI | Desktop` geçiş anahtarı ve 7 yerleşik CLI ortamı (artı Debian 13 içindeki herhangi bir SSH / CLI ajanı).

<p>
  <strong>Tek tıkla SSH IDE'leri:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>AI Yöneticileri (rehberli SSH):</strong><br />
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
  <strong>VM içinde 7 Yerleşik CLI Ortamı (artı Claude Code, Codex ve OpenCode için <code>CLI | Desktop</code> geçiş anahtarı):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ herhangi bir SSH / CLI ajanı</kbd>
</p>

---

## Kurulum

**macOS 15+ (Apple Silicon)** ve **Linux (`x86_64` ve `arm64`, KVM üzerinden)** için kullanılabilir.

- **[anclav.sh/download adresinden indirin](https://anclav.sh/download/)** (macOS için `.dmg`, Linux için `.AppImage` / `.deb` / CLI tarball; macOS `.app` ve Linux `.AppImage` için yerleşik Ed25519 imzalı otomatik güncelleyici çalışan VM'leri kesintiye uğratmaz) veya dosyaları doğrudan **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)** üzerinden alın:

```bash
# Evrensel tek satırlık yükleyici (macOS ve Linux, Masaüstü uygulaması + CLI, SHA-256 doğrular)
curl -fsSL https://anclav.sh/install.sh | sh

# Yalnızca CLI tek satırlık yükleyici (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# macOS üzerinde Homebrew (Homebrew 7+, Masaüstü uygulaması + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# macOS üzerinde yalnızca CLI için Homebrew
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** mevcut sürümler şu an imzasızdır. `.dmg` veya Homebrew ile kurulumdan sonra `xattr -dr com.apple.quarantine /Applications/anclav.app` komutunu bir kez çalıştırın (veya karantinayı otomatik kaldıran yukarıdaki `curl` kurucusunu kullanın).

```bash
# Hızlı başlangıç
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### Çift yönlü MCP: `anclav mcp` ve `computer-tools` MCP Bridge

#### 1. Ana makineden anclav'ı yönetin (`anclav mcp`)

Ana makine tarafındaki `anclav mcp` sunucusunu `Settings -> Integrations` altından etkinleştirin, herhangi bir yerel MCP istemcisine ekleyin ya da tek istemli kurulum ve yapılandırma için ajanınızı doğrudan **[anclav.sh/agent.md](https://anclav.sh/agent.md)** adresine yönlendirin:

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

Yalnızca ana makine stdio üzerinden 7 araç (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) sunar ve Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code ve Claude Desktop ile çalışır: silme eylemi yoktur, Vault gizli verilerine veya ham çerezlere erişim yoktur ve profil bazında isteğe bağlı tarayıcı kontrolü anında `Stop agent` durdurma anahtarıyla gelir.

#### 2. VM içinden ana makine araçlarını çalıştırın (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`), yerel microVM'ler, Uzak KVM ve Direct VPS için misafir sistemde şeffaf `PATH` köprüleri (shim) sunar; böylece VM içindeki ajanlar izin listesindeki Xcode / `swift`, Blender, `cargo`, `node` ve `python3` araçlarını bilgisayarınızda çalıştırabilir. Her çalıştırma, ana işletim sistemi sanal alanında (`seatbelt`/`bubblewrap`) bir proje kopyası üzerinde izole edilir, **Her seferinde sor** / **Bu oturum için** / **Her zaman** seçenekli kompakt onay kartı gösterir, derleme betikleri düzenlendiğinde onayı otomatik sıfırlar ve işletim sistemi bildirimleri ile menü çubuğu rozeti sunar.

---

## Yol Haritası

- [x] **macOS 15+ (Apple Silicon)**: Masaüstü uygulaması + Rust CLI, ~0.5 sn Debian 13 microVM'leri, smoltcp fail-closed ağ, Camoufox + Vault, BLAKE3 senkronizasyonu, `host-build`, `anclav mcp`
- [x] **Linux Masaüstü ve CLI (`x86_64` ve `arm64`)**: Yerel KVM desteği (`.AppImage`, `.deb`, CLI tarball, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 MCP aracı ve `anclav browser` CLI**: `view.sock` üzerinden yerel RFB/X11 tarayıcı kontrolü (`isTrusted: true`, sıfır WebDriver/CDP, profil bazında isteğe bağlı izin, tek tıkla `Stop agent`)
- [x] **Uzak Linux Sunucuları + İnce İstemci**: Yerel VM imajı indirmeden KVM microVM'leri (`--mode vm`) veya Direct VPS (`--mode direct`, `1 VPS = 1 profil`, Terminal, Gezgin, `.git/hooks` karantinası, Tarayıcı, Portlar, İşlemler, İstek Günlüğü ve `anclav mcp`) ile herhangi bir `x86_64` veya `arm64` Linux VPS
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, Direct VPS eşitliği ve yenilenen arayüz**: `computer-tools` MCP Bridge (kompakt UI onaylı OS sanal alanında `rmcp v3` + `PATH` shim'leri), Direct VPS `x86_64`/`arm64` eşitliği + tek tıkla tarayıcı kurulumu, yeniden tasarlanan UI ve akıcı grafikler, tamamen isteğe bağlı anonim telemetri (varsayılan olarak kapalı)
- [ ] **`v0.4.0` — Windows masaüstü ve CLI** (Sonraki sürüm)
- [ ] **Donanım tabanlı gizli VM'ler (AMD SEV-SNP / Intel TDX)** (Planlandı)
- [ ] **Uzak KVM `127.0.0.1` port köprüsü** (yerelde ve Direct VPS'te zaten çalışır) (Planlandı)
- [ ] **Linux `.rpm` / AUR paketleri** (Planlandı)

---

## Topluluk ve Bağlantılar

- **Tartışmalar:** [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions) içinde soru sorun ve kurulumlarınızı paylaşın.
- **Sorunlar ve Güvenlik:** Hataları [Issues](https://github.com/anclav-dev/anclav/issues) bölümünde bildirin veya güvenlik açıklarını [SECURITY.md](../../SECURITY.md) üzerinden gizli olarak iletin.
- **Dokümantasyon:** Tam mimari, tehdit modeli ve CLI rehberleri [docs.anclav.sh](https://docs.anclav.sh/) adresinde.
- **Karşılaştırmalar:** Docker, OrbStack, bulut sandbox'ları ve tarayıcı araçlarıyla dürüst kıyaslamalar [anclav.sh/comparisons](https://anclav.sh/comparisons/) sayfasında.
- **Telegram (RU):** Rusça kanal: [t.me/anclav_sh](https://t.me/anclav_sh).
- **E-posta:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Lisans

anclav, [AGPL-3.0-only](../../LICENSE) lisansı altında açık kaynaklıdır. AGPL-3.0 kapsamı dışında gereksinimleri olan kurumlar için ticari lisanslama [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) dosyasında ve [anclav.sh/pricing](https://anclav.sh/pricing/) adresinde mevcuttur.
