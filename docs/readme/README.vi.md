<p align="center">
  <a href="https://anclav.sh/">
    <picture>
      <source srcset="../../.github/assets/hero-banner.webp" type="image/webp">
      <img src="../../.github/assets/hero-banner.png" alt="anclav: Không gian làm việc Linux riêng tư cho AI agent (microVM ~0,5 giây, lối ra fail-closed, trình duyệt riêng, không truy cập máy host) kèm xem trước giao diện desktop trực tiếp" width="960" />
    </picture>
  </a>
</p>

<h1 align="center">anclav</h1>

<p align="center">
  <strong>MicroVM Linux riêng tư cho tác tử AI.</strong><br />
  Chạy tác tử lập trình hoặc trình duyệt cô lập trong ~0,5 giây trên macOS &amp; Linux: mạng fail-closed, trình duyệt riêng, không truy cập máy chủ.
</p>

<p align="center">
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-222226?style=flat" alt="License: AGPL-3.0-only" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases/latest"><img src="https://img.shields.io/github/v/release/anclav-dev/anclav?style=flat&amp;label=release&amp;color=dd6300" alt="Latest release" /></a>
  <a href="https://github.com/anclav-dev/anclav/releases"><img src="https://img.shields.io/github/downloads/anclav-dev/anclav/total?style=flat&amp;label=downloads&amp;color=16a34a" alt="GitHub downloads" /></a>
  <a href="https://github.com/anclav-dev/anclav/stargazers"><img src="https://img.shields.io/github/stars/anclav-dev/anclav?style=flat&amp;label=stars&amp;color=dd6300" alt="GitHub stars" /></a>
  <a href="https://t.me/anclav_sh"><img src="https://img.shields.io/badge/Telegram-@anclav__sh-222226?style=flat&amp;logo=telegram&amp;logoColor=white" alt="Telegram @anclav_sh" /></a>
  <a href="https://anclav.sh/privacy-policy/"><img src="https://img.shields.io/badge/telemetry-opt--in%20(off)-16a34a?style=flat" alt="Telemetry: tự chọn tham gia (tắt mặc định)" /></a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.de.md">Deutsch</a> · <a href="README.fr.md">Français</a> · <a href="README.pt-BR.md">Português</a><br />
  <a href="README.it.md">Italiano</a> · <a href="README.pl.md">Polski</a> · <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.nl.md">Nederlands</a> · <b>Tiếng Việt</b> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a>
</p>

<p align="center">
  <strong><a href="https://anclav.sh/download/">Tải xuống</a> · <a href="https://docs.anclav.sh/">Tài liệu</a> · <a href="https://anclav.sh/privacy/">Trình duyệt riêng tư</a> · <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp">MCP</a> · <a href="https://docs.anclav.sh/cli-reference/">CLI</a> · <a href="https://anclav.sh/comparisons/">So sánh</a> · <a href="https://t.me/anclav_sh">Telegram</a> · <a href="https://anclav.sh/">Trang web</a></strong>
</p>

## Tính năng

<table>
<tr>
<td width="50%" valign="middle">

### Một agent. Một máy riêng.

Mỗi hồ sơ khởi động một microVM Debian 13 riêng trong \~0.5 s. Chạy song song nhiều môi trường ngay trên một thiết bị.

- **Khởi động nguội \~0.5 s.** Nhân Linux tách biệt cho từng hồ sơ trên Apple Silicon hoặc Linux KVM.
- **\~79 MiB mỗi hồ sơ.** Ổ đĩa copy-on-write và cơ chế thu hồi RAM trực tiếp 16 KiB giúp chạy năm VM cùng lúc vẫn nhẹ nhàng.
- **Mã hóa và khôi phục nhanh.** Ổ đĩa mã hóa AES-256, tạo snapshot và nhân bản chỉ với một cú nhấp chuột.

