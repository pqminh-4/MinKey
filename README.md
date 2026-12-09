<div align="center">
  <img src="docs/assets/minkey-logo.png" alt="MinKey Logo" width="128" height="128" />
  <h1>MinKey â€” Bá»™ gÃµ Tiáº¿ng Viá»‡t Tháº¿ há»‡ Má»›i</h1>
  <p><strong>Hiá»‡u nÄƒng lÃµi Rust thuáº§n tÃºy Â· Giao diá»‡n KÃ­nh má» Tauri v2 Â· Trá»£ lÃ½ AI Ngá»¯ cáº£nh Táº¡i chá»—</strong></p>
  <p>Thiáº¿t káº¿ &amp; PhÃ¡t triá»ƒn bá»Ÿi <strong>Quá»‘c Minh</strong></p>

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

## TÃ­nh nÄƒng Ná»•i báº­t

### 1. LÃµi GÃµ Tiáº¿ng Viá»‡t Äa ná»n táº£ng viáº¿t báº±ng Rust (`minkey-core`)
- **Äáº§y Ä‘á»§ kiá»ƒu gÃµ**: Há»— trá»£ **Telex**, **Simple Telex**, **VNI**, **VIQR**, vÃ  **Custom Keymap 12 phÃ­m** tuá»³ chá»‰nh theo thÃ³i quen cÃ¡ nhÃ¢n.
- **Äáº·t dáº¥u chÃ­nh xÃ¡c theo hÃ¬nh vá»‹ há»c**: TÃ¡ch Ã¢m tiáº¿t 5 thÃ nh pháº§n (*Ã‚m Ä‘áº§u Â· Ã‚m Ä‘á»‡m Â· Ã‚m chÃ­nh Â· Ã‚m cuá»‘i Â· Thanh Ä‘iá»‡u*), há»— trá»£ **Chuáº©n má»›i (`hoÃ , thuá»·`)** vÃ  **Chuáº©n cÅ© (`hÃ²a, thá»§y`)**, xá»­ lÃ½ chuáº©n `qu`, `gi`, `thuá»Ÿ/thÆ°á»Ÿng`, `huÆ¡/hÆ°Æ¡ng/hÆ°Æ¡u`, `khuá»·u`, `xoong`.
- **Tá»± khÃ´i phá»¥c Tiáº¿ng Anh thÃ´ng minh**: Tá»± nháº­n diá»‡n Ã¢m vá»‹ ngoÃ i tiáº¿ng Viá»‡t Ä‘á»ƒ giá»¯ nguyÃªn tá»« tiáº¿ng Anh & láº­p trÃ¬nh (`window`, `raw`, `view`, `user`, `function`, `string`, `root`, `pass`, `download`...) mÃ  khÃ´ng cáº§n chuyá»ƒn cháº¿ Ä‘á»™ thá»§ cÃ´ng.
- **KhÃ´i phá»¥c thÃ´ng minh khi báº¥m Backspace**: XoÃ¡ kÃ½ tá»± gÃµ nháº§m (sá»‘, dáº¥u cÃ¢u, khoáº£ng tráº¯ng, lá»—i chÃ­nh táº£) rá»“i gÃµ tiáº¿p dáº¥u váº«n ghÃ©p chuáº©n mÆ°á»£t mÃ  (`"la2"` + `Backspace` + `"f"` â†’ `"lÃ "`).
- **Chuyá»ƒn mÃ£ 2 chiá»u & Dynamic Snippets**: Há»— trá»£ `Unicode NFC`, `Unicode Tá»• há»£p NFD`, `VNI Windows`, `TCVN3 (ABC)`, `CP1258`, Ä‘á»•i kiá»ƒu chá»¯/xoÃ¡ dáº¥u; gÃµ táº¯t Ä‘á»™ng há»— trá»£ `{{date}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}` vÃ  nháº­p/xuáº¥t trá»±c tiáº¿p báº£ng gÃµ táº¯t **UniKey / EVKey**.

