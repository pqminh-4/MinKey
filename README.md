<div align="center">
  <img src="docs/assets/minkey-logo.png" alt="MinKey Logo" width="128" height="128" />
  <h1>MinKey — Bộ gõ Tiếng Việt Thế hệ Mới (100% Native Rust)</h1>
  <p><strong>Hiệu năng lõi Rust thuần túy · Giao diện Sequoia Tactile Craft Không WebView · Trợ lý AI Streaming Tại chỗ</strong></p>
  <p>Thiết kế &amp; Phát triển bởi <strong>Quốc Minh</strong></p>

  <p>
    <a href="https://github.com/pqminh-4/MinKey/releases/latest">
      <img src="https://img.shields.io/github/v/release/pqminh-4/MinKey?style=for-the-badge&color=2563EB&label=Download" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Core-Rust%202024-06B6D4?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/UI-Native%20Iced%20(Zero%20WebView)-3B82F6?style=for-the-badge&logo=rust&logoColor=white" alt="Native Rust UI" />
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0284C7?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge" alt="MIT License" />
    </a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/dashboard-preview.png" alt="MinKey — 100% Native Rust UI" width="880" />
</p>

## Tính năng Nổi bật (v0.6.2)

### 1. Giao diện 100% Native Rust — macOS Sequoia / Arc Tactile Craft (Không dùng WebView)
- **Loại bỏ hoàn toàn WebView2 / Chromium / Node.js**: Toàn bộ giao diện được dựng thuần bằng **Rust (`iced 0.14`)**, khởi động tức thì, kéo thả cửa sổ siêu mượt và tiết kiệm **80–90% RAM** so với các ứng dụng nền trình duyệt.
- **Thiết kế Sequoia / Arc Tactile Craft chuẩn tương phản WCAG AA (`880×570`)**:
  - **Thanh điều hướng phân đoạn gọn trên đỉnh**, bề mặt kính mờ thoáng (`84–90%` opacity) kèm viền bắt sáng đỉnh `1px` (*top specular hairline*), nút `VI / EN` chất liệu **Satin macOS**, icon tính năng sắc trầm có chủ đích và ô gõ thử trực tiếp kèm phân tách âm tiết theo thời gian thực.
  - Hỗ trợ **Chế độ Tối (*Graphite Dark `#12141A`*)**, **Chế độ Sáng (*Warm Porcelain `#F5F6F9`*)**, **Tự động theo Windows 11 (*System Theme*)** và **5 màu nhấn Accent** (*Cobalt Sapphire + Soft Periwinkle, Indigo, Emerald, Amber, Rose*) đồng bộ cả AI Command Bar, Floating Caret HUD & System Tray Dark Mode.
- **Chế độ Hiệu năng 3 mức (`Tự động` / `Đẹp đầy đủ` / `Siêu nhẹ cho Máy yếu`) & Auto-Fallback**:
  - Tự đo phần cứng (RAM, CPU, Windows 10/11, RDP) để chọn **`wgpu` GPU (DX12/DX11)** hoặc **`tiny-skia` CPU (0 MB VRAM)**, đồng thời tự động chuyển an toàn sang `tiny-skia` nếu driver GPU gặp lỗi.
  - Tích hợp **Thống kê gõ phím**, **Trình xem & xuất báo cáo chẩn đoán** và chế độ **Portable Local Config** (lưu cấu hình cạnh `.exe`).

### 2. Lõi Gõ Tiếng Việt Đa nền tảng viết bằng Rust (`minkey-core`)
- **Đầy đủ kiểu gõ**: Hỗ trợ **Telex**, **Simple Telex**, **VNI**, **VIQR**, và **Custom Keymap 12 phím** tuỳ chỉnh theo thói quen cá nhân.
- **Đặt dấu chính xác theo hình vị học**: Tách âm tiết 5 thành phần (*Âm đầu · Âm đệm · Âm chính · Âm cuối · Thanh điệu*), hỗ trợ **Chuẩn mới (`hoà, thuỷ`)** và **Chuẩn cũ (`hòa, thủy`)**, xử lý chuẩn `qu`, `gi`, `thuở/thưởng`, `huơ/hương/hươu`, `khuỷu`, `xoong`.
- **Smart English Restore, Bảo vệ URL/Code & Từ điển Ngoại lệ**:
  - Tự động bảo vệ tên miền (`.vn`), email, biến lập trình (`my_var`), từ tiếng Anh (`window`, `view`, `syntax`...) và cho phép thêm **Từ điển Tiếng Anh giữ nguyên** / **Từ điển Tiếng Việt ngoại lệ** + **Tự viết hoa đầu câu** (`Auto-Capitalize`).
  - Nhấn **`Esc`** để khôi phục ngay từ gốc tiếng Anh khi gõ nhầm và nhấn **`Backspace`** để hoàn tác gõ tắt vừa bung.
- **Chuyển mã 2 chiều & Dynamic Snippets**:
  - Hỗ trợ `Unicode NFC`, `Unicode Tổ hợp NFD`, `VNI Windows`, `TCVN3 (ABC)`, `CP1258` kèm **Tự nhận diện bảng mã (`detect_charset`)** và phím tắt toàn cục **Chuyển mã nhanh Clipboard (`Ctrl+Shift+F6`)**.
  - Gõ tắt đa dòng hỗ trợ `{{date}}`, `{{date:YYYY-MM-DD}}`, `{{weekday}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}`, kéo-thả tệp `.txt` UniKey/EVKey (UTF-8 & UTF-16).

