# Changelog

Tất cả các thay đổi đáng chú ý của **MinKey** được ghi nhận tại đây. Pipeline phát hành CI tự động trích xuất mục phiên bản tương ứng (`## vX.Y.Z`) để tạo Release Notes và `latest.json`.

## v0.6.2

- **Giao diện *Crafted Studio* (macOS Sequoia / Arc Tactile Craft) & Nhận diện `MinLogo v2.0`**:
  - Bảng màu cặp 2 tông **Cobalt Sapphire (`#3B6EE8`) + Soft Periwinkle (`#7B8CDE`)** trên nền Dark Graphite (`#12141A`) và Warm Porcelain Light (`#F5F6F9`), lớp phông nền chéo `160×104` siêu êm (tắt tự động ở chế độ Lite / CPU fallback) và viền bắt sáng đỉnh `1px`.
  - Hỗ trợ **Windows 11 DirectComposition Glass thật** (`DxgiFromVisual` + `WS_EX_NOREDIRECTIONBITMAP` + `DWMSBT_TRANSIENTWINDOW` / Mica fallback) cho cả Dashboard và AI Command Bar; tự động chuyển về nền đặc sắc nét trên Lite / RDP / khi tắt Transparency Effects.
  - Cập nhật đồng bộ logo **`MinLogo v2.0`** cho biểu tượng cửa sổ, tiêu đề ứng dụng, bộ cài NSIS 64-bit và biểu tượng System Tray (tương phản đạt chuẩn WCAG AA ≥ 4.5:1 trên toàn bộ Dark / Light / Lite / Floating HUD).
- **Trải nghiệm người dùng nâng cấp toàn diện**:
  - **Đa ngôn ngữ Việt / Anh (VI / EN)** toàn ứng dụng: chuyển tức thì trên Dashboard, Command Palette (`Ctrl+K`), AI Command Bar, System Tray và Floating Caret HUD.
  - **Bộ ghi phím tắt tương tác (*Interactive Custom Hotkey Recorder*)**: tự do bấm tổ hợp phím bất kỳ cho **Phím VI/EN phụ**, **AI Command Bar** và **Chuyển mã Clipboard**, kèm phát hiện và cảnh báo trùng phím tức thì.
  - **Huỷ tác vụ AI tức thì (Real Cancel Token)**: ngắt ngay kết nối HTTP SSE và diệt toàn bộ cây tiến trình CLI (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) khi bấm Huỷ hoặc đóng AI Command Bar.
- **Khắc phục triệt để 100% lỗi rò rỉ ký tự cuối khi chuyển app / chuyển tab / click chuột**:
  - Tách cơ chế bắt click chuột sang luồng `WH_MOUSE_LL` không khóa riêng biệt (`~50 ns` trên `WM_MOUSEMOVE`), thu hồi Raw Input Keyboard Watchdog (`0x01/0x06`) sau khi `iced`/`winit` khởi tạo.
  - Gộp rào chắn ngữ cảnh vào 1 Critical Section nguyên tử trong `MutableCore`, đồng bộ `(fg_hwnd, hwndFocus, hwndCaret, click_seq)` và lọc MSAA trên luồng nền cho Chrome, Edge, Zalo, Electron, VS Code, Win11 Notepad.
- **Chuỗi ký số Ed25519 thuần Rust 100%**:
  - Loại bỏ hoàn toàn Node.js & `@tauri-apps/cli` khỏi CI; ký bản phát hành bằng công cụ thuần Rust `minkey-signer` và tự xác thực chéo bằng `minkey-app.exe --verify-update-sig` trước khi xuất bản GitHub Release.