### 2. Táº§ng Há»‡ thá»‘ng Windows Tá»‘c Ä‘á»™ Micro-giÃ¢y (`minkey-platform-win`)
- **Äá»™ trá»… Hook `< 25 Âµs`**: `WH_KEYBOARD_LL` + `WH_MOUSE_LL` cháº¡y trÃªn luá»“ng Æ°u tiÃªn cao, há»— trá»£ chuyá»ƒn nhanh `Ctrl + Shift` thÃ´ng minh (chá»‰ chuyá»ƒn khi nháº£ phÃ­m, khÃ´ng xung Ä‘á»™t `Ctrl+Shift+P/T`), `Alt + Z` vÃ  `Ctrl + Shift + Space`.
- **Khá»­ lá»—i láº·p chá»¯ chÃ­nh xÃ¡c trÃªn TrÃ¬nh duyá»‡t & Excel**: Sá»­ dá»¥ng MSAA Focus (`EVENT_OBJECT_FOCUS`) Ä‘á»ƒ tá»± Ä‘á»™ng Ã¡p dá»¥ng khá»­ gá»£i Ã½ trÃªn thanh Ä‘á»‹a chá»‰/tÃ¬m kiáº¿m trÃ¬nh duyá»‡t (Chrome, Edge, Brave, Cá»‘c Cá»‘c, Firefox) & Excel, Ä‘á»“ng thá»i giá»¯ `SendInput` thuáº§n siÃªu mÆ°á»£t trong Google Docs, Notion vÃ  cÃ¡c Ã´ nháº­p chuáº©n.
- **Smart Per-App & Game Fullscreen Bypass**: Tá»± ghi nhá»› tráº¡ng thÃ¡i Viá»‡t/Anh riÃªng tá»«ng á»©ng dá»¥ng, hiá»ƒn thá»‹ icon `.exe` tháº­t vÃ  tá»± nháº£ hook khi chÆ¡i game toÃ n mÃ n hÃ¬nh.
- **Spatial Glass Floating Caret HUD & System Tray 4Ã— SSAA TrueType**: Huy hiá»‡u kÃ­nh má» 60fps khÃ´ng chiáº¿m tiÃªu Ä‘iá»ƒm hiá»ƒn thá»‹ cáº¡nh con trá» soáº¡n tháº£o cÃ¹ng biá»ƒu tÆ°á»£ng khay há»‡ thá»‘ng `V` / `E` siÃªu nÃ©t.

<p align="center">
  <img src="docs/assets/spatial-hud-preview.png" alt="Spatial Glass Floating Caret HUD" width="440" />
  <img src="docs/assets/tray-badges-preview.png" alt="System Tray 4x SSAA TrueType Badges" width="420" />
</p>

### 3. AI Inline Assistant â€” Há»— trá»£ ÄÄƒng nháº­p KhÃ´ng cáº§n API Key (`minkey-ai`)
Nháº¥n **`Ctrl + Shift + Space`** á»Ÿ báº¥t ká»³ á»©ng dá»¥ng nÃ o Ä‘á»ƒ thÃªm dáº¥u, sá»­a chÃ­nh táº£ ngá»¯ cáº£nh, dá»‹ch song ngá»¯ Viá»‡t â†” Anh, nÃ¢ng cáº¥p vÄƒn phong chuyÃªn nghiá»‡p hoáº·c viáº¿t gá»n láº¡i cÃ¢u vÄƒn:
- **ÄÄƒng nháº­p Web trá»±c tiáº¿p (`Gemini Web` & `ChatGPT Web`)**: LÆ°u phiÃªn Ä‘Äƒng nháº­p vÄ©nh viá»…n trong WebView2 Companion chÃ­nh chá»§ â€” hoÃ n toÃ n khÃ´ng cáº§n API Key.
- **Cáº§u ná»‘i CLI OAuth chÃ­nh chá»§ (`Antigravity CLI agy` & `OpenAI Codex CLI`)**: Cháº¡y ngáº§m khÃ´ng chá»›p terminal vÃ  thay tháº¿ vÄƒn báº£n táº¡i chá»— chá»‰ báº±ng 1 phÃ­m `Enter`.
- **Tuá»³ chá»n NÃ¢ng cao & Offline**: Há»— trá»£ Google Gemini API, OpenAI/OpenRouter (lÆ°u khoÃ¡ báº£o máº­t trong Windows Credential Manager) vÃ  **Local AI 100% Offline** (Ollama / LM Studio).

<p align="center">
  <img src="docs/assets/ai-command-bar-preview.png" alt="MinKey AI Command Bar" width="580" />