### 3. Tầng Hệ thống Windows Tốc độ Micro-giây (`minkey-platform-win`)
- **Độ trễ Hook `< 25 µs` & Phím tắt Tuỳ biến**: `WH_KEYBOARD_LL` + `WH_MOUSE_LL` hỗ trợ `Ctrl+Shift`, `Alt+Z`, `Alt+Shift`, âm thanh bíp chuyển đổi, tuỳ biến phím tắt AI & Chuyển mã Clipboard.
- **Định vị con trỏ UI Automation & Khử lặp chữ thông minh**: Dùng **UI Automation (`IUIAutomationTextPattern2`)** cho VS Code / Win11 Notepad / Discord cùng MSAA Focus cho thanh địa chỉ trình duyệt và ô công thức Excel.
- **Smart Per-App nâng cao & System Tray mở rộng**: Nhận diện cả ứng dụng UWP, chọn `.exe`, ghi đè **Bảng mã / Kiểu gõ / Gõ tắt** riêng từng ứng dụng, tự bypass khi chơi game toàn màn hình, và menu khay hệ thống Dark Mode Windows 11 đầy đủ thao tác nhanh.
- **Bảo mật chuẩn Windows**: Tôn trọng cờ loại trừ Clipboard của trình quản lý mật khẩu, hạ quyền bắt buộc về **Standard User** khi mở trình duyệt/CLI từ tiến trình Admin, và Watchdog tự khôi phục Hook 24/7 sau Sleep / UAC / `Win+L`.

### 4. AI Inline Assistant Pro (`minkey-ai`)
Nhấn **`Ctrl + Shift + Space`** (tuỳ biến được) ở bất kỳ ứng dụng nào để mở cửa sổ nổi **AI Command Bar** Native:
- **Streaming thời gian thực + Huỷ / Thử lại / Lịch sử / Preset tuỳ chỉnh**: Hiện kết quả trực tiếp từng token cho Gemini API, OpenAI/OpenRouter và **Local Ollama** (hỗ trợ tự quét model cục bộ `/api/tags`), tự ghi nhớ cấu hình riêng từng Provider.
- **Miễn phí, không cần API Key**: Hỗ trợ `Gemini Web`, `ChatGPT Web`, **Antigravity CLI (`agy`)** và **OpenAI Codex CLI** (chạy hạ quyền an toàn).

---

## Tải xuống & Cài đặt (Windows 10 / 11 x64)

Tải trực tiếp bản phát hành mới nhất tại **[GitHub Releases](https://github.com/pqminh-4/MinKey/releases/latest)**:

| Phiên bản | Mô tả | Khuyên dùng |
| :--- | :--- | :--- |
| **`MinKey_0.6.2_x64-setup.exe`** | Bộ cài đặt nhanh NSIS 64-bit (`perMachine` vào `Program Files`) hỗ trợ **tự động cập nhật OTA (Ed25519)** & gỡ cài đặt dọn sạch Task/Registry | **Khuyên dùng nhất** |
| **`MinKey_0.6.2_x64_portable.exe`** | Bản chạy độc lập 1 file duy nhất (hỗ trợ lưu cấu hình cạnh `.exe` & tự cập nhật Ed25519) | Mang theo USB / chạy thử nhanh |

---

## Kiến trúc Dự án (100% Rust Workspace)

```text
MinKey/
├── crates/
│   ├── minkey-core/           # Lõi ngôn ngữ thuần Rust (Telex/VNI/VIQR, AST, Snippets, Charsets)
│   ├── minkey-platform-win/   # Win32 Hook, Atomic SendInput, UIA/MSAA, Smart Per-App, HUD, Tray
│   ├── minkey-ai/             # AI Inline Assistant (Streaming SSE, CancelToken, Web Handoff, CLI OAuth, Ollama)
│   ├── minkey-desktop/        # Giao diện 100% Native Rust (iced 0.14 · Win11 DirectComposition Glass + tiny-skia, VI/EN)
│   └── minkey-signer/         # Công cụ ký số Ed25519 thuần Rust cho CI Release (0 phụ thuộc Node.js)
├── patches/                   # Bản vá iced_wgpu / iced_winit độc lập cho Windows 11 DirectComposition Glass
├── packaging/                 # NSIS 64-bit installer script, uninstall hooks & bộ biểu tượng đa kích thước
└── scripts/                   # Công cụ sinh asset thương hiệu & phát hành phiên bản
```

---

## Hướng dẫn Phát triển & Biên dịch từ Mã nguồn

### Yêu cầu môi trường
- **Rust** (`stable-x86_64-pc-windows-msvc`, Edition 2024)
- **Windows 10 / 11** *(Không cần Node.js, không cần pnpm, không cần WebView2!)*

### Lệnh thường dùng

```powershell
# 1. Chạy ứng dụng chế độ phát triển
cargo run -p minkey-desktop -- --no-elevate

# 2. Kiểm tra tĩnh & chạy toàn bộ bộ kiểm thử tự động
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Biên dịch bản tối ưu tối đa (Release: target\release\minkey-app.exe)
cargo build --release -p minkey-desktop
```

---

## Tác giả & Bản quyền

- **Tác giả**: **Quốc Minh** ([@pqminh-4](https://github.com/pqminh-4))
- **Giấy phép**: Phát hành theo giấy phép [MIT License](LICENSE).
