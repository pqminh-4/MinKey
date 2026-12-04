"""
MinKey Brand Asset Pipeline (by Quốc Minh)
------------------------------------------
Generates:
  1. `src-tauri/icons/app-icon-master.png` (1024x1024 RGBA Squircle with soft shadow)
  2. `src-tauri/icons/icon.ico` (7 crisp RGBA layers: 16, 24, 32, 48, 64, 128, 256 px)
  3. Standard Tauri PNG sizes (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`)
  4. NSIS 24-bit BMP branding (`installer-sidebar.bmp` 164x314, `installer-header.bmp` 150x57)
  5. WiX MSI 24-bit BMP branding (`wix-dialog.bmp` 493x312, `wix-banner.bmp` 493x58)
"""

import json
import struct
from io import BytesIO
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
SRC_MASTER = ROOT / "scripts" / "minkey-master-source.png"
ICONS_DIR = ROOT / "src-tauri" / "icons"
TAURI_CONF = ROOT / "src-tauri" / "tauri.conf.json"


def read_app_version() -> str:
    data = json.loads(TAURI_CONF.read_text(encoding="utf-8"))
    ver = str(data.get("version", "")).strip()
    if not ver:
        raise ValueError(f"Missing 'version' in {TAURI_CONF}")
    return ver


def build_squircle_mask(size: int, pad_ratio: float = 0.055, exponent: float = 4.6) -> Image.Image:
    ms = size * 2
    mpad = int(round(ms * pad_ratio))
    half = (ms - 2 * mpad) / 2.0
    cx = cy = ms / 2.0
    mask = Image.new("L", (ms, ms), 0)
    pix = mask.load()
    for y in range(ms):
        dy = abs((y + 0.5 - cy) / half)
        if dy > 1.03:
            continue
        dyn = dy**exponent
        for x in range(ms):
            dx = abs((x + 0.5 - cx) / half)
            if dx > 1.03:
                continue
            val = (dx**exponent + dyn) ** (1.0 / exponent)
            if val <= 0.992:
                pix[x, y] = 255
            elif val < 1.008:
                pix[x, y] = int(255 * (1.008 - val) / 0.016)
    return mask.resize((size, size), Image.Resampling.LANCZOS)


def render_master_squircle(src_path: Path, size: int = 1024) -> Image.Image:
    im = Image.open(src_path).convert("RGBA")
    pad = int(round(size * 0.055))
    inner = size - 2 * pad
    mask = build_squircle_mask(size, pad_ratio=0.055, exponent=4.6)

    cropped = im.resize((inner, inner), Image.Resampling.LANCZOS)
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    canvas.paste(cropped, (pad, pad))
    canvas.putalpha(mask)

    # Subtle ambient drop shadow beneath the squircle for crisp depth on both light & dark taskbars
    shadow_alpha = mask.filter(ImageFilter.GaussianBlur(radius=size * 0.022))
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    s_layer = Image.new("RGBA", (size, size), (6, 10, 28, 128))
    s_layer.putalpha(shadow_alpha.point(lambda a: int(a * 0.44)))
    out.alpha_composite(s_layer, (0, int(size * 0.016)))
    out.alpha_composite(canvas)
    return out