</p>

### 4. Giao diá»‡n Fluent Modern, Cháº¿ Ä‘á»™ MÃ¡y cáº¥u hÃ¬nh yáº¿u & Tá»± Báº£o Vá»‡ Bá»™ GÃµ 24/7 (`v0.4.0`)
- **Giao diá»‡n Fluent Modern / Linear-style (Dark & Light + 5 mÃ u nháº¥n Accent)**: Há»‡ thá»‘ng Design Tokens chuáº©n hÃ³a cho cháº¿ Ä‘á»™ Tá»‘i (*Obsidian Graphite*) vÃ  SÃ¡ng (*Porcelain Studio*), há»— trá»£ chá»n 5 mÃ u nháº¥n (Sapphire, Indigo, Emerald, Amber, Rose) Ä‘á»“ng bá»™ xuyÃªn suá»‘t Dashboard, AI Command Bar, Command Palette, Update Modal vÃ  Floating Caret HUD.
- **Cháº¿ Ä‘á»™ Hiá»‡u nÄƒng 3 má»©c (`Tá»± Ä‘á»™ng` / `Äáº¹p Ä‘áº§y Ä‘á»§` / `SiÃªu nháº¹ cho MÃ¡y yáº¿u`)**: Tá»± nháº­n diá»‡n RAM, luá»“ng CPU, Windows 10/11, hiá»‡u á»©ng OS & RDP Ä‘á»ƒ tá»‘i Æ°u tá»©c thÃ¬. Cháº¿ Ä‘á»™ **Äáº¹p Ä‘áº§y Ä‘á»§** Æ°u tiÃªn **Windows 11 Mica** mÆ°á»£t mÃ ; cháº¿ Ä‘á»™ **SiÃªu nháº¹ (Lite)** táº¯t 100% DWM blur (ná»n Ä‘áº·c 60fps khi kÃ©o cá»­a sá»•), táº¯t toÃ n bá»™ animation/shadow (0ms), chuyá»ƒn Floating HUD sang váº½ 1-frame khÃ´ng timer 60fps, háº¡ má»©c RAM WebView2 vÃ  ngáº¯t IPC soi phÃ­m khi khÃ´ng gÃµ Sandbox â€” kÃ¨m nÃºt chuyá»ƒn nhanh 1 cháº¡m ngay trÃªn thanh tiÃªu Ä‘á».
- **Smart WebView2 Suspend & Má»Ÿ tá»« System Tray tá»©c thÃ¬ (<0.1s, khÃ´ng mÃ n hÃ¬nh trá»‘ng)**: Khi áº©n cá»­a sá»• vá» khay há»‡ thá»‘ng, MinKey tá»± Ä‘Ã³ng bÄƒng WebView2 báº±ng API `TrySuspend()` + `SetMemoryUsageTargetLevel(LOW)` vÃ  ngáº¯t 100% IPC ná»n (CPU = 0%, giáº£m 60â€“80% RAM). Cháº¿ Ä‘á»™ **Eco RAM** vÃ  láº§n má»Ÿ Ä‘áº§u dÃ¹ng `Bootstrap Injection` + `Ready-to-Show` + tÃ¡ch chunk lazy.
- **Tá»± báº£o vá»‡ Hook 24/7, Tá»± khá»Ÿi Ä‘á»™ng áº©n quyá»n Admin (`--minimized`) & Tá»± cáº­p nháº­t Ed25519**: Tá»± chá»¯a lÃ nh káº¹t phÃ­m bá»• trá»£ sau `Win+L` / UAC / Sleep, Watchdog tá»± khÃ´i phá»¥c `WH_KEYBOARD_LL`, Task Scheduler 2.0 COM khÃ´ng UAC, vÃ  tá»± cáº­p nháº­t OTA cÃ³ xÃ¡c thá»±c chá»¯ kÃ½ máº­t mÃ£ Ed25519 cho cáº£ báº£n NSIS/MSI láº«n Portable.

---

## Táº£i xuá»‘ng & CÃ i Ä‘áº·t (Windows 10 / 11 x64)

