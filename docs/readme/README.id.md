<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: Ruang kerja Linux privat untuk agen AI (microVM ~0,5 dtk, exit fail-closed, browser sendiri, nol akses ke host) dengan pratinjau ruang kerja desktop langsung" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVM Linux privat untuk agen AI.</strong><br />
  Jalankan agen coding atau browser terisolasi dalam ~0,5 dtk di macOS &amp; Linux: jaringan fail-closed, browser sendiri, nol akses ke host.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetri: opt-in (nonaktif secara default)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.vi.md">Tiếng Việt</a> · <b>Bahasa Indonesia</b> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Unduh</a> · <a href="https://docs.anclav.sh/">Dokumentasi</a> · <a href="https://anclav.sh/privacy/">Browser Privat</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">Perbandingan</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Situs Web</a></strong>
</p>

## Fitur

<table>
<tr>
<td width="50%" valign="middle">

### Satu agen. Satu mesin.

Setiap profil menjalankan microVM Debian 13 miliknya sendiri dalam \~0.5 s. Jalankan beberapa profil secara berdampingan pada satu perangkat.

- **Cold boot \~0.5 s.** Kernel Linux terpisah per profil pada Apple Silicon atau Linux KVM.
- **\~79 MiB per profil.** Disk copy-on-write dan reklamasi RAM langsung 16 KiB menjaga lima VM tetap ringan.
- **Terenkripsi dan dapat dipulihkan.** Disk AES-256, snapshot, dan kloning hanya dalam satu klik.

