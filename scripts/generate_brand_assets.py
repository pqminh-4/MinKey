"""
MinKey Brand Asset Pipeline (by Quốc Minh)
------------------------------------------
Generates ONLY the 4 assets actively consumed by the native Rust app & NSIS installer:
  1. `packaging/icons/icon.ico` (7 crisp RGBA layers: 16, 24, 32, 48, 64, 128, 256 px)
  2. `packaging/icons/32x32.png` (embedded Iced window icon)
  3. `packaging/icons/installer-sidebar.bmp` (164x314 24-bit RGB BMP)
  4. `packaging/icons/installer-header.bmp` (150x57 24-bit RGB BMP)
"""

import re
import struct
from io import BytesIO
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
SRC_MASTER = ROOT / "scripts" / "minkey-master-source.png"
ICONS_DIR = ROOT / "packaging" / "icons"
CARGO_TOML = ROOT / "Cargo.toml"
BUNDLED_FONTS_DIR = ROOT / "vendor" / "mindesign" / "assets" / "fonts"


def read_app_version() -> str:
    raw = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', raw)
    if not m:
        raise ValueError(f"Missing workspace 'version' in {CARGO_TOML}")
    return m.group(1).strip()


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


def source_has_transparent_corners(im: Image.Image) -> bool:
    """Detects whether the master artwork already ships as a transparent squircle icon."""
    w, h = im.size
    corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)]
    return all(im.getpixel(pt)[3] < 16 for pt in corners)


def render_master_squircle(src_path: Path, size: int = 1024) -> Image.Image:
    im = Image.open(src_path).convert("RGBA")
    if source_has_transparent_corners(im):
        # Source already carries its own transparent squircle bezel & shadow — preserve intact.
        return im.resize((size, size), Image.Resampling.LANCZOS)

    pad = int(round(size * 0.055))
    inner = size - 2 * pad
    mask = build_squircle_mask(size, pad_ratio=0.055, exponent=4.6)

    cropped = im.resize((inner, inner), Image.Resampling.LANCZOS)
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    canvas.paste(cropped, (pad, pad))
    canvas.putalpha(mask)

    shadow_alpha = mask.filter(ImageFilter.GaussianBlur(radius=size * 0.022))
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    s_layer = Image.new("RGBA", (size, size), (6, 10, 28, 128))
    s_layer.putalpha(shadow_alpha.point(lambda a: int(a * 0.44)))
    out.alpha_composite(s_layer, (0, int(size * 0.016)))
    out.alpha_composite(canvas)
    return out


