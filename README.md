<div align="center">
  <img src="docs/assets/minkey-logo.png" alt="MinKey Logo" width="128" height="128" />
  <h1>MinKey — Bộ gõ Tiếng Việt Thế hệ Mới (100% Native Rust)</h1>
  <p><strong>Hiệu năng lõi Rust thuần túy · Giao diện Liquid Glass Studio Không WebView · Trợ lý AI Ngữ cảnh Tại chỗ</strong></p>
  <p>Thiết kế &amp; Phát triển bởi <strong>Quốc Minh</strong></p>

  <p>
    <a href="https://github.com/pqminh-4/MinKey/releases/latest">
      <img src="https://img.shields.io/github/v/release/pqminh-4/MinKey?style=for-the-badge&color=2563EB&label=Download" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Core-Rust%202024-06B6D4?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/UI-Native%20Iced%20(Zero%20WebView)-3B82F6?style=for-the-badge" alt="Native Rust UI" />
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0284C7?style=for-the-badge&logo=windows&logoColor=white" alt="Windows" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge" alt="MIT License" />
    </a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/dashboard-preview.png" alt="MinKey Liquid Glass Studio — 100% Native Rust UI" width="880" />
</p>

## Tính năng Nổi bật

### 1. Giao diện 100% Native Rust — Liquid Glass Studio (Không dùng WebView)
- **Loại bỏ hoàn toàn WebView2 / Chromium / Node.js**: Toàn bộ giao diện được dựng thuần bằng **Rust (`iced 0.14`)**, khởi động tức thì, kéo thả cửa sổ siêu mượt và tiết kiệm **80–90% RAM** so với các ứng dụng nền trình duyệt.
- **Thiết kế Liquid Glass Studio lấy cảm hứng Apple Liquid Glass / VisionOS (`900×556`)**:
  - **Floating Left Frosted Glass Rail** nổi gọn gàng bên trái, viền kính khúc xạ sáng cạnh trên (*Top-Lit Fresnel Rim*) và nền khí quyển sương lam–ngọc mượt mà.
  - **Quả cầu kính Fresnel `VI / EN` trong suốt** kèm quầng sáng **GPU Gaussian SDF Blur**, 4 thẻ tính năng phát sáng đồng màu (*Smart English*, *Theo ứng dụng*, *Caret HUD*, *Chế độ Game*) và ô gõ thử không khung hộp trực tiếp trên mặt kính.
  - Hỗ trợ **Chế độ Tối (*Liquid Glass Cobalt*)**, **Chế độ Sáng (*Liquid Glass Glacial*)** và **5 màu nhấn Accent** (*Sapphire, Indigo, Emerald, Amber, Rose*) đồng bộ tức thì với AI Command Bar & Floating Caret HUD.
- **Chế độ Hiệu năng 3 mức (`Tự động` / `Đẹp đầy đủ` / `Siêu nhẹ cho Máy yếu`)**:
  - Tự động đo phần cứng (RAM, số luồng CPU, Windows 10/11, RDP) để chọn **Dual Renderer**: **`wgpu` GPU (DX12/DX11)** cho máy mạnh và **`tiny-skia` CPU (0 MB VRAM)** kèm chế độ vẽ 1-frame HUD cho máy cấu hình yếu.

### 2. Lõi Gõ Tiếng Việt Đa nền tảng viết bằng Rust (`minkey-core`)
- **Đầy đủ kiểu gõ**: Hỗ trợ **Telex**, **Simple Telex**, **VNI**, **VIQR**, và **Custom Keymap 12 phím** tuỳ chỉnh theo thói quen cá nhân.
- **Đặt dấu chính xác theo hình vị học**: Tách âm tiết 5 thành phần (*Âm đầu · Âm đệm · Âm chính · Âm cuối · Thanh điệu*), hỗ trợ **Chuẩn mới (`hoà, thuỷ`)** và **Chuẩn cũ (`hòa, thủy`)**, xử lý chuẩn `qu`, `gi`, `thuở/thưởng`, `huơ/hương/hươu`, `khuỷu`, `xoong`.
- **Smart English Restore & Backspace thông minh**: Tự nhận diện âm vị ngoài tiếng Việt để giữ nguyên từ tiếng Anh (`window`, `raw`, `view`, `user`, `function`, `string`...) và khôi phục mượt mà khi xoá nhầm.
- **Chuyển mã 2 chiều & Dynamic Snippets**: Hỗ trợ `Unicode NFC`, `Unicode Tổ hợp NFD`, `VNI Windows`, `TCVN3 (ABC)`, `CP1258`; gõ tắt động hỗ trợ `{{date}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}` và nhập/xuất trực tiếp bảng gõ tắt **UniKey / EVKey**.