[Tìm hiểu thêm →](https://docs.anclav.sh/architecture/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/architecture/"><picture><source srcset="../../.github/assets/features/microvms.webp" type="image/webp"><img src="../../.github/assets/features/microvms.png" alt="Bản demo động của anclav minh họa lọc hồ sơ, mở không gian làm việc và kiểm tra ngăn System với 4 lõi CPU, 4 GB RAM và mã hóa ổ đĩa AES-256" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Mạng riêng cho từng VM. Không rò rỉ.

Hỗ trợ WireGuard, SOCKS5, SSH, HTTP, Tor hoặc ngoại tuyến. Khi kết nối bị ngắt, toàn bộ lưu lượng dừng hẳn và không quay về mạng máy host.

- **Lối ra chuyên biệt cho từng VM.** Tuyến WireGuard, SOCKS5, SSH, HTTP, Tor hoặc ngoại tuyến độc lập kèm DNS riêng tư.
- **Fail-closed nghiêm ngặt.** Nếu lối ra bị gián đoạn, lưu lượng đi ra lập tức bị chặn mà không rơi về mạng máy host.

[Tìm hiểu thêm →](https://docs.anclav.sh/network-exits/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/network-exits/"><picture><source srcset="../../.github/assets/features/network.webp" type="image/webp"><img src="../../.github/assets/features/network.png" alt="Bản demo động phần Mạng của anclav áp dụng SOCKS5 Frankfurt qua Quick proxy, xác minh cô lập fail-closed không rò rỉ, chặn lưu lượng khi mất kết nối với 0 B quay về máy host và khôi phục sạch sẽ" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Đăng nhập một lần. Ngay bên trong VM.

Trình duyệt Camoufox tích hợp chạy trên mạng riêng của hồ sơ, giúp đăng nhập bằng gói thuê bao sẵn có mà không tốn phí API.

- **Đăng nhập bằng gói thuê bao.** Claude, ChatGPT, Cursor và nhiều dịch vụ khác đăng nhập trực tiếp qua trình duyệt của hồ sơ.
- **Vault + tự động điền 2FA.** Mật khẩu và mã TOTP chỉ lưu trên máy host và điền vào chỉ với một cú nhấp chuột.
- **Danh tính sạch cho từng hồ sơ.** Định danh phần cứng, phông chữ và lối ra mạng tách biệt cho mỗi hồ sơ.

[Tìm hiểu thêm →](https://docs.anclav.sh/device-persona-and-browser/)

</td>
<td width="50%">
  <a href="https://anclav.sh/privacy/"><picture><source srcset="../../.github/assets/features/browser.webp" type="image/webp"><img src="../../.github/assets/features/browser.png" alt="Bản demo động Trình duyệt cô lập của anclav chạy Camoufox và sao chép mã 2FA TOTP trực tiếp từ cửa sổ Vault chỉ lưu trên máy host" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Giữ nguyên trình soạn thảo. Cô lập mọi agent.

Kết nối Orca, T3 Code, VS Code, Claude Desktop hoặc bất kỳ trình khách SSH nào trong khi agent chạy bên trong microVM riêng.

- **vsock SSH, 0 cổng mở.** Tự động cấu hình vào \~/.ssh/config mà không mở bất kỳ socket TCP lắng nghe nào.
- **Đồng bộ 2 chiều bằng BLAKE3.** Thay đổi mã nguồn đồng bộ trong vài mili giây, không cần gắn trực tiếp thư mục máy host.
- **Giữ lại các chỉnh sửa rủi ro.** Thay đổi đối với `.git/hooks`, `.mcp.json` và tác vụ trình soạn thảo sẽ tạm dừng chờ bạn xem xét.

Hoạt động với Orca · T3 Code · VS Code · Claude Desktop · herdr · bất kỳ trình khách SSH nào

[Tìm hiểu thêm →](https://docs.anclav.sh/ssh-and-workspaces/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/editors.webp" type="image/webp"><img src="../../.github/assets/features/editors.png" alt="Bản demo động Control Hub của anclav mở dự án cô lập trong trình soạn thảo cục bộ qua virtio-vsock" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/"><picture><source srcset="../../.github/assets/features/sync.webp" type="image/webp"><img src="../../.github/assets/features/sync.png" alt="Bản demo động Projects của anclav mở rộng kho lưu trữ đã đồng bộ và xem xét bản diff .git/hooks đang được giữ lại" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Chuyển tác vụ nặng lên máy chủ.

Chạy hồ sơ 24/7 trên bất kỳ Linux VPS nào: đầy đủ microVM khi có KVM, hoặc chế độ Direct khi không có KVM.

- **KVM microVM.** Vẫn là các hồ sơ cô lập quen thuộc, nhưng vận hành trực tiếp trên máy chủ của bạn.
- **Direct VPS.** Không có KVM? Một VPS trở thành một hồ sơ hoàn chỉnh với trình duyệt, quản lý cổng và nhật ký yêu cầu.
- **Thin client.** Hoạt động mà không cần tải image về máy cục bộ.

[Tìm hiểu thêm →](https://docs.anclav.sh/remote-servers/)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/remote-servers/"><picture><source srcset="../../.github/assets/features/remote-kvm.webp" type="image/webp"><img src="../../.github/assets/features/remote-kvm.png" alt="Bản demo động Máy chủ từ xa của anclav hiển thị các KVM microVM trên eu-arm-01 và Direct VPS ch-vps-02, mở rộng máy chủ KVM và chạy kiểm tra tình trạng" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### MCP hai chiều: điều khiển anclav hoặc chạy công cụ trên máy host.

Kết nối Claude Code, Codex hoặc Antigravity qua MCP cục bộ, tự động hóa hồ sơ bằng CLI và cấp cho agent trong VM quyền chạy công cụ trên máy bạn trong hộp cát an toàn.

- **`anclav mcp` (host → VM).** 7 công cụ phía host cho microVM cục bộ, KVM từ xa và Direct VPS, kèm điều khiển Camoufox tùy chọn với nút `Stop agent`.
- **`computer-tools` MCP Bridge (`rmcp v3`, VM → host).** Chạy các công cụ trong danh sách cho phép như Xcode / `swift`, Blender, `cargo`, `node`, `python3` trên máy tính của bạn từ bên trong VM cô lập — trong hộp cát HĐH của máy host (`seatbelt`/`bubblewrap`) trên bản sao dự án.
- **Thẻ phê duyệt gọn nhẹ.** Chọn **Hỏi mỗi lần**, **Cho phiên này** hoặc **Luôn cho phép**, tự động đặt lại khi tệp script build thay đổi.

[Tìm hiểu thêm →](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)

</td>
<td width="50%">
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-browser.webp" type="image/webp"><img src="../../.github/assets/features/mcp-browser.png" alt="Bản demo động của anclav bật Allow AI agent control trong cài đặt Browser, mở Camoufox với trạng thái Agent active và nhấn Stop agent" width="100%" /></picture></a>
  <br />
  <a href="https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp"><picture><source srcset="../../.github/assets/features/mcp-host-tools.webp" type="image/webp"><img src="../../.github/assets/features/mcp-host-tools.png" alt="Bản demo động của anclav Computer Tools MCP Bridge với thẻ phê duyệt gọn nhẹ để chạy công cụ máy host trong hộp cát HĐH trên bản sao dự án" width="100%" /></picture></a>
</td>
</tr>
</table>

**Còn có sẵn trong bộ công cụ:**

- **[Ba cấu hình sẵn tích hợp](https://anclav.sh/privacy/)**: chuyển đổi giữa `AI Agent`, `Private Browser` và `Clean Linux` (không công cụ AI, không trình duyệt, tùy chọn chế độ ngoại tuyến).
- **[Session Transfer v2](https://docs.anclav.sh/device-persona-and-browser/)**: di chuyển phiên duyệt web và cookie gọn gàng giữa các hồ sơ mà không đụng tới hồ sơ trình duyệt trên máy host.
- **[Gói `.anclav` được mã hóa](https://docs.anclav.sh/cli-reference/)**: xuất và khôi phục toàn bộ hồ sơ dưới dạng tệp nén luồng Argon2id + XChaCha20-Poly1305.
- **[Kiểm tra cô lập & mức sẵn sàng (`anclav probe`, `anclav ready`)](https://docs.anclav.sh/security-model/)**: `anclav probe` kiểm tra 27 yếu tố cô lập ngoại tuyến bên trong máy khách, `anclav probe <id> --reputation` kiểm tra IP lối ra, quốc gia và độ uy tín IP qua lối ra của hồ sơ, còn `anclav ready <id>` chạy kiểm tra sẵn sàng đầu-cuối.
- **[Trình tự động cập nhật ký số Ed25519](https://anclav.sh/download/)**: cơ chế cập nhật đã xác thực tích hợp sẵn cho macOS `.app` và Linux `.AppImage` mà vẫn giữ nguyên các VM đang chạy.
- **[MCP hai chiều (`anclav mcp` & `computer-tools` MCP Bridge)](https://docs.anclav.sh/ssh-and-workspaces/#host-side-mcp-server-anclav-mcp)** & **[Hướng dẫn thiết lập cho agent (`/agent.md`)](https://anclav.sh/agent.md)**: 7 công cụ stdio phía máy host (không truy cập bí mật, không có lệnh xóa, quyền điều khiển trình duyệt chỉ bật khi cho phép kèm nút `Stop agent`), `computer-tools` MCP Bridge (`rmcp v3`) chạy các công cụ máy host được phép trong hộp cát HĐH (`seatbelt`/`bubblewrap`) với thẻ phê duyệt gọn nhẹ, cùng cẩm nang cài đặt và xác minh 1 câu lệnh dành cho máy đọc.
- **[Telemetry tự chọn & không cần Root](https://anclav.sh/privacy-policy/)**: telemetry ẩn danh hoàn toàn theo cơ chế tự chọn (tắt mặc định) có bản xem trước JSON trực tiếp trước khi bật, không thu thập IP/PII/mã nguồn/đường dẫn/khóa, tôn trọng `DO_NOT_TRACK` và `ANCLAV_NO_TELEMETRY`, báo cáo lỗi chỉ gửi khi bấm thủ công có xem trước và chỉnh sửa; không cần tài khoản hay `sudo`.

---

## Hoạt động với trình soạn thảo & agent của bạn

7 IDE hỗ trợ mở thư mục SSH chỉ với 1 cú nhấp chuột, 8 trình quản lý AI có hướng dẫn thiết lập SSH, bộ chuyển `CLI | Desktop` tích hợp cho Claude Code, Codex và OpenCode, cùng 7 CLI harness tích hợp sẵn (và bất kỳ SSH / CLI agent nào bên trong Debian 13).

<p>
  <strong>IDE mở SSH với 1 cú nhấp chuột:</strong><br />
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity" width="16" valign="middle" /> Antigravity</kbd></a> &nbsp;
  <a href="https://code.visualstudio.com"><kbd><img src="../../.github/assets/icons/vscode.svg" alt="VS Code" width="16" valign="middle" /> VS Code</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor" width="16" valign="middle" /></picture> Cursor</kbd></a> &nbsp;
  <a href="https://windsurf.com"><kbd><img src="../../.github/assets/icons/windsurf.svg" alt="Windsurf" width="16" valign="middle" /> Windsurf</kbd></a> &nbsp;
  <a href="https://kiro.dev"><kbd><img src="../../.github/assets/icons/kiro.svg" alt="Kiro" width="16" valign="middle" /> Kiro</kbd></a> &nbsp;
  <a href="https://vscodium.com"><kbd><img src="../../.github/assets/icons/vscodium.svg" alt="VSCodium" width="16" valign="middle" /> VSCodium</kbd></a> &nbsp;
  <a href="https://zed.dev"><kbd><img src="../../.github/assets/icons/zed.svg" alt="Zed" width="16" valign="middle" /> Zed</kbd></a> &nbsp;
</p>

<p>
  <strong>Trình quản lý AI (SSH có hướng dẫn):</strong><br />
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
  <strong>7 CLI Harness tích hợp sẵn trong VM (kèm bộ chuyển <code>CLI | Desktop</code> cho Claude Code, Codex &amp; OpenCode):</strong><br />
  <a href="https://docs.anthropic.com/en/docs/claude-code"><kbd><img src="../../.github/assets/icons/claude.svg" alt="Claude Code" width="16" valign="middle" /> Claude Code</kbd></a> &nbsp;
  <a href="https://openai.com/codex"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/openai-dark.svg"><img src="../../.github/assets/icons/openai-light.svg" alt="Codex CLI" width="16" valign="middle" /></picture> Codex CLI</kbd></a> &nbsp;
  <a href="https://antigravity.google"><kbd><img src="../../.github/assets/icons/antigravity.png" alt="Antigravity CLI" width="16" valign="middle" /> Antigravity CLI</kbd></a> &nbsp;
  <a href="https://github.com/features/copilot"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/copilot-dark.svg"><img src="../../.github/assets/icons/copilot-light.svg" alt="GitHub Copilot CLI" width="16" valign="middle" /></picture> GitHub Copilot CLI</kbd></a> &nbsp;
  <a href="https://cursor.com"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/cursor-dark.svg"><img src="../../.github/assets/icons/cursor-light.svg" alt="Cursor agent" width="16" valign="middle" /></picture> Cursor agent</kbd></a> &nbsp;
  <a href="https://www.kimi.com/code"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/kimi-dark.svg"><img src="../../.github/assets/icons/kimi-light.svg" alt="Kimi Code" width="16" valign="middle" /></picture> Kimi Code</kbd></a> &nbsp;
  <a href="https://opencode.ai"><kbd><picture><source media="(prefers-color-scheme: dark)" srcset="../../.github/assets/icons/opencode-dark.svg"><img src="../../.github/assets/icons/opencode-light.svg" alt="OpenCode" width="16" valign="middle" /></picture> OpenCode</kbd></a> &nbsp;
  <kbd>+ bất kỳ SSH / CLI agent nào</kbd>
</p>

---

## Cài đặt

Hỗ trợ **macOS 15+ (Apple Silicon)** và **Linux (`x86_64` & `arm64` qua KVM)**.

- **[Tải về từ anclav.sh/download](https://anclav.sh/download/)** (`.dmg` cho macOS, `.AppImage` / `.deb` / gói nén CLI cho Linux; trình tự động cập nhật ký số Ed25519 tích hợp cho macOS `.app` và Linux `.AppImage` giữ các VM đang chạy hoạt động liên tục) hoặc tải trực tiếp từ **[GitHub Releases](https://github.com/anclav-dev/anclav/releases/latest)**:

```bash
# Trình cài đặt một dòng đa nền tảng (macOS & Linux, ứng dụng Desktop + CLI, xác minh SHA-256)
curl -fsSL https://anclav.sh/install.sh | sh

# Trình cài đặt một dòng chỉ dành cho CLI (Linux)
curl -fsSL https://anclav.sh/install.sh | ANCLAV_CLI_ONLY=1 sh

# Cài qua Homebrew trên macOS (Homebrew 7+, ứng dụng Desktop + CLI)
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install --cask anclav-dev/tap/anclav

# Cài riêng CLI qua Homebrew trên macOS
brew tap anclav-dev/tap && brew trust anclav-dev/tap && brew install anclav-dev/tap/anclav-cli
```

> **macOS:** các bản phát hành hiện chưa được ký. Sau khi cài qua `.dmg` hoặc Homebrew, hãy chạy một lần `xattr -dr com.apple.quarantine /Applications/anclav.app` (hoặc dùng trình cài `curl` ở trên để tự động gỡ thuộc tính cách ly).

```bash
# Bắt đầu nhanh
anclav new work --encrypted
anclav set work --exit wireguard:work.conf --exit-pin country
anclav start work && anclav ready work && anclav probe work
anclav probe work --reputation
anclav ssh work
```

### MCP hai chiều: `anclav mcp` & `computer-tools` MCP Bridge

#### 1. Điều khiển anclav từ máy host (`anclav mcp`)

Bật máy chủ `anclav mcp` phía máy host trong `Settings -> Integrations` hoặc thêm vào bất kỳ trình khách MCP cục bộ nào, hay trỏ trực tiếp agent của bạn tới **[anclav.sh/agent.md](https://anclav.sh/agent.md)** để cài đặt và thiết lập bằng một câu lệnh duy nhất:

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

Chỉ cung cấp 7 công cụ máy host (`profiles`, `network`, `modules`, `browser`, `folders`, `servers`, `system`) qua stdio cục bộ và hoạt động với Claude Code, Codex, Antigravity, Orca, T3 Code, VS Code và Claude Desktop: không có thao tác xóa, không có quyền truy cập bí mật trong Vault hoặc cookie thô, cùng cơ chế bật điều khiển trình duyệt theo từng hồ sơ kèm nút ngắt khẩn cấp `Stop agent`.

#### 2. Chạy công cụ máy host từ bên trong VM (`computer-tools` MCP Bridge)

`computer-tools` MCP Bridge (`rmcp v3`) cung cấp các shim `PATH` trong suốt bên trong máy khách cho microVM cục bộ, KVM từ xa và Direct VPS, cho phép agent trong VM chạy các công cụ được phép như Xcode / `swift`, Blender, `cargo`, `node` và `python3` trên máy tính của bạn. Mỗi lần chạy đều nằm trong hộp cát HĐH của máy host (`seatbelt`/`bubblewrap`) trên bản sao dự án, hiển thị thẻ phê duyệt gọn nhẹ (**Hỏi mỗi lần** / **Cho phiên này** / **Luôn cho phép**), tự động đặt lại khi script build bị chỉnh sửa, kèm thông báo hệ điều hành và huy hiệu trên thanh menu.

---

## Lộ trình phát triển

- [x] **macOS 15+ (Apple Silicon)**: Ứng dụng desktop + Rust CLI, microVM Debian 13 ~0.5 s, mạng fail-closed bằng smoltcp, Camoufox + Vault, đồng bộ BLAKE3, `host-build`, `anclav mcp`
- [x] **Linux Desktop & CLI (`x86_64` & `arm64`)**: Hỗ trợ KVM gốc (`.AppImage`, `.deb`, gói nén CLI, `curl -fsSL https://anclav.sh/install.sh | sh`)
- [x] **7 công cụ MCP & `anclav browser` CLI**: Điều khiển trình duyệt RFB/X11 gốc qua `view.sock` (`isTrusted: true`, không WebDriver/CDP, bật theo từng hồ sơ, nút `Stop agent` 1 cú nhấp)
- [x] **Máy chủ Linux từ xa + Thin Client**: Chạy trên bất kỳ Linux VPS `x86_64` hoặc `arm64` nào qua KVM microVM (`--mode vm`) hoặc Direct VPS (`--mode direct`, `1 VPS = 1 hồ sơ`, hỗ trợ Terminal, Explorer, cách ly `.git/hooks`, Trình duyệt, Cổng mạng, Tiến trình, Nhật ký yêu cầu và `anclav mcp`) mà không cần tải VM image cục bộ
- [x] **`v0.3.9` — `computer-tools` MCP Bridge, ngang bằng Direct VPS & giao diện mới**: `computer-tools` MCP Bridge (`rmcp v3` + shim `PATH` trong hộp cát HĐH với thẻ phê duyệt gọn nhẹ), ngang bằng Direct VPS `x86_64`/`arm64` + cài trình duyệt 1 cú nhấp, giao diện thiết kế lại với biểu đồ mượt mà và telemetry ẩn danh hoàn toàn tự chọn (tắt mặc định)
- [ ] **`v0.4.0` — Windows desktop & CLI** (Bản phát hành tiếp theo)
- [ ] **VM bảo mật phần cứng (AMD SEV-SNP / Intel TDX)** (Đang lên kế hoạch)
- [ ] **Cầu nối cổng `127.0.0.1` cho KVM từ xa** (đã hoạt động ở chế độ cục bộ và trên Direct VPS) (Đang lên kế hoạch)
- [ ] **Gói `.rpm` / AUR cho Linux** (Đang lên kế hoạch)

---

## Cộng đồng & Liên kết

- **Thảo luận:** Đặt câu hỏi và chia sẻ cấu hình của bạn tại [GitHub Discussions](https://github.com/anclav-dev/anclav/discussions).
- **Báo lỗi & Bảo mật:** Báo cáo lỗi tại [Issues](https://github.com/anclav-dev/anclav/issues) hoặc thông báo lỗ hổng bảo mật riêng tư qua [SECURITY.md](../../SECURITY.md).
- **Tài liệu:** Kiến trúc đầy đủ, mô hình mối đe dọa và hướng dẫn CLI tại [docs.anclav.sh](https://docs.anclav.sh/).
- **So sánh:** Phân tích thẳng thắn sự đánh đổi so với Docker, OrbStack, sandbox đám mây và các công cụ trình duyệt tại [anclav.sh/comparisons](https://anclav.sh/comparisons/).
- **Telegram (RU):** Kênh tiếng Nga tại [t.me/anclav_sh](https://t.me/anclav_sh).
- **Email:** [contact@anclav.sh](mailto:contact@anclav.sh).

---

## Giấy phép

anclav là phần mềm mã nguồn mở theo giấy phép [AGPL-3.0-only](../../LICENSE). Giấy phép thương mại dành cho các tổ chức có yêu cầu ngoài phạm vi AGPL-3.0 được cung cấp tại [LICENSE-COMMERCIAL.md](../../LICENSE-COMMERCIAL.md) và [anclav.sh/pricing](https://anclav.sh/pricing/).