def save_multi_size_ico(master: Image.Image, ico_path: Path) -> None:
    """Writes a standard 7-size 32-bit RGBA PNG-in-ICO (16, 24, 32, 48, 64, 128, 256) with small-size sharpening."""
    sizes = [16, 24, 32, 48, 64, 128, 256]
    png_blobs: list[tuple[int, bytes]] = []
    for s in sizes:
        frame = master.resize((s, s), Image.Resampling.LANCZOS)
        if s <= 32:
            # Gentle clarity boost for 16px / 24px / 32px Windows Titlebar & Explorer icons
            rgb = frame.convert("RGB").filter(ImageFilter.UnsharpMask(radius=0.7, percent=85, threshold=2))
            r, g, b = rgb.split()
            _, _, _, a = frame.split()
            frame = Image.merge("RGBA", (r, g, b, a))
        buf = BytesIO()
        frame.save(buf, format="PNG", optimize=True)
        png_blobs.append((s, buf.getvalue()))

    # ICONDIR header (6 bytes) + N * ICONDIRENTRY (16 bytes each)
    header = struct.pack("<HHH", 0, 1, len(png_blobs))
    offset = 6 + 16 * len(png_blobs)
    entries = []
    for s, blob in png_blobs:
        w_byte = 0 if s == 256 else s
        h_byte = 0 if s == 256 else s
        entries.append(struct.pack("<BBBBHHII", w_byte, h_byte, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)

    ico_path.write_bytes(header + b"".join(entries) + b"".join(b for _, b in png_blobs))


def load_font(bold: bool, size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    candidates = (
        [
            r"C:\Windows\Fonts\SegUIVar.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ]
        if bold
        else [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ]
    )
    for p in candidates:
        if Path(p).is_file():
            try:
                return ImageFont.truetype(p, size)
            except Exception:
                pass
    return ImageFont.load_default()


def make_aurora_backdrop(w: int, h: int) -> Image.Image:
    """Rich Obsidian-Indigo-Cyan Aurora vertical gradient backdrop matching MinKey Dashboard."""
    img = Image.new("RGBA", (w, h), (10, 14, 26, 255))
    pix = img.load()
    for y in range(h):
        ty = y / max(1, h - 1)
        for x in range(w):
            tx = x / max(1, w - 1)
            # Deep obsidian base with subtle royal-indigo top-left & cyber-cyan bottom-right glow
            r = 10 + int(34 * (1 - ty) * (0.4 + 0.6 * (1 - tx))) + int(4 * ty * tx)
            g = 14 + int(28 * (1 - ty) * (0.5 + 0.5 * (1 - tx))) + int(68 * ty * (0.35 + 0.65 * tx))
            b = 28 + int(92 * (1 - ty) * (0.5 + 0.5 * (1 - tx))) + int(102 * ty * (0.4 + 0.6 * tx))
            pix[x, y] = (min(255, r), min(255, g), min(255, b), 255)

    # Soft aurora glow orbs
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([-w // 3, -h // 6, int(w * 0.9), int(h * 0.55)], fill=(99, 102, 241, 70))
    gd.ellipse([int(w * 0.15), int(h * 0.45), int(w * 1.3), int(h * 1.15)], fill=(6, 182, 212, 62))
    glow = glow.filter(ImageFilter.GaussianBlur(radius=max(14, w // 4)))
    img.alpha_composite(glow)
    return img


def generate_installer_bmps(master_icon: Image.Image, app_version: str) -> None:
    f_title = load_font(True, 20)
    f_sub = load_font(False, 11)
    f_small_bold = load_font(True, 11)
    f_tiny = load_font(False, 10)

    # 1) NSIS Sidebar (164 x 314, 24-bit RGB BMP)
    sb = make_aurora_backdrop(164, 314)
    icon_96 = master_icon.resize((92, 92), Image.Resampling.LANCZOS)
    sb.alpha_composite(icon_96, ((164 - 92) // 2, 48))
    d = ImageDraw.Draw(sb)
    # Centered brand typography
    t_w = d.textlength("MinKey", font=f_title)
    d.text(((164 - t_w) / 2, 152), "MinKey", fill=(248, 250, 252, 255), font=f_title)
    sub1 = "Next-Gen Vietnamese IME"
    s1_w = d.textlength(sub1, font=f_sub)
    d.text(((164 - s1_w) / 2, 180), sub1, fill=(165, 243, 252, 255), font=f_sub)
    # Subtle glass hairline
    d.line([(28, 214), (136, 214)], fill=(148, 163, 184, 70), width=1)
    author = "by Quốc Minh"
    au_w = d.textlength(author, font=f_small_bold)
    d.text(((164 - au_w) / 2, 262), author, fill=(224, 231, 255, 255), font=f_small_bold)
    ver = f"v{app_version} · Rust + Tauri v2"
    v_w = d.textlength(ver, font=f_tiny)
    d.text(((164 - v_w) / 2, 282), ver, fill=(148, 163, 184, 220), font=f_tiny)
    # Subtle right accent hairline
    d.line([(163, 0), (163, 313)], fill=(6, 182, 212, 110), width=1)
    sb.convert("RGB").save(ICONS_DIR / "installer-sidebar.bmp", format="BMP")

    # 2) NSIS Header (150 x 57, 24-bit RGB BMP)
    hd = make_aurora_backdrop(150, 57)
    icon_40 = master_icon.resize((40, 40), Image.Resampling.LANCZOS)
    hd.alpha_composite(icon_40, (12, 9))
    dh = ImageDraw.Draw(hd)
    dh.text((58, 12), "MinKey", fill=(248, 250, 252, 255), font=load_font(True, 15))
    dh.text((58, 32), "by Quốc Minh", fill=(165, 243, 252, 255), font=load_font(False, 10))
    hd.convert("RGB").save(ICONS_DIR / "installer-header.bmp", format="BMP")

    # 3) WiX MSI Dialog (493 x 312, 24-bit RGB BMP) — left 164px brand panel + clean white right panel for MSI text
    wd = Image.new("RGBA", (493, 312), (255, 255, 255, 255))
    sb_cropped = sb.crop((0, 0, 164, 312))
    wd.alpha_composite(sb_cropped, (0, 0))
    dw = ImageDraw.Draw(wd)
    dw.line([(164, 0), (164, 311)], fill=(226, 232, 240, 255), width=1)
    wd.convert("RGB").save(ICONS_DIR / "wix-dialog.bmp", format="BMP")

    # 4) WiX MSI Banner (493 x 58, 24-bit RGB BMP) — white left area for MSI title + crisp right icon badge
    wb = Image.new("RGBA", (493, 58), (255, 255, 255, 255))
    icon_44 = master_icon.resize((44, 44), Image.Resampling.LANCZOS)
    wb.alpha_composite(icon_44, (493 - 54, 7))
    dwb = ImageDraw.Draw(wb)
    dwb.line([(0, 57), (492, 57)], fill=(226, 232, 240, 255), width=1)
    wb.convert("RGB").save(ICONS_DIR / "wix-banner.bmp", format="BMP")


def main() -> None:
    if not SRC_MASTER.is_file():
        raise FileNotFoundError(f"Missing master source image: {SRC_MASTER}")
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    app_version = read_app_version()

    master = render_master_squircle(SRC_MASTER, size=1024)
    master.save(ICONS_DIR / "app-icon-master.png", format="PNG", optimize=True)
    master.resize((512, 512), Image.Resampling.LANCZOS).save(ICONS_DIR / "icon.png", format="PNG", optimize=True)
    master.resize((256, 256), Image.Resampling.LANCZOS).save(ICONS_DIR / "128x128@2x.png", format="PNG", optimize=True)
    master.resize((128, 128), Image.Resampling.LANCZOS).save(ICONS_DIR / "128x128.png", format="PNG", optimize=True)
    master.resize((32, 32), Image.Resampling.LANCZOS).save(ICONS_DIR / "32x32.png", format="PNG", optimize=True)

    save_multi_size_ico(master, ICONS_DIR / "icon.ico")
    generate_installer_bmps(master, app_version)
    print(f"Generated all MinKey v{app_version} icon & installer assets successfully!")


if __name__ == "__main__":
    main()
