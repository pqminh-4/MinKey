"""
MinKey Brand Asset Pipeline — MinLogo v2.0 (by Quốc Minh)
---------------------------------------------------------
Reads the official MinLogo v2.0 artwork (`docs/assets/minkey-logo.png` 512x512 master,
with optional `--source` / `MINKEY_LOGO_SOURCE` or `D:\\Antigravity\\MinDesign\\assets\\logos-v2\\minkey.png` fallback)
and generates only the runtime & NSIS installer assets actively referenced by MinKey:
  1. `packaging/icons/icon.ico` (7 crisp RGBA layers: 16, 24, 32, 48, 64, 128, 256 px)
  2. `packaging/icons/32x32.png` (window icon) & `packaging/icons/128x128.png` (in-app brand emblem)
  3. NSIS 24-bit BMP branding (`installer-sidebar.bmp` 164x314, `installer-header.bmp` 150x57)
"""

import argparse
import os
import re
import struct
from io import BytesIO
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
IN_REPO_LOGO = ROOT / "docs" / "assets" / "minkey-logo.png"
MINLOGO_V2_FALLBACK = Path(r"D:\Antigravity\MinDesign\assets\logos-v2\minkey.png")
ICONS_DIR = ROOT / "packaging" / "icons"
CARGO_TOML = ROOT / "Cargo.toml"


def read_app_version() -> str:
    raw = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', raw)
    if not m:
        raise ValueError(f"Missing workspace 'version' in {CARGO_TOML}")
    return m.group(1).strip()


def resolve_logo_source(cli_source: str | None) -> Path:
    candidates: list[Path] = []
    if cli_source:
        candidates.append(Path(cli_source))
    env_source = os.environ.get("MINKEY_LOGO_SOURCE")
    if env_source:
        candidates.append(Path(env_source))
    candidates.append(IN_REPO_LOGO)
    candidates.append(MINLOGO_V2_FALLBACK)
    for path in candidates:
        if path.is_file():
            return path
    raise FileNotFoundError(
        "Missing MinLogo v2.0 source image. Checked: "
        + ", ".join(str(p) for p in candidates)
    )


