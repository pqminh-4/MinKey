<div align="center">
  <img src="docs/assets/minkey-logo.png" alt="MinKey Logo" width="128" height="128" />
  <h1>MinKey — Bộ gõ Tiếng Việt Thế hệ Mới (100% Native Rust)</h1>
  <p><strong>Hiệu năng lõi Rust thuần túy · Giao diện VisionOS Glass Không WebView · Song ngữ VI/EN · Trợ lý AI Streaming Tại chỗ</strong></p>
  <p>Thiết kế &amp; Phát triển bởi <strong>Quốc Minh</strong></p>

  <p>
    <a href="https://github.com/pqminh-4/MinKey/releases/latest">
      <img src="https://img.shields.io/github/v/release/pqminh-4/MinKey?style=for-the-badge&color=6366F1&label=Download" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Core-Rust%202024-06B6D4?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/UI-Native%20Iced%200.14%20(Zero%20WebView)-6366F1?style=for-the-badge&logo=rust&logoColor=white" alt="Native Rust UI" />
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0284C7?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge&logoColor=white" alt="MIT License" />
    </a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/dashboard-preview.png" alt="MinKey VisionOS Focus — 100% Native Rust UI" width="880" />
</p>

## Tính năng Nổi bật

### 1. Giao diện 100% Native Rust — MinDesign v3.2 VisionOS Focus (Không WebView)
- **Loại bỏ hoàn toàn WebView2 / Chromium / Node.js**: Dựng thuần bằng **Rust (`iced 0.14` + `wgpu` DX12 DirectComposition / `tiny-skia` CPU)**, khởi động tức thì và tiết kiệm **80–90% RAM**.
- **5 chế độ vật liệu kính & 6 Shared Moods (WCAG AA)**:
  - **Vision Glass (Tối / Sáng)** với kính xuyên thấu Windows 11 DWM Acrylic / Clear Glass (`0-Blur`), **Obsidian Aurora**, **Luminous Pearl**, **Optical Lite** và **Theo Windows**.
  - **6 màu nhấn** (*Royal Iris, Borealis, Nebula, Emerald, Gold, Solar Rose*) đồng bộ giữa Dashboard, Floating AI Command Bar và Floating Caret HUD.
  - **Hỗ trợ song ngữ đầy đủ Tiếng Việt / English (`VI / EN`)** trên toàn bộ giao diện, Command Palette (`Ctrl+K`) và bảng phím tắt.
- **Chế độ Hiệu năng 3 mức (`Tự động` / `Đẹp đầy đủ GPU` / `Siêu nhẹ CPU 0 MB VRAM`) & Auto-Fallback**:
  - Tự đo phần cứng (RAM, CPU, Windows 10/11, RDP) và tự chuyển dự phòng an toàn sang `tiny-skia` nếu driver GPU gặp lỗi.
  - Tích hợp **Thống kê gõ phím**, **Trình xem & xuất báo cáo chẩn đoán**, **Quản lý Hồ sơ** (đổi tên, xuất/nhập gộp từng hồ sơ đơn lẻ, sao lưu toàn bộ) và **Portable Local Config**.

### 2. Lõi Gõ Tiếng Việt Thuần Rust (`minkey-core`)
- **Đầy đủ kiểu gõ**: **Telex**, **Simple Telex**, **VNI**, **VIQR** (gồm `\0`, `\d`), và **Custom Keymap 12 phím** có cảnh báo trùng phím.
- **Âm vị học & đặt dấu chính xác**: Tách âm tiết 5 thành phần (*Âm đầu · Âm đệm · Âm chính · Âm cuối · Thanh điệu*), hỗ trợ **Chuẩn mới (`hoà, thuỷ`)** và **Chuẩn cũ (`hòa, thủy`)**, xử lý chuẩn `qu`, `gi`, `quỵu`, `loẻng xoẻng`, `thuở/thưởng`, `ươ ↔ uô`.
- **Smart English Restore, Bảo vệ URL/Code & Từ điển Ngoại lệ**:
  - Tự giữ nguyên từ tiếng Anh, email, tên miền (`.vn`), biến lập trình (`my_var`), hỗ trợ từ điển ngoại lệ cá nhân (Unicode case-folding), **Auto-Capitalize** (cả VI & EN), nhấn **`Esc`** khôi phục từ gốc và **`Backspace`** hoàn tác gõ tắt vừa bung.
- **Chuyển mã 2 chiều & Dynamic Snippets**:
  - `Unicode NFC`, `Unicode NFD`, `VNI Windows`, `TCVN3 (ABC)`, `CP1258` kèm **Tự nhận diện bảng mã** và **Chuyển mã nhanh Clipboard**.
  - Gõ tắt đa dòng hỗ trợ `{{date}}`, `{{date:YYYY-MM-DD}}`, `{{datetime}}`, `{{weekday}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}`, tuỳ chọn **`Shift+Enter`** cho ứng dụng chat (Discord, Slack, Zalo, Teams, Telegram) và kéo-thả tệp `.txt` UniKey/EVKey (UTF-8 & UTF-16).

