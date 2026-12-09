<div align="center">
  <img src="docs/assets/minkey-logo.png" alt="MinKey Logo" width="128" height="128" />
  <h1>MinKey — Bộ gõ Tiếng Việt Thế hệ Mới</h1>
  <p><strong>Hiệu năng lõi Rust thuần túy · Giao diện Kính mờ Tauri v2 · Trợ lý AI Ngữ cảnh Tại chỗ</strong></p>
  <p>Thiết kế &amp; Phát triển bởi <strong>Quốc Minh</strong></p>

  <p>
    <a href="https://github.com/pqminh-4/MinKey/releases/latest">
      <img src="https://img.shields.io/github/v/release/pqminh-4/MinKey?style=for-the-badge&color=4F46E5&label=Download" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Core-Rust%202024-06B6D4?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Desktop-Tauri%20v2%20%2B%20React%2019-6366F1?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0284C7?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge" alt="MIT License" />
    </a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/dashboard-preview.png" alt="MinKey Dashboard Glassmorphism UI" width="880" />
</p>

## Tính năng Nổi bật

### 1. Lõi Gõ Tiếng Việt Đa nền tảng viết bằng Rust (`minkey-core`)
- **Đầy đủ kiểu gõ**: Hỗ trợ **Telex**, **Simple Telex**, **VNI**, **VIQR**, và **Custom Keymap 12 phím** tuỳ chỉnh theo thói quen cá nhân.
- **Đặt dấu chính xác theo hình vị học**: Tách âm tiết 5 thành phần (*Âm đầu · Âm đệm · Âm chính · Âm cuối · Thanh điệu*), hỗ trợ **Chuẩn mới (`hoà, thuỷ`)** và **Chuẩn cũ (`hòa, thủy`)**, xử lý chuẩn `qu`, `gi`, `thuở/thưởng`, `huơ/hương/hươu`, `khuỷu`, `xoong`.
- **Tự khôi phục Tiếng Anh thông minh**: Tự nhận diện âm vị ngoài tiếng Việt để giữ nguyên từ tiếng Anh & lập trình (`window`, `raw`, `view`, `user`, `function`, `string`, `root`, `pass`, `download`...) mà không cần chuyển chế độ thủ công.
- **Khôi phục thông minh khi bấm Backspace**: Xoá ký tự gõ nhầm (số, dấu câu, khoảng trắng, lỗi chính tả) rồi gõ tiếp dấu vẫn ghép chuẩn mượt mà (`"la2"` + `Backspace` + `"f"` → `"là"`).
- **Chuyển mã 2 chiều & Dynamic Snippets**: Hỗ trợ `Unicode NFC`, `Unicode Tổ hợp NFD`, `VNI Windows`, `TCVN3 (ABC)`, `CP1258`, đổi kiểu chữ/xoá dấu; gõ tắt động hỗ trợ `{{date}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}` và nhập/xuất trực tiếp bảng gõ tắt **UniKey / EVKey**.

### 2. Tầng Hệ thống Windows Tốc độ Micro-giây (`minkey-platform-win`)
- **Độ trễ Hook `< 25 µs`**: `WH_KEYBOARD_LL` + `WH_MOUSE_LL` chạy trên luồng ưu tiên cao, hỗ trợ chuyển nhanh `Ctrl + Shift` thông minh (chỉ chuyển khi nhả phím, không xung đột `Ctrl+Shift+P/T`), `Alt + Z` và `Ctrl + Shift + Space`.
- **Khử lỗi lặp chữ chính xác trên Trình duyệt & Excel**: Sử dụng MSAA Focus (`EVENT_OBJECT_FOCUS`) để tự động áp dụng khử gợi ý trên thanh địa chỉ/tìm kiếm trình duyệt (Chrome, Edge, Brave, Cốc Cốc, Firefox) & Excel, đồng thời giữ `SendInput` thuần siêu mượt trong Google Docs, Notion và các ô nhập chuẩn.
- **Smart Per-App & Game Fullscreen Bypass**: Tự ghi nhớ trạng thái Việt/Anh riêng từng ứng dụng, hiển thị icon `.exe` thật và tự nhả hook khi chơi game toàn màn hình.
- **Spatial Glass Floating Caret HUD & System Tray 4× SSAA TrueType**: Huy hiệu kính mờ 60fps không chiếm tiêu điểm hiển thị cạnh con trỏ soạn thảo cùng biểu tượng khay hệ thống `V` / `E` siêu nét.