def sharpen_rgba_premultiplied(frame: Image.Image) -> Image.Image:
    """Applies small-size UnsharpMask in premultiplied RGB space to eliminate dark alpha-edge halos."""
    w, h = frame.size
    src = frame.convert("RGBA")
    src_px = src.load()
    premul = Image.new("RGB", (w, h))
    premul_px = premul.load()
    for y in range(h):
        for x in range(w):
            r, g, b, a = src_px[x, y]
            premul_px[x, y] = (
                (r * a + 127) // 255,
                (g * a + 127) // 255,
                (b * a + 127) // 255,
            )

    sharp_premul = premul.filter(ImageFilter.UnsharpMask(radius=0.7, percent=85, threshold=2))
    sp_px = sharp_premul.load()
    out = Image.new("RGBA", (w, h))
    out_px = out.load()
    for y in range(h):
        for x in range(w):
            _, _, _, a = src_px[x, y]
            if a == 0:
                out_px[x, y] = (0, 0, 0, 0)
            else:
                pr, pg, pb = sp_px[x, y]
                out_px[x, y] = (
                    min(255, max(0, (pr * 255 + a // 2) // a)),
                    min(255, max(0, (pg * 255 + a // 2) // a)),
                    min(255, max(0, (pb * 255 + a // 2) // a)),
                    a,
                )
    return out


def save_multi_size_ico(master: Image.Image, ico_path: Path) -> None:
    """Writes a standard 7-size 32-bit RGBA PNG-in-ICO (16, 24, 32, 48, 64, 128, 256) with halo-free sharpening."""
    sizes = [16, 24, 32, 48, 64, 128, 256]
    png_blobs: list[tuple[int, bytes]] = []
    for s in sizes:
        frame = master.resize((s, s), Image.Resampling.LANCZOS)
        if s <= 32:
            frame = sharpen_rgba_premultiplied(frame)
        buf = BytesIO()
        frame.save(buf, format="PNG", optimize=True)
        png_blobs.append((s, buf.getvalue()))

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
            str(BUNDLED_FONTS_DIR / "BeVietnamPro-Bold.ttf"),
            str(BUNDLED_FONTS_DIR / "BeVietnamPro-SemiBold.ttf"),
            str(BUNDLED_FONTS_DIR / "Inter-Bold.ttf"),
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            r"C:\Windows\Fonts\SegUIVar.ttf",
        ]
        if bold
        else [
            str(BUNDLED_FONTS_DIR / "BeVietnamPro-Regular.ttf"),
            str(BUNDLED_FONTS_DIR / "Inter-Regular.ttf"),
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


def make_charcoal_sapphire_backdrop(w: int, h: int) -> Image.Image:
    """Warm Matte Charcoal & Sapphire subtle studio backdrop matching MinKey Native Bento UI."""
    img = Image.new("RGBA", (w, h), (18, 19, 23, 255))
    pix = img.load()
    for y in range(h):
        ty = y / max(1, h - 1)
        for x in range(w):
            tx = x / max(1, w - 1)
            r = 18 + int(16 * (1 - ty) * (0.4 + 0.6 * (1 - tx)))
            g = 20 + int(28 * (1 - ty) * (0.5 + 0.5 * (1 - tx))) + int(12 * ty * tx)
            b = 26 + int(64 * (1 - ty) * (0.5 + 0.5 * (1 - tx))) + int(32 * ty * tx)
            pix[x, y] = (min(255, r), min(255, g), min(255, b), 255)

    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([-w // 3, -h // 6, int(w * 0.9), int(h * 0.55)], fill=(59, 130, 246, 58))
    gd.ellipse([int(w * 0.15), int(h * 0.5), int(w * 1.25), int(h * 1.15)], fill=(37, 99, 235, 42))
    glow = glow.filter(ImageFilter.GaussianBlur(radius=max(14, w // 4)))
    img.alpha_composite(glow)
    return img


def generate_installer_bmps(master_icon: Image.Image, app_version: str) -> None:
    f_title = load_font(True, 20)
    f_sub = load_font(False, 11)
    f_small_bold = load_font(True, 11)
    f_tiny = load_font(False, 10)

    # 1) NSIS Sidebar (164 x 314, 24-bit RGB BMP)
    sb = make_charcoal_sapphire_backdrop(164, 314)
    icon_92 = master_icon.resize((92, 92), Image.Resampling.LANCZOS)
    sb.alpha_composite(icon_92, ((164 - 92) // 2, 48))
    d = ImageDraw.Draw(sb)
    t_w = d.textlength("MinKey", font=f_title)
    d.text(((164 - t_w) / 2, 152), "MinKey", fill=(244, 245, 247, 255), font=f_title)
    sub1 = "Native Rust Vietnamese IME"
    s1_w = d.textlength(sub1, font=f_sub)
    d.text(((164 - s1_w) / 2, 180), sub1, fill=(147, 197, 253, 255), font=f_sub)
    d.line([(28, 214), (136, 214)], fill=(148, 163, 184, 70), width=1)
    author = "by Quốc Minh"
    au_w = d.textlength(author, font=f_small_bold)
    d.text(((164 - au_w) / 2, 262), author, fill=(226, 232, 240, 255), font=f_small_bold)
    ver = f"v{app_version} · 100% Native Rust"
    v_w = d.textlength(ver, font=f_tiny)
    d.text(((164 - v_w) / 2, 282), ver, fill=(148, 163, 184, 220), font=f_tiny)
    d.line([(163, 0), (163, 313)], fill=(59, 130, 246, 110), width=1)
    sb.convert("RGB").save(ICONS_DIR / "installer-sidebar.bmp", format="BMP")

    # 2) NSIS Header (150 x 57, 24-bit RGB BMP)
    hd = make_charcoal_sapphire_backdrop(150, 57)
    icon_40 = master_icon.resize((40, 40), Image.Resampling.LANCZOS)
    hd.alpha_composite(icon_40, (12, 9))
    dh = ImageDraw.Draw(hd)
    dh.text((58, 12), "MinKey", fill=(244, 245, 247, 255), font=load_font(True, 15))
    dh.text((58, 32), "by Quốc Minh", fill=(147, 197, 253, 255), font=load_font(False, 10))
    hd.convert("RGB").save(ICONS_DIR / "installer-header.bmp", format="BMP")


def main() -> None:
    if not SRC_MASTER.is_file():
        raise FileNotFoundError(f"Missing master source image: {SRC_MASTER}")
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    app_version = read_app_version()

    master = render_master_squircle(SRC_MASTER, size=1024)
    icon_32 = sharpen_rgba_premultiplied(master.resize((32, 32), Image.Resampling.LANCZOS))
    icon_32.save(ICONS_DIR / "32x32.png", format="PNG", optimize=True)

    save_multi_size_ico(master, ICONS_DIR / "icon.ico")
    generate_installer_bmps(master, app_version)
    print(f"Generated MinKey v{app_version} runtime icon & NSIS installer assets in {ICONS_DIR}!")


if __name__ == "__main__":
    main()