[Pelajari lebih lanjut →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Demo animasi anclav saat menyaring profil, membuka ruang kerja, dan memeriksa panel System dengan 4 core, RAM 4 GB, dan enkripsi disk AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Jaringan sendiri per VM. Nol kebocoran.

WireGuard, SOCKS5, SSH, HTTP, Tor, atau luring. Ketika koneksi terputus, trafik langsung dihentikan tanpa fallback ke host.

- **Exit khusus per VM.** Rute WireGuard, SOCKS5, SSH, HTTP, Tor, atau luring yang independen dengan DNS privat.
- **Fail-closed ketat.** Jika exit terputus, seluruh trafik keluar berhenti seketika tanpa kembali ke jaringan host.

[Pelajari lebih lanjut →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Demo animasi Jaringan anclav menerapkan SOCKS5 Frankfurt melalui Quick proxy, memverifikasi isolasi fail-closed 0 kebocoran, menghentikan trafik saat putus dengan 0 B fallback host, dan memulihkan koneksi secara bersih" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Masuk sekali. Di dalam VM.

Browser Camoufox bawaan berjalan di jaringan profil sendiri, sehingga login langganan berfungsi langsung tanpa tagihan API.

- **Login langganan.** Claude, ChatGPT, Cursor, dan layanan lainnya masuk melalui browser milik profil.
- **Vault + isi otomatis 2FA.** Kata sandi dan kode TOTP tetap tersimpan di host dan terisi dalam satu klik.
- **Identitas bersih per profil.** Identitas perangkat keras, font, dan exit jaringan yang terpisah untuk setiap profil.

[Pelajari lebih lanjut →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Demo animasi Browser Terisolasi anclav menjalankan Camoufox dan menyalin kode TOTP 2FA aktif dari popover Vault yang hanya ada di host" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Pertahankan editor Anda. Isolasi setiap agen.

Hubungkan Orca, T3 Code, VS Code, Claude Desktop, atau klien SSH mana pun sementara agen berjalan di microVM miliknya sendiri.

- **vsock SSH, 0 port terbuka.** Terpasang otomatis ke \~/.ssh/config tanpa membuka soket TCP yang mendengarkan.
- **Sinkronisasi 2 arah BLAKE3.** Perubahan kode tersinkronisasi dalam milidetik, tanpa mount langsung ke host.
- **Perubahan berisiko ditahan.** Perubahan pada `.git/hooks`, `.mcp.json`, dan tugas editor menunggu tinjauan Anda.

Bekerja dengan Orca · T3 Code · VS Code · Claude Desktop · herdr · klien SSH apa saja

[Pelajari lebih lanjut →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Demo animasi Control Hub anclav membuka proyek terisolasi di editor lokal melalui virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Demo animasi Projects anclav membuka repositori tersinkronisasi dan meninjau diff .git/hooks yang ditahan" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Pindahkan beban berat ke server.

Jalankan profil 24/7 di Linux VPS mana saja: microVM penuh dengan KVM, atau mode Direct tanpa KVM.

- **KVM microVM.** Profil terisolasi yang sama, kini berjalan di server Anda.
- **Direct VPS.** Tidak ada KVM? Satu VPS menjadi satu profil lengkap dengan browser, port, dan jurnal permintaan.
- **Thin client.** Berjalan tanpa perlu mengunduh image lokal.

[Pelajari lebih lanjut →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Demo animasi Server Jarak Jauh anclav menampilkan microVM KVM eu-arm-01 dan Direct VPS ch-vps-02, membuka host KVM, serta menjalankan pemeriksaan kesehatan" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP dua arah: kendalikan anclav atau jalankan alat host.

Hubungkan Claude Code, Codex, atau Antigravity melalui MCP lokal, otomatisasi profil dari CLI, dan berikan agen di dalam VM akses terkendali ke alat di komputer Anda.

- **`anclav mcp` (host → VM).** 7 alat host di microVM lokal, Remote KVM, dan Direct VPS, ditambah kontrol Camoufox opt-in dengan `Stop agent`.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Menjalankan alat yang diizinkan seperti Xcode / `swift`, Blender, `cargo`, `node`, `python3` di komputer Anda dari dalam VM terisolasi — di dalam sandbox OS host (`seatbelt`/`bubblewrap`) pada salinan proyek.
- **Kartu persetujuan ringkas.** Pilih **Tanya setiap kali**, **Untuk sesi ini**, atau **Selalu**, dengan reset otomatis saat skrip build berubah.

[Pelajari lebih lanjut →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Demo animasi anclav mengaktifkan Allow AI agent control di pengaturan Browser, membuka Camoufox dengan status Agent active, dan mengklik Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Demo animasi anclav Computer Tools MCP Bridge menampilkan kartu persetujuan ringkas untuk menjalankan alat host di sandbox OS pada salinan proyek" width="100%" /></picture></a>
</td>
</tr>
</table>

**Juga tersedia di dalam paket:**

- **[Tiga Preset Bawaan](https://anclav.sh/privacy/)**: beralih antara `AI Agent`, `Private Browser`, dan `Clean Linux` (tanpa alat AI, tanpa browser, mode luring opsional).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: pindahkan sesi browser dan cookie secara bersih antarprofil tanpa menyentuh profil browser di host.
- **[Bundel `.anclav` Terenkripsi](https://docs.anclav.sh/cli-reference/)**: ekspor dan pulihkan profil lengkap sebagai arsip streaming Argon2id + XChaCha20-Poly1305.
- **[Pemeriksaan Isolasi & Kesiapan (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` memeriksa 27 fakta isolasi luring di dalam guest, `anclav probe <id> --reputation` memeriksa IP exit, negara, dan reputasi IP melalui exit profil, sementara `anclav ready <id>` menjalankan pemeriksaan kesiapan menyeluruh.
- **[Pembaruan Otomatis Bertanda Tangan Ed25519](https://anclav.sh/download/)**: pembaruan terverifikasi bawaan untuk macOS `.app` dan Linux `.AppImage` sambil menjaga VM yang aktif tetap berjalan.
- **[MCP Dua Arah (`anclav mcp` & `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Panduan Penyiapan Agen (`/agent.md`)](https://anclav.sh/agent.md)**: 7 alat stdio host (tanpa akses rahasia, tanpa perintah hapus, kontrol browser opt-in dengan tombol `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) untuk menjalankan alat host yang diizinkan di sandbox OS (`seatbelt`/`bubblewrap`) dengan kartu persetujuan ringkas, ditambah panduan instalasi dan verifikasi 1-prompt yang dapat dibaca mesin.
- **[Telemetri Opt-in & Tanpa Root](https://anclav.sh/privacy-policy/)**: telemetri anonim yang sepenuhnya opt-in (nonaktif secara default) dengan pratinjau JSON langsung sebelum diaktifkan, nol IP/PII/kode/path/kunci, menghormati `DO_NOT_TRACK` dan `ANCLAV_NO_TELEMETRY`, serta laporan kesalahan manual hanya dengan klik disertai pratinjau dan penyuntingan; tanpa akun dan tanpa `sudo`.

---

## Bekerja dengan editor & agen Anda

7 IDE dengan pembukaan folder SSH 1-klik, 8 manajer AI dengan penyiapan SSH terpandu, pengalih `CLI | Desktop` bawaan untuk Claude Code, Codex, dan OpenCode, serta 7 CLI harness bawaan (ditambah agen SSH / CLI apa saja di dalam Debian 13).

<p>
  <strong>IDE SSH 1-klik:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Manajer AI (SSH terpandu):</strong><br />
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
  <strong>7 CLI Harness Bawaan di dalam VM (ditambah pengalih <code>CLI | Desktop</code> untuk Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ agen SSH / CLI apa saja</kbd>
</p>

---

## Instalasi

Tersedia untuk **macOS 15+ (Apple Silicon)** dan **Linux (`x86_64` & `arm64` melalui KVM)**.

- **[Unduh dari anclav.sh/download](https://anclav.sh/download/)** (`.dmg` untuk macOS, `.AppImage` / `.deb` / tarball CLI untuk Linux; pembaruan otomatis bertanda tangan Ed25519 bawaan untuk macOS `.app` dan Linux `.AppImage` menjaga VM yang berjalan tetap aktif) atau ambil aset langsung dari **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Pemasang satu baris universal (macOS & Linux, aplikasi Desktop + CLI, memverifikasi SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Pemasang satu baris khusus CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Homebrew di macOS (Homebrew 7+, aplikasi Desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Homebrew khusus CLI di macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** rilis saat ini belum ditandatangani. Setelah memasang lewat `.dmg` atau Homebrew, jalankan sekali `xattr -dr com.apple.quarantine /Applications/anclav.app` (atau gunakan skrip `curl` di atas yang otomatis menghapus karantina).

```bash
# Mulai cepat
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP dua arah: `anclav mcp` & `computer-tools` MCP Bridge

#### 1. Kendalikan anclav dari host (`anclav mcp`)

Aktifkan server `anclav mcp` sisi host di `Settings -> Integrations` atau tambahkan ke klien MCP lokal mana saja, atau arahkan agen Anda langsung ke **[anclav.sh/agent.md](https://anclav.sh/agent.md)** untuk instalasi dan penyiapan dalam 1 prompt:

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

Menyediakan 7 alat host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) hanya melalui stdio host dan bekerja dengan Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code, serta Claude Desktop: tanpa aksi hapus, nol akses ke rahasia Vault atau cookie mentah, serta kontrol browser opt-in per profil dengan tombol hentikan instan `Stop agent`.

#### 2. Jalankan alat host dari dalam VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) menyediakan shim `PATH` transparan di dalam guest untuk microVM lokal, Remote KVM, dan Direct VPS, sehingga agen di dalam VM dapat menjalankan alat yang diizinkan seperti Xcode / `swift`, Blender, `cargo`, `node`, dan `python3` di komputer Anda. Setiap eksekusi berjalan di sandbox OS host (`seatbelt`/`bubblewrap`) pada salinan proyek, menampilkan kartu persetujuan ringkas (**Tanya setiap kali** / **Untuk sesi ini** / **Selalu**) dengan reset otomatis saat skrip build diubah, serta notifikasi OS dan lencana bilah menu.

---

## Peta Jalan

- [x] **macOS 15+ (Apple Silicon)**: Aplikasi desktop + Rust CLI, microVM Debian 13 ~0.5 s, jaringan fail-closed smoltcp, Camoufox + Vault, sinkronisasi BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: Dukungan KVM asli (`.AppImage`, `.deb`, tarball CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 alat MCP & `anclav browser` CLI**: Kontrol browser RFB/X11 asli melalui `view.sock` (`isTrusted: true`, nol WebDriver/CDP, opt-in per profil, `Stop agent` 1-klik)
- [x] **Server Linux Jarak Jauh + Thin Client**: Linux VPS `x86_64` atau `arm64` mana saja melalui microVM KVM (`--mode vm`) atau Direct VPS (`--mode direct`, `1 VPS = 1 profil`, Terminal, Explorer, karantina `.git/hooks`, Browser, Port, Proses, Jurnal Permintaan, dan `anclav mcp`) tanpa mengunduh image VM lokal
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, paritas Direct VPS & UI baru**: `computer-tools` MCP Bridge (`rmcp v3` + shim `PATH` di sandbox OS dengan persetujuan UI ringkas), paritas Direct VPS `x86_64`/`arm64` + instalasi browser 1-klik, UI baru dengan grafik mulus, dan telemetri anonim yang sepenuhnya opt-in (nonaktif secara default)
- [ ] **`v0.4.0` — Windows desktop & CLI** (Rilis berikutnya)
- [ ] **VM rahasia berbasis perangkat keras (AMD SEV-SNP / Intel TDX)** (Direncanakan)
- [ ] **Bridge port `127.0.0.1` KVM jarak jauh** (sudah berfungsi secara lokal dan di Direct VPS) (Direncanakan)
- [ ] **Paket Linux `.rpm` / AUR** (Direncanakan)

---

## Komunitas & Tautan

- **Diskusi:** Ajukan pertanyaan dan bagikan konfigurasi Anda di [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Masalah & Keamanan:** Laporkan bug di [Issues](https://github.com/anclav-dev/anclav/issues) atau laporkan kerentanan secara privat melalui [SECURITY.md](../../SECURITY.md).
- **Dokumentasi:** Arsitektur lengkap, model ancaman, dan panduan CLI di [docs.anclav.sh](https://docs.anclav.sh/).
- **Perbandingan:** Perbandingan jujur melawan Docker, OrbStack, sandbox cloud, dan alat browser di [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** Kanal berbahasa Rusia di [t.me/anclav_sh](https://t.me/anclav_sh).
- **Email:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Lisensi

anclav bersifat sumber terbuka di bawah lisensi [AGPL-3.0-only](../../LICENSE). Lisensi komersial bagi organisasi dengan kebutuhan di luar AGPL-3.0 tersedia di [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) dan di [anclav.sh/pricing](https://anclav.sh/pricing/).