<p align="center">
  <img src="docs/assets/spatial-hud-preview.png" alt="Spatial Glass Floating Caret HUD" width="440" />
  <img src="docs/assets/tray-badges-preview.png" alt="System Tray 4x SSAA TrueType Badges" width="420" />
</p>

### 3. AI Inline Assistant — Hỗ trợ Đăng nhập Không cần API Key (`minkey-ai`)
Nhấn **`Ctrl + Shift + Space`** ở bất kỳ ứng dụng nào để thêm dấu, sửa chính tả ngữ cảnh, dịch song ngữ Việt ↔ Anh, nâng cấp văn phong chuyên nghiệp hoặc viết gọn lại câu văn:
- **Đăng nhập Web trực tiếp (`Gemini Web` & `ChatGPT Web`)**: Lưu phiên đăng nhập vĩnh viễn trong WebView2 Companion chính chủ — hoàn toàn không cần API Key.
- **Cầu nối CLI OAuth chính chủ (`Antigravity CLI agy` & `OpenAI Codex CLI`)**: Chạy ngầm không chớp terminal và thay thế văn bản tại chỗ chỉ bằng 1 phím `Enter`.
- **Tuỳ chọn Nâng cao & Offline**: Hỗ trợ Google Gemini API, OpenAI/OpenRouter (lưu khoá bảo mật trong Windows Credential Manager) và **Local AI 100% Offline** (Ollama / LM Studio).

<p align="center">
  <img src="docs/assets/ai-command-bar-preview.png" alt="MinKey AI Command Bar" width="580" />
</p>

### 4. Giao diện Fluent Modern, Chế độ Máy cấu hình yếu & Tự Bảo Vệ Bộ Gõ 24/7 (`v0.4.0`)
- **Giao diện Fluent Modern / Linear-style (Dark & Light + 5 màu nhấn Accent)**: Hệ thống Design Tokens chuẩn hóa cho chế độ Tối (*Obsidian Graphite*) và Sáng (*Porcelain Studio*), hỗ trợ chọn 5 màu nhấn (Sapphire, Indigo, Emerald, Amber, Rose) đồng bộ xuyên suốt Dashboard, AI Command Bar, Command Palette, Update Modal và Floating Caret HUD.
- **Chế độ Hiệu năng 3 mức (`Tự động` / `Đẹp đầy đủ` / `Siêu nhẹ cho Máy yếu`)**: Tự nhận diện RAM, luồng CPU, Windows 10/11, hiệu ứng OS & RDP để tối ưu tức thì. Chế độ **Đẹp đầy đủ** ưu tiên **Windows 11 Mica** mượt mà; chế độ **Siêu nhẹ (Lite)** tắt 100% DWM blur (nền đặc 60fps khi kéo cửa sổ), tắt toàn bộ animation/shadow (0ms), chuyển Floating HUD sang vẽ 1-frame không timer 60fps, hạ mức RAM WebView2 và ngắt IPC soi phím khi không gõ Sandbox — kèm nút chuyển nhanh 1 chạm ngay trên thanh tiêu đề.
- **Smart WebView2 Suspend & Mở từ System Tray tức thì (<0.1s, không màn hình trống)**: Khi ẩn cửa sổ về khay hệ thống, MinKey tự đóng băng WebView2 bằng API `TrySuspend()` + `SetMemoryUsageTargetLevel(LOW)` và ngắt 100% IPC nền (CPU = 0%, giảm 60–80% RAM). Chế độ **Eco RAM** và lần mở đầu dùng `Bootstrap Injection` + `Ready-to-Show` + tách chunk lazy.
- **Tự bảo vệ Hook 24/7, Tự khởi động ẩn quyền Admin (`--minimized`) & Tự cập nhật Ed25519**: Tự chữa lành kẹt phím bổ trợ sau `Win+L` / UAC / Sleep, Watchdog tự khôi phục `WH_KEYBOARD_LL`, Task Scheduler 2.0 COM không UAC, và tự cập nhật OTA có xác thực chữ ký mật mã Ed25519 cho cả bản NSIS/MSI lẫn Portable.

