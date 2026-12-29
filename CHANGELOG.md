# Changelog

Tất cả các thay đổi đáng chú ý của **MinKey** được ghi nhận tại đây. Pipeline phát hành CI tự động trích xuất mục phiên bản tương ứng (`## vX.Y.Z`) để tạo Release Notes và `latest.json`.

## v1.0.0

- **Đóng gói NSIS 64-bit, Khởi chạy & An toàn Đồ hoạ (`P0`)**:
  - Biên dịch bộ cài NSIS chuẩn `/INPUTCHARSET UTF8` kèm bước kiểm định tự động PE `ProductName` & Registry `DisplayName` trong CI (khắc phục hoàn toàn lỗi mã hoá tiếng Việt Mojibake).
  - Tự dò DX12 phần cứng (`has_hardware_dx12_adapter`) trước khi tạo cửa sổ, đồng bộ cờ `WS_EX_NOREDIRECTIONBITMAP` và `DxgiFromVisual` / `DxgiFromHwnd` để loại bỏ hoàn toàn nguy cơ cửa sổ đen/tàng hình trên máy ảo, GPU cũ hoặc phiên RDP.
  - Cô lập hoàn toàn thao tác từ **System Tray** trên cấu hình nền (`base_engine_config`), ngăn rò rỉ `Per-App Override` (như TCVN3/VNI của từng ứng dụng) ghi đè lên hồ sơ mặc định toàn cục.
- **Tính năng IME Cốt lõi & Trải nghiệm Quốc tế (`P1`)**:
  - **Tách phím số Numpad khỏi phím bỏ dấu VNI**: gõ `ma` + Numpad `1` cho ra `ma1` chuẩn UniKey/EVKey.
  - **Hỗ trợ bàn phím vật lý non-US** (`AZERTY`, `QWERTZ`, `UK`, `JIS`, `ISO` gồm cả `VK_OEM_102`) thông qua `ToUnicodeEx(..., 0x04)` read-only mà vẫn giữ fast-path 0 độ trễ cho US-QWERTY (`0x0409`).
  - **Chuyển mã nhanh Clipboard giữ nguyên định dạng Rich Text (`RTF`)**: giữ nguyên in đậm/nghiêng/màu/bảng từ Word, Outlook, Excel và tự ánh xạ tên font hệ cũ (`.VnTime`, `.VnArial`, `VNI-Times`…) sang `Times New Roman` / `Arial` khi chuyển sang Unicode.
  - **Hoàn thiện đa ngôn ngữ Việt / Anh (VI / EN) 100%** trên toàn bộ `minkey-ai`, `minkey-platform-win`, `updater`, `diagnostics`, `config_store`, hộp thoại chọn tệp và thông báo Toast.
  - **Đóng êm khi nâng cấp/gỡ cài đặt & tắt máy Windows**: xử lý `WM_CLOSE`, `WM_QUERYENDSESSION`, `WM_ENDSESSION` giúp lưu thống kê/cấu hình sạch sẽ trước khi thoát thay vì bị `taskkill /F /T`.
  - **Hoàn thiện bộ ghi phím tắt, Gõ tắt & Thống kê**: chặn gán `Shift` đơn lẻ + chữ/số/Space, tạm ngưng global hotkey khi đang ghi, reset trạng thái ghi khi ẩn Dashboard, tự nạp lại cache Clipboard khi mới tạo gõ tắt `{{clipboard}}`, và đo chính xác `TypingStats` (gồm cả Smart English Restore giữa từ, `Esc` restore và gõ tắt ngắn).
- **Bảo mật, Quyền riêng tư & Gỡ cài đặt sạch**:
  - Gỡ cài đặt gọi `minkey-app.exe --purge-user-data` (dùng trực tiếp Win32 Credential Manager `CredDeleteW` độc lập ngôn ngữ Windows và hỗ trợ Over-the-Shoulder UAC), đồng thời hạ quyền Standard User khi OTA `--relaunch` nếu tắt `auto_elevate_admin` và dùng thư mục tạm của phiên Explorer cho AI CLI.
  - `ChatGPT Web` mặc định mở URL sạch `https://chatgpt.com` (dán qua Clipboard, tránh lưu nội dung nhạy cảm vào lịch sử trình duyệt / log mạng; tuỳ chọn `?q=` opt-in có thể bật trong tab AI).
  - Bảo toàn tệp cấu hình cục bộ khi tắt chế độ Portable (luôn lưu sang `%APPDATA%` thành công trước khi xoá tệp local) và tự sao chép kết quả AI dự phòng vào Clipboard kèm thông báo nếu UIPI chặn chèn tự động.
- **Đánh bóng UX/UI, Hiệu năng & Tối ưu Binary (`P2–P3`)**:
  - Đạt chuẩn **WCAG 2.1 AA / SC 1.4.11** cho cả Dark & Light mode (Toggler OFF nổi rõ `≥ 3.0:1` + viền `1px`, `Dark text_muted` trên `pill_active ≥ 4.5:1`, knob trắng đồng nhất trên Dark Mode).
  - Căn đều chiều cao thẻ trên cùng hàng ngang, tách footer nút hành động AI Command Bar (cắt ngắn tên model dài + tooltip), tách dòng thống kê Live Typing Sandbox, nâng `min_size` ngang Dashboard lên `880px`, thêm `Tab`/`Shift+Tab`, tìm kiếm tiếng Việt không dấu `matches_vi_query`, đồng bộ Aero Snap + nhấp đúp tiêu đề, nút mở rộng `Ghi đè ▾` cho app gần đây, chèn biến gõ tắt đúng vị trí con trỏ và validate từ tắt.
  - Gom AI Streaming 30 FPS không rớt token & cuộn mượt không dựng lại `text_editor` O(N²); truyền thẳng RGBA cho icon ứng dụng; tối ưu `[profile.release]` (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`) và gỡ 4 font nhúng thừa giảm `2,51 MB` kích thước thực thi (`22,70 MiB`, bộ cài NSIS chỉ `6,72 MiB`).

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
