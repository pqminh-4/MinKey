# Changelog

All notable changes to **MinKey** are documented in this file.

## [0.8.0] - 2026-12-22

### Added
- **Full Bilingual UI (`VI / EN`)**: Complete Vietnamese and English localization across all 6 Dashboard views, Floating AI Command Bar, Command Palette, Signed Update Modal, Toasts, and all `pick_list` dropdowns.
- **Interactive Global Hotkey Recorder**: Record custom shortcuts directly in **Engine** settings for VI/EN toggle, AI Command Bar, and Quick-Convert Clipboard, with live conflict detection warnings.
- **Real Cancellation (`CancelToken`)**: Instant cancellation for streaming AI HTTP responses, AI CLI child processes (Gemini CLI / Codex CLI), and signed OTA update downloads (including cleanup of partial `.downloading` files).
- **Non-US Keyboard Layout Support**: Physical keystroke decoding via Win32 `ToUnicodeEx` (preserving dead-key state via flag `0x04`) for QWERTZ, AZERTY, Dvorak, and international layouts.
- **Persistent Per-App VI/EN Memory**: Remembers each app's last VI/EN mode across restarts (bounded to 200 entries) and allows Per-App Charset/Method/Macro overrides even on `RememberLast` apps.
- **Single-Profile Export/Import (Merge) & Rename**: Share or import a single `.minkey-profile.json` without overwriting global settings or other profiles, plus inline profile renaming.
- **Multi-line Snippet `Shift+Enter` for Chat Apps**: Optional toggle sending `Shift+Enter` for newlines inside Discord, Slack, Zalo, Teams, and Telegram so multi-line templates never send prematurely.
- **Core IME & Snippet Additions**: VIQR `\0` tone removal, `ươ → uô` reverse transition, English-mode `auto_capitalize`, `{{datetime}}` / `{{date:DD/MM/YYYY}}` / `{{date:DD-MM-YYYY}}` / `{{time:HH:mm:ss}}` dynamic tokens, and Tray `InjectionMode` submenu.
- **CI & Verification**: Added `.github/workflows/ci.yml`, `rust-toolchain.toml`, `.gitattributes`, Ed25519 self-verification CLI (`--verify-update-sig`), and optional Authenticode signing hooks in `release.yml`.

### Changed
- **Modularized `minkey-desktop/src/app/`**: Split the 4,682-LOC monolith into domain submodules (`messages`, `handlers_engine`, `handlers_snippets`, `handlers_ai`, `handlers_system`, and feature-gated `preview_capture`).
- **Binary Size & Asset Optimization**: Enabled LTO/strip `[profile.release]`, trimmed unused `iced`/font/chart features and dead SVGs, synced `packaging/icons/*` with the v0.7.0 master logo, and removed legacy Tauri/v0.1.0 unused assets.
- **Performance & Responsiveness**: Offloaded Vault RPC, Auto-Start COM, diagnostic log I/O, drag-drop file reads, and config persistence off the UI thread; paused animations/gaze tracking when minimized; eliminated per-frame syscalls in System Settings; and switched AI streaming updates to lossless incremental editor inserts.

### Fixed
- **Core IME (`minkey-core`)**: Fixed Latin-1 vs Unicode NFC charset misclassification, triple-`o` escape (`ooo`), buffer overflow lock, non-alphabetic snippet triggers, `quỵu`/`loẻng xoẻng` phonotactics, NFD cursor calculation, and `code_token_locked` state.
- **Windows Platform (`minkey-platform-win`)**: Fixed unaligned pointer casts (UB) in `hook.rs` and `startup.rs`, RAII handle/env-block leaks, Job Object `CREATE_SUSPENDED` race, Clipboard exclusion/restoration atomicity, non-blocking `Beep` & long-text injection workers, `Alt+Shift` menu activation, `Alt+Enter` fullscreen detection, UIA MTA worker + `ExpandToEnclosingUnit`, `smart_per_app_enabled = false` enforcement, Violet HUD accent sync, and Tray DPI/shutdown reliability.
- **AI Engine (`minkey-ai`)**: Fixed UTF-8 multi-byte chunk splitting in SSE parser, whitespace delta preservation, unconditional Gemini mid-stream block checks, per-chunk idle timeouts, `cmd.exe` metacharacter quoting, npm shim resolution, and `run_with_piped_stdin` Job Object pipe-drain ordering.
- **Desktop & Packaging**: Fixed `ModeChanged` per-app rule overwriting base profile default, Portable local config atomic save-before-delete, empty-`profiles` global config preservation, NSIS 64-bit `InstallLocation` read order & `SysNative` PowerShell uninstall cleanup, and non-mutating `publish_release.ps1 -DryRun`.

## [0.7.2] - 2026-12-21

### Fixed
- Enabled true Windows 11 DirectComposition (`DxgiFromVisual` + `WS_EX_NOREDIRECTIONBITMAP`) translucent glass compositing so the Backdrop Frost slider optically reveals wallpaper and underlying windows in both Win11 Acrylic and Clear Glass (0-Blur) modes.
- Stripped `WS_SYSMENU` on frameless windows under extended DWM frames to remove ghost native titlebar buttons.

## [0.7.1] - 2026-12-21

### Fixed
- Prevented false-positive `wgpu_fallback.flag` creation during headless `--minimized` tray startups and fixed the "Restart Now" loop when returning from CPU fallback to GPU mode.

## [0.7.0] - 2026-12-21

### Added
- Launched MinDesign v3.2 VisionOS Ultra-Minimal Focus UI with 5 glass/opaque theme modes, 6 signature & shared moods, Left Hover-Expand Floating Pill Dock, and live glass clarity sliders.