---

## Tải xuống & Cài đặt (Windows 10 / 11 x64)

Tải trực tiếp bản phát hành mới nhất tại trang **[GitHub Releases](https://github.com/pqminh-4/MinKey/releases/latest)**:

| Phiên bản | Mô tả | Khuyên dùng |
| :--- | :--- | :--- |
| **`MinKey_0.3.3_x64-setup.exe`** | Bộ cài đặt nhanh NSIS (`perMachine` vào `Program Files`) hỗ trợ **tự động cập nhật OTA** & gỡ cài đặt dọn sạch Task/Registry | **Khuyên dùng nhất** |
| **`MinKey_0.3.3_x64_en-US.msi`** | Gói cài đặt Windows Installer (MSI) hỗ trợ tự động cập nhật OTA | Doanh nghiệp / triển khai hàng loạt |
| **`MinKey_0.3.3_x64_portable.exe`** | Bản chạy độc lập 1 file duy nhất (hỗ trợ tự cập nhật Portable có xác thực Ed25519 `.sig`) | Mang theo USB / chạy thử nhanh |

---

## Kiến trúc Dự án (Workspace Architecture)

```text
MinKey/
├── crates/
│   ├── minkey-core/           # Lõi ngôn ngữ thuần Rust (OS-agnostic: Telex/VNI/VIQR, AST, Snippets, Charsets)
│   ├── minkey-platform-win/   # Win32 Hook, Atomic SendInput, Smart Per-App, Spatial HUD, 4x SSAA System Tray
│   └── minkey-ai/             # AI Inline Assistant (Web Companion, Antigravity/Codex CLI OAuth, API & Ollama)
├── src-tauri/                 # Tauri v2 Desktop Host, Acrylic Vibrancy, Smart WebView2 Suspend & Eco RAM
├── src/                       # React 19 + TypeScript + Tailwind CSS v4 Glassmorphism UI (Code-split)
└── scripts/                   # Công cụ xuất bộ App Icon .ico 7 kích thước & ảnh thương hiệu NSIS/WiX
```

---

## Hướng dẫn Phát triển & Biên dịch từ Mã nguồn

### Yêu cầu môi trường
- **Rust** (`stable-x86_64-pc-windows-msvc`, Edition 2024)
- **Node.js** `>= 20` và **pnpm** `>= 9`
- **Windows 10 / 11** (WebView2 Runtime có sẵn trên Windows 11)

### Lệnh thường dùng

```powershell
# 1. Cài đặt dependencies Frontend
pnpm install

# 2. Chạy môi trường phát triển (Hot Reload)
pnpm tauri dev

# 3. Kiểm tra tĩnh & chạy toàn bộ bộ kiểm thử tự động (44/44 tests)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm run typecheck

# 4. Đóng gói bản chạy độc lập (Portable .exe)
pnpm tauri build --no-bundle

# 5. Đóng gói trọn bộ cài đặt Windows (.exe NSIS & .msi)
pnpm tauri build
```

---

## Tác giả & Bản quyền

- **Tác giả**: **Quốc Minh** ([@pqminh-4](https://github.com/pqminh-4))
- **Giấy phép**: Phát hành theo giấy phép [MIT License](LICENSE).