def load_minlogo_master(src_path: Path) -> Image.Image:
    """Loads MinLogo v2.0 RGBA directly without double-cropping its existing squircle & gold rim."""
    im = Image.open(src_path).convert("RGBA")
    if im.width != im.height:
        side = max(im.width, im.height)
        square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        square.paste(im, ((side - im.width) // 2, (side - im.height) // 2))
        im = square
    return im


def save_multi_size_ico(master: Image.Image, ico_path: Path) -> None:
    """Writes a standard 7-size 32-bit RGBA PNG-in-ICO (16, 24, 32, 48, 64, 128, 256) with small-size sharpening."""
    sizes = [16, 24, 32, 48, 64, 128, 256]
    png_blobs: list[tuple[int, bytes]] = []
    for s in sizes:
        frame = master.resize((s, s), Image.Resampling.LANCZOS)
        if s <= 32:
            rgb = frame.convert("RGB").filter(
                ImageFilter.UnsharpMask(radius=0.7, percent=85, threshold=2)
            )
            r, g, b = rgb.split()
            _, _, _, a = frame.split()
            frame = Image.merge("RGBA", (r, g, b, a))
        buf = BytesIO()
        frame.save(buf, format="PNG", optimize=True)
        png_blobs.append((s, buf.getvalue()))

    header = struct.pack("<HHH", 0, 1, len(png_blobs))
    offset = 6 + 16 * len(png_blobs)
    entries = []
    for s, blob in png_blobs:
        w_byte = 0 if s == 256 else s
        h_byte = 0 if s == 256 else s
        entries.append(
            struct.pack("<BBBBHHII", w_byte, h_byte, 0, 0, 1, 32, len(blob), offset)
        )
        offset += len(blob)

    ico_path.write_bytes(header + b"".join(entries) + b"".join(b for _, b in png_blobs))


def load_font(bold: bool, size: int) -> ImageFont.FreeTypeFont | ImageFont.ImageFont:
    candidates = (
        [
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            r"C:\Windows\Fonts\SegUIVar.ttf",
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


def make_sequoia_cobalt_backdrop(w: int, h: int) -> Image.Image:
    """Calm 2-tone diagonal Cobalt Sapphire + Soft Periwinkle wash on Dark Charcoal/Slate (#12141A)."""
    img = Image.new("RGBA", (w, h), (18, 20, 26, 255))
    pix = img.load()
    base = (18.0, 20.0, 26.0)
    wash_a = (28.0, 42.0, 70.0)   # Cobalt Sapphire subtle wash
    wash_b = (36.0, 38.0, 64.0)   # Soft Periwinkle subtle wash

    for y in range(h):
        v = y / max(1, h - 1)
        top_w = (1.0 - v) ** 1.25
        for x in range(w):
            u = x / max(1, w - 1)
            diag_tl = max(0.0, min(1.0, (1.0 - u) * 0.58 + (1.0 - v) * 0.42))
            diag_br = max(0.0, min(1.0, u * 0.54 + v * 0.46))
            w1 = min(0.76, top_w * (1.0 - u) * 0.66 + diag_tl * 0.18)
            w2 = min(0.58, top_w * u * 0.34 + diag_br * diag_br * 0.38)
            total = min(0.86, w1 + w2)
            scale = (0.86 / (w1 + w2)) if (w1 + w2) > 0.86 else 1.0
            wa = w1 * scale
            wb2 = w2 * scale
            wb = 1.0 - total
            r = int(max(0.0, min(255.0, base[0] * wb + wash_a[0] * wa + wash_b[0] * wb2)))
            g = int(max(0.0, min(255.0, base[1] * wb + wash_a[1] * wa + wash_b[1] * wb2)))
            b = int(max(0.0, min(255.0, base[2] * wb + wash_a[2] * wa + wash_b[2] * wb2)))
            pix[x, y] = (r, g, b, 255)
    return img


def generate_installer_bmps(master_icon: Image.Image, app_version: str) -> None:
    f_title = load_font(True, 20)
    f_sub = load_font(False, 11)
    f_small_bold = load_font(True, 11)
    f_tiny = load_font(False, 10)

    # 1) NSIS Sidebar (164 x 314, 24-bit RGB BMP)
    sb = make_sequoia_cobalt_backdrop(164, 314)
    icon_92 = master_icon.resize((92, 92), Image.Resampling.LANCZOS)
    sb.alpha_composite(icon_92, ((164 - 92) // 2, 48))
    d = ImageDraw.Draw(sb)
    t_w = d.textlength("MinKey", font=f_title)
    d.text(((164 - t_w) / 2, 152), "MinKey", fill=(244, 246, 250, 255), font=f_title)
    sub1 = "Native Rust Vietnamese IME"
    s1_w = d.textlength(sub1, font=f_sub)
    d.text(((164 - s1_w) / 2, 180), sub1, fill=(152, 178, 250, 255), font=f_sub)
    d.line([(28, 214), (136, 214)], fill=(142, 149, 164, 80), width=1)
    author = "by Quốc Minh"
    au_w = d.textlength(author, font=f_small_bold)
    d.text(((164 - au_w) / 2, 260), author, fill=(224, 229, 238, 255), font=f_small_bold)
    ver = f"v{app_version} · 100% Native Rust"
    v_w = d.textlength(ver, font=f_tiny)
    d.text(((164 - v_w) / 2, 280), ver, fill=(152, 162, 180, 235), font=f_tiny)
    d.line([(163, 0), (163, 313)], fill=(123, 140, 222, 95), width=1)
    sb.convert("RGB").save(ICONS_DIR / "installer-sidebar.bmp", format="BMP")

    # 2) NSIS Header (150 x 57, 24-bit RGB BMP)
    hd = make_sequoia_cobalt_backdrop(150, 57)
    icon_40 = master_icon.resize((40, 40), Image.Resampling.LANCZOS)
    hd.alpha_composite(icon_40, (12, 9))
    dh = ImageDraw.Draw(hd)
    dh.text((58, 12), "MinKey", fill=(244, 246, 250, 255), font=load_font(True, 15))
    dh.text((58, 32), "by Quốc Minh", fill=(152, 178, 250, 255), font=load_font(False, 10))
    hd.convert("RGB").save(ICONS_DIR / "installer-header.bmp", format="BMP")


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate MinKey MinLogo v2.0 icon & NSIS assets.")
    parser.add_argument("--source", type=str, default=None, help="Override path to MinLogo v2.0 PNG")
    args = parser.parse_args()

    src_path = resolve_logo_source(args.source)
    ICONS_DIR.mkdir(parents=True, exist_ok=True)
    app_version = read_app_version()

    master = load_minlogo_master(src_path)
    master.resize((128, 128), Image.Resampling.LANCZOS).save(
        ICONS_DIR / "128x128.png", format="PNG", optimize=True
    )
    master.resize((32, 32), Image.Resampling.LANCZOS).save(
        ICONS_DIR / "32x32.png", format="PNG", optimize=True
    )
    save_multi_size_ico(master, ICONS_DIR / "icon.ico")
    generate_installer_bmps(master, app_version)
    print(
        f"Generated MinKey v{app_version} MinLogo v2.0 icons & NSIS assets from {src_path} -> {ICONS_DIR}"
    )


if __name__ == "__main__":
    main()
