# Changelog

Tất cả các thay đổi đáng chú ý của **MinKey** được ghi nhận tại đây. Pipeline phát hành CI tự động trích xuất mục phiên bản tương ứng (`## vX.Y.Z`) để tạo Release Notes và `latest.json`.

## v0.9.0

- **Thiết kế giao diện mới *Crafted Studio* (*macOS Sequoia / Arc Tactile Craft*) & Nhận diện `MinLogo v2.0`**:
  - Bảng màu cặp 2 tông riêng của MinKey (**Cobalt Sapphire `#3B6EE8` + Soft Periwinkle `#7B8CDE`**) trên nền Dark Graphite (`#12141A`) và Warm Porcelain Light (`#F5F6F9`), lớp phông nền chéo `160×104` siêu êm (tự động tắt hẳn ở chế độ Lite / CPU fallback) cùng viền bắt sáng đỉnh `1px` và độ tương phản đạt chuẩn **WCAG AA ≥ 4.5:1** trên toàn ma trận Dark / Light / Lite / Floating Caret HUD.
  - Áp dụng đồng bộ logo **`MinLogo v2.0`** cho biểu tượng cửa sổ, tiêu đề ứng dụng, bộ cài NSIS 64-bit và biểu tượng System Tray bảng màu Cobalt / Graphite mới.
  - **Windows 11 DirectComposition Glass thật** (`DxgiFromVisual` + `PreMultiplied` alpha + `WS_EX_NOREDIRECTIONBITMAP` + `DwmExtendFrameIntoClientArea(-1)` + `DWMSBT_TRANSIENTWINDOW` / Mica fallback) cho cả Dashboard và AI Command Bar; tự động chuyển về nền đặc sắc nét khi dùng Lite CPU, Remote Desktop hoặc tắt Transparency Effects.
- **Tính năng & Trải nghiệm người dùng mới**:
  - **Đa ngôn ngữ Việt / Anh (VI / EN) toàn ứng dụng**: chuyển tức thì trong `Hệ thống → Hiệu năng & Giao diện` hoặc Command Palette (`Ctrl+K`), đồng bộ đầy đủ Dashboard, AI Command Bar, System Tray, Floating Caret HUD và thông báo lỗi `minkey-ai`.
  - **Bộ ghi phím tắt tương tác (*Interactive Custom Hotkey Recorder*)**: tự do bấm tổ hợp phím bất kỳ cho **Phím VI/EN phụ**, **AI Command Bar** và **Chuyển mã Clipboard** (có nút `Ghi phím / Xoá / Mặc định` và cảnh báo trùng phím tức thì).
  - **Huỷ tác vụ AI tức thì (Real Cancel Token)**: ngắt ngay kết nối HTTP SSE và diệt toàn bộ cây tiến trình Gemini/Codex CLI (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) khi nhấn Huỷ hoặc đóng AI Command Bar.
- **Sửa lỗi kiểm toán & Chuỗi phát hành 100% Thuần Rust**:
  - Khắc phục vòng lặp `--relaunch` trong chế độ `"auto"`, đồng bộ backdrop chế độ Lite CPU, đồng bộ công tắc `ai.enabled` ↔ `ai_hotkey.enabled`, bỏ giới hạn cắt danh sách trong `scrollable` (từ điển cá nhân, model Ollama, preset AI).
  - **Ký số Ed25519 thuần Rust 100% (`minkey-signer`)**: loại bỏ hoàn toàn Node.js & `@tauri-apps/cli` khỏi GitHub Actions; bổ sung bước tự xác thực chéo bằng `minkey-app.exe --verify-update-sig` và sinh Release Notes động từ `CHANGELOG.md`.
  - Bảo toàn đầy đủ bộ cài NSIS 64-bit nâng cao (PE `VIProductVersion`, khởi chạy hạ quyền Standard User qua `explorer.exe`, retry ghi đè tệp khoá, tuỳ chọn dọn Windows Vault khi gỡ cài đặt).

## v0.6.2

- **Khắc phục triệt để 100% lỗi rò rỉ ký tự cuối khi chuyển app / chuyển tab / click chuột**:
  - Tách cơ chế bắt click chuột sang luồng `WH_MOUSE_LL` không khóa riêng biệt (`~50 ns` trên `WM_MOUSEMOVE`), tự thu hồi Raw Input Keyboard Watchdog (`0x01/0x06`) sau khi `iced`/`winit` khởi tạo.
  - Gộp rào chắn ngữ cảnh vào 1 Critical Section nguyên tử trong `MutableCore`, đồng bộ `(fg_hwnd, hwndFocus, hwndCaret, click_seq)` và lọc MSAA trên luồng nền cho Chrome, Edge, Zalo, Electron, VS Code, Win11 Notepad.