### 3. Tầng Hệ thống Windows Tốc độ Micro-giây (`minkey-platform-win`)
- **Độ trễ Hook `< 25 µs`**: `WH_KEYBOARD_LL` + `WH_MOUSE_LL` chạy ưu tiên cao, chuyển nhanh `Ctrl + Shift` thông minh, `Alt + Z` và `Ctrl + Shift + Space`.
- **Khử lỗi lặp chữ chính xác trên Trình duyệt & Excel**: Dùng MSAA Focus (`EVENT_OBJECT_FOCUS`) chỉ áp dụng khử gợi ý trên thanh địa chỉ trình duyệt và ô công thức Excel, giữ `SendInput` thuần siêu mượt trong Google Docs, Notion & IDE.
- **Smart Per-App, Floating Caret HUD & System Tray 4× SSAA**: Tự nhớ VI/EN theo từng ứng dụng (kèm icon `.exe` thật), tự bypass khi chơi game toàn màn hình, và Watchdog tự khôi phục Hook 24/7 sau Sleep / UAC / `Win+L`.

### 4. AI Inline Assistant (`minkey-ai`)
Nhấn **`Ctrl + Shift + Space`** ở bất kỳ ứng dụng nào để mở cửa sổ nổi **AI Command Bar** Native:
- **Miễn phí, không cần API Key**: Mở nhanh `Gemini Web` / `ChatGPT Web` trên trình duyệt mặc định (tự copy prompt, nhấn `Enter` để dán lại kết quả — 0 MB WebView) hoặc chạy ngầm qua **Antigravity CLI (`agy`)** & **OpenAI Codex CLI**.
- **API Key & Offline AI**: Hỗ trợ Google Gemini API, OpenAI/OpenRouter (lưu khoá mã hoá trong Windows Credential Manager) và **Local Ollama 100% Offline**.

---

## Tải xuống & Cài đặt (Windows 10 / 11 x64)

Tải trực tiếp bản phát hành mới nhất tại **[GitHub Releases](https://github.com/pqminh-4/MinKey/releases/latest)**:

| Phiên bản | Mô tả | Khuyên dùng |
| :--- | :--- | :--- |
| **`MinKey_0.5.1_x64-setup.exe`** | Bộ cài đặt nhanh NSIS (`perMachine` vào `Program Files`) hỗ trợ **tự động cập nhật OTA (Ed25519)** & gỡ cài đặt dọn sạch Task/Registry | **Khuyên dùng nhất** |
| **`MinKey_0.5.1_x64_portable.exe`** | Bản chạy độc lập 1 file duy nhất (hỗ trợ tự cập nhật Portable có xác thực Ed25519 `.sig`) | Mang theo USB / chạy thử nhanh |

---

## Kiến trúc Dự án (100% Rust Workspace)

```text
MinKey/
├── crates/
│   ├── minkey-core/           # Lõi ngôn ngữ thuần Rust (Telex/VNI/VIQR, AST, Snippets, Charsets)
│   ├── minkey-platform-win/   # Win32 Hook, Atomic SendInput, Smart Per-App, HUD, DWM, System Tray
│   ├── minkey-ai/             # AI Inline Assistant (Web Handoff, CLI OAuth, API Vault & Ollama)
│   └── minkey-desktop/        # Giao diện 100% Native Rust (iced 0.14 · wgpu + tiny-skia) & OTA Updater
├── packaging/                 # NSIS installer script, uninstall hooks & bộ biểu tượng đa kích thước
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