Táº£i trá»±c tiáº¿p báº£n phÃ¡t hÃ nh má»›i nháº¥t táº¡i trang **[GitHub Releases](https://github.com/pqminh-4/MinKey/releases/latest)**:

| PhiÃªn báº£n | MÃ´ táº£ | KhuyÃªn dÃ¹ng |
| :--- | :--- | :--- |
| **`MinKey_0.4.0_x64-setup.exe`** | Bá»™ cÃ i Ä‘áº·t nhanh NSIS (`perMachine` vÃ o `Program Files`) há»— trá»£ **tá»± Ä‘á»™ng cáº­p nháº­t OTA** & gá»¡ cÃ i Ä‘áº·t dá»n sáº¡ch Task/Registry | **KhuyÃªn dÃ¹ng nháº¥t** |
| **`MinKey_0.4.0_x64_en-US.msi`** | GÃ³i cÃ i Ä‘áº·t Windows Installer (MSI) há»— trá»£ tá»± Ä‘á»™ng cáº­p nháº­t OTA | Doanh nghiá»‡p / triá»ƒn khai hÃ ng loáº¡t |
| **`MinKey_0.4.0_x64_portable.exe`** | Báº£n cháº¡y Ä‘á»™c láº­p 1 file duy nháº¥t (há»— trá»£ tá»± cáº­p nháº­t Portable cÃ³ xÃ¡c thá»±c Ed25519 `.sig`) | Mang theo USB / cháº¡y thá»­ nhanh |

---

## Kiáº¿n trÃºc Dá»± Ã¡n (Workspace Architecture)

```text
MinKey/
â”œâ”€â”€ crates/
â”‚   â”œâ”€â”€ minkey-core/           # LÃµi ngÃ´n ngá»¯ thuáº§n Rust (OS-agnostic: Telex/VNI/VIQR, AST, Snippets, Charsets)
â”‚   â”œâ”€â”€ minkey-platform-win/   # Win32 Hook, Atomic SendInput, Smart Per-App, Spatial HUD, 4x SSAA System Tray
â”‚   â””â”€â”€ minkey-ai/             # AI Inline Assistant (Web Companion, Antigravity/Codex CLI OAuth, API & Ollama)
â”œâ”€â”€ src-tauri/                 # Tauri v2 Desktop Host, Acrylic Vibrancy, Smart WebView2 Suspend & Eco RAM
â”œâ”€â”€ src/                       # React 19 + TypeScript + Tailwind CSS v4 Glassmorphism UI (Code-split)
â””â”€â”€ scripts/                   # CÃ´ng cá»¥ xuáº¥t bá»™ App Icon .ico 7 kÃ­ch thÆ°á»›c & áº£nh thÆ°Æ¡ng hiá»‡u NSIS/WiX
```

---

## HÆ°á»›ng dáº«n PhÃ¡t triá»ƒn & BiÃªn dá»‹ch tá»« MÃ£ nguá»“n

### YÃªu cáº§u mÃ´i trÆ°á»ng
- **Rust** (`stable-x86_64-pc-windows-msvc`, Edition 2024)
- **Node.js** `>= 20` vÃ  **pnpm** `>= 9`
- **Windows 10 / 11** (WebView2 Runtime cÃ³ sáºµn trÃªn Windows 11)

### Lá»‡nh thÆ°á»ng dÃ¹ng

```powershell
# 1. CÃ i Ä‘áº·t dependencies Frontend
pnpm install

# 2. Cháº¡y mÃ´i trÆ°á»ng phÃ¡t triá»ƒn (Hot Reload)
pnpm tauri dev

# 3. Kiá»ƒm tra tÄ©nh & cháº¡y toÃ n bá»™ bá»™ kiá»ƒm thá»­ tá»± Ä‘á»™ng (44/44 tests)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm run typecheck

# 4. ÄÃ³ng gÃ³i báº£n cháº¡y Ä‘á»™c láº­p (Portable .exe)
pnpm tauri build --no-bundle

# 5. ÄÃ³ng gÃ³i trá»n bá»™ cÃ i Ä‘áº·t Windows (.exe NSIS & .msi)
pnpm tauri build
```

---

## TÃ¡c giáº£ & Báº£n quyá»n

- **TÃ¡c giáº£**: **Quá»‘c Minh** ([@pqminh-4](https://github.com/pqminh-4))
- **Giáº¥y phÃ©p**: PhÃ¡t hÃ nh theo giáº¥y phÃ©p [MIT License](LICENSE).