### 3. Tầng Hệ thống Windows Micro-giây (`minkey-platform-win`)
- **Độ trễ Hook `< 25 µs` & Trình ghi Phím tắt Toàn cục**: Hỗ trợ `Ctrl+Shift`, `Alt+Z`, `Alt+Shift`, ghi tổ hợp phím tuỳ chỉnh cho chuyển VI/EN, AI Command Bar & Chuyển mã Clipboard kèm cảnh báo xung đột; hỗ trợ cả bố cục bàn phím quốc tế (QWERTZ, AZERTY, Dvorak) qua `ToUnicodeEx`.
- **Định vị con trỏ UI Automation & Khử lặp chữ thông minh**: Worker MTA UI Automation (`IUIAutomationTextPattern2` + `ExpandToEnclosingUnit`) cho VS Code / Win11 Notepad / Discord cùng MSAA cho thanh địa chỉ trình duyệt và Excel; chuyển nhanh `Auto` / `AutocompleteSafe` / `FastAtomic` ngay trên System Tray.
- **Smart Per-App nâng cao**: Nhận diện ứng dụng UWP, nhớ VI/EN từng ứng dụng bền vững qua các lần khởi động lại, ghi đè **Bảng mã / Kiểu gõ / Gõ tắt** cho mọi ứng dụng (kể cả app chế độ *Nhớ gần nhất*), và tự bypass khi chơi game toàn màn hình.
- **Bảo mật chuẩn Windows**: Tôn trọng cờ loại trừ Clipboard của trình quản lý mật khẩu, hạ quyền bắt buộc về **Standard User** khi mở trình duyệt/CLI từ tiến trình Admin, và Watchdog tự khôi phục Hook 24/7.

### 4. AI Inline Assistant Pro (`minkey-ai`)
Nhấn **`Ctrl + Shift + Space`** (tuỳ biến bằng Trình ghi phím tắt) ở bất kỳ ứng dụng nào để mở cửa sổ nổi **AI Command Bar**:
- **Streaming thời gian thực + Huỷ tức thì (`CancelToken`) / Thử lại / Lịch sử / Preset tuỳ chỉnh**: Hỗ trợ Gemini API, OpenAI/OpenRouter/Groq và **Local Ollama** (tự quét model `/api/tags`), tự lưu riêng cấu hình & trạng thái Vault key cho từng Provider.
- **Miễn phí, không cần API Key**: Hỗ trợ `Gemini Web`, `ChatGPT Web`, **Gemini / Antigravity CLI (`agy`)** và **OpenAI Codex CLI** (chạy hạ quyền Standard User an toàn).

---

## Tải xuống & Cài đặt (Windows 10 / 11 x64)

Tải bản phát hành mới nhất tại **[GitHub Releases](https://github.com/pqminh-4/MinKey/releases/latest)**:

| Phiên bản | Mô tả | Khuyên dùng |
| :--- | :--- | :--- |
| **`MinKey_0.7.2_x64-setup.exe`** | Bộ cài đặt NSIS 64-bit (`perMachine` vào `Program Files`), hỗ trợ **tự động cập nhật OTA (Ed25519)** & gỡ cài đặt dọn sạch Task/Registry/Vault | **Khuyên dùng nhất** |
| **`MinKey_0.7.2_x64_portable.exe`** | Bản chạy độc lập 1 file duy nhất (hỗ trợ lưu cấu hình cạnh `.exe` & tự cập nhật Ed25519 có nút Huỷ tải) | Mang theo USB / chạy thử nhanh |

---

## Kiến trúc Dự án (100% Rust Workspace)

```text
MinKey/
├── crates/
│   ├── minkey-core/           # Lõi ngôn ngữ thuần Rust (Telex/VNI/VIQR, AST, Snippets, Charsets)
│   ├── minkey-platform-win/   # Win32 Hook, Atomic SendInput, UIA/MSAA, Smart Per-App, HUD, Tray
│   ├── minkey-ai/             # AI Inline Assistant (Streaming SSE, CancelToken, Web Handoff, CLI OAuth, Ollama)
│   └── minkey-desktop/        # Giao diện 100% Native Rust (iced 0.14 · app/ submodules · VI/EN i18n · OTA Updater)
├── vendor/mindesign/          # Bộ UI VisionOS Glass & bản vá DirectComposition cho iced 0.14
├── packaging/                 # NSIS 64-bit installer script, uninstall hooks & bộ biểu tượng đa kích thước
└── scripts/                   # Công cụ sinh asset thương hiệu & phát hành phiên bản
```

---

## Hướng dẫn Phát triển & Biên dịch từ Mã nguồn

### Yêu cầu môi trường
- **Rust** (`stable-x86_64-pc-windows-msvc`, Edition 2024 — cấu hình trong `rust-toolchain.toml`)
- **Windows 10 / 11 x64** *(Không cần Node.js, không cần pnpm, không cần WebView2!)*

### Lệnh thường dùng

```powershell
# 1. Chạy ứng dụng chế độ phát triển
cargo run -p minkey-desktop -- --no-elevate

# 2. Kiểm tra định dạng, Clippy & toàn bộ bộ kiểm thử tự động
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Biên dịch bản tối ưu tối đa (Release: target\release\minkey-app.exe)
cargo build --release -p minkey-desktop

# 4. Chạy thử chụp ảnh xem trước UI (tuỳ chọn, chỉ kích hoạt khi bật feature dev-preview)
cargo run -p minkey-desktop --features dev-preview -- --capture-preview .\preview_out
```

---

## Tác giả & Bản quyền

- **Tác giả**: **Quốc Minh** ([@pqminh-4](https://github.com/pqminh-4))
- **Giấy phép**: Phát hành theo giấy phép [MIT License](LICENSE).
- Xem lịch sử thay đổi chi tiết tại [CHANGELOG.md](CHANGELOG.md).
