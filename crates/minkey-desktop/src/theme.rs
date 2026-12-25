use iced::widget::{
    button, container, image as iced_image, pick_list, scrollable, text_editor, text_input, toggler,
};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentId {
    Sapphire,
    Indigo,
    Emerald,
    Amber,
    Rose,
}

impl AccentId {
    pub fn from_str_name(s: &str) -> Self {
        match s {
            "indigo" => Self::Indigo,
            "emerald" => Self::Emerald,
            "amber" => Self::Amber,
            "rose" => Self::Rose,
            _ => Self::Sapphire,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sapphire => "sapphire",
            Self::Indigo => "indigo",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
            Self::Rose => "rose",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sapphire => "Cobalt",
            Self::Indigo => "Indigo",
            Self::Emerald => "Emerald",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
        }
    }

    pub const ALL: [AccentId; 5] = [
        Self::Indigo,
        Self::Sapphire,
        Self::Emerald,
        Self::Amber,
        Self::Rose,
    ];
}

/// Crafted Studio Minimalism palette sheet for MinKey (Warm Porcelain Light · Neutral Graphite Dark).
/// Zero neon glows, zero blue-tinted AI dark surfaces, strict WCAG AA/AAA readability.
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokens {
    pub is_dark: bool,
    pub is_lite: bool,
    #[allow(dead_code)]
    pub accent_id: AccentId,

    // Clean Neutral Surface Hierarchy
    pub bg_window: Color,
    pub bg_topbar: Color,
    pub bg_rail_top: Color,
    pub bg_rail_bottom: Color,
    pub bg_glass_top: Color,
    pub bg_glass_bottom: Color,
    pub bg_glass_hover_top: Color,
    pub bg_glass_hover_bottom: Color,
    pub bg_bento_hover: Color,
    pub bg_recessed: Color,
    pub bg_pill_track: Color,
    pub bg_pill_active_top: Color,
    pub bg_pill_active_bottom: Color,
    pub bg_elevated: Color,
    pub bg_overlay: Color,

    // Hairline Neutral Borders
    pub border_glass_bright: Color,
    pub border_subtle: Color,
    pub border_default: Color,
    pub border_strong: Color,
    pub dwm_border_rgb: (u8, u8, u8),

    // Typography
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_on_accent: Color,

    // Restrained Studio Accent Tones
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_deep: Color,
    pub accent_light: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_text: Color,

    // Restrained Feature Icon Tints (muted studio tones, zero neon)
    pub feat_cyan: Color,
    pub feat_violet: Color,
    pub feat_emerald: Color,
    pub feat_amber: Color,

    // Semantic statuses
    pub ok: Color,
    pub ok_bg: Color,
    pub ok_border: Color,
    pub warn: Color,
    pub warn_bg: Color,
    pub warn_border: Color,
    pub err: Color,
    pub err_bg: Color,
    pub err_border: Color,

    // Controls
    pub toggle_off_bg: Color,
    pub toggle_off_knob: Color,
}

const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

const fn rgba8(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(c: Color) -> f32 {
    0.2126 * srgb_channel_to_linear(c.r)
        + 0.7152 * srgb_channel_to_linear(c.g)
        + 0.0722 * srgb_channel_to_linear(c.b)
}

pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Picks crisp white or deep charcoal ink for highest WCAG AA/AAA readability on solid accents.
pub fn best_contrast_ink(bg: Color) -> Color {
    let dark_ink = rgb8(17, 18, 20);
    if contrast_ratio(Color::WHITE, bg) >= contrast_ratio(dark_ink, bg) {
        Color::WHITE
    } else {
        dark_ink
    }
}

impl PaletteTokens {
    pub fn build(is_dark: bool, accent_id: AccentId, is_lite: bool) -> Self {
        let (
            accent,
            accent_hover,
            accent_deep,
            accent_light,
            accent_text,
            accent_soft,
            accent_border,
        ) = match (is_dark, accent_id) {
            (true, AccentId::Indigo) => (
                rgb8(88, 86, 214),
                rgb8(76, 74, 198),
                rgb8(67, 56, 202),
                rgb8(129, 140, 248),
                rgb8(165, 180, 252),
                rgba8(129, 140, 248, 0.14),
                rgba8(129, 140, 248, 0.32),
            ),
            (false, AccentId::Indigo) => (
                rgb8(79, 70, 229),
                rgb8(67, 56, 202),
                rgb8(55, 48, 163),
                rgb8(99, 102, 241),
                rgb8(67, 56, 202),
                rgba8(79, 70, 229, 0.09),
                rgba8(79, 70, 229, 0.26),
            ),
            (true, AccentId::Sapphire) => (
                rgb8(37, 99, 235),
                rgb8(29, 78, 216),
                rgb8(30, 64, 175),
                rgb8(96, 165, 250),
                rgb8(147, 197, 253),
                rgba8(96, 165, 250, 0.14),
                rgba8(96, 165, 250, 0.32),
            ),
            (false, AccentId::Sapphire) => (
                rgb8(37, 99, 235),
                rgb8(29, 78, 216),
                rgb8(30, 64, 175),
                rgb8(59, 130, 246),
                rgb8(29, 78, 216),
                rgba8(37, 99, 235, 0.09),
                rgba8(37, 99, 235, 0.26),
            ),
            (true, AccentId::Emerald) => (
                rgb8(16, 185, 129),
                rgb8(52, 211, 153),
                rgb8(4, 120, 87),
                rgb8(52, 211, 153),
                rgb8(110, 231, 183),
                rgba8(52, 211, 153, 0.14),
                rgba8(52, 211, 153, 0.32),
            ),
            (false, AccentId::Emerald) => (
                rgb8(21, 128, 61),
                rgb8(22, 101, 52),
                rgb8(20, 83, 45),
                rgb8(22, 163, 74),
                rgb8(21, 128, 61),
                rgba8(21, 128, 61, 0.09),
                rgba8(21, 128, 61, 0.25),
            ),
            (true, AccentId::Amber) => (
                rgb8(245, 158, 11),
                rgb8(251, 191, 36),
                rgb8(180, 83, 9),
                rgb8(251, 191, 36),
                rgb8(252, 211, 77),
                rgba8(245, 158, 11, 0.14),
                rgba8(245, 158, 11, 0.32),
            ),
            (false, AccentId::Amber) => (
                rgb8(180, 83, 9),
                rgb8(146, 64, 14),
                rgb8(120, 53, 15),
                rgb8(217, 119, 6),
                rgb8(146, 64, 14),
                rgba8(180, 83, 9, 0.09),
                rgba8(180, 83, 9, 0.26),
            ),
            (true, AccentId::Rose) => (
                rgb8(225, 29, 72),
                rgb8(190, 18, 60),
                rgb8(159, 18, 57),
                rgb8(251, 113, 133),
                rgb8(253, 164, 175),
                rgba8(244, 63, 94, 0.14),
                rgba8(244, 63, 94, 0.32),
            ),
            (false, AccentId::Rose) => (
                rgb8(190, 18, 60),
                rgb8(159, 18, 57),
                rgb8(136, 19, 55),
                rgb8(225, 29, 72),
                rgb8(159, 18, 57),
                rgba8(190, 18, 60, 0.09),
                rgba8(190, 18, 60, 0.26),
            ),
        };

        let text_on_accent = best_contrast_ink(accent);

        let mut tokens = if is_dark {
            // macOS Sequoia / Arc Dark Slate-Graphite (soft 2-tone wash shines through 84% glass cards)
            Self {
                is_dark: true,
                is_lite,
                accent_id,
                bg_window: rgb8(17, 19, 24),             // #111318
                bg_topbar: rgba8(20, 22, 28, 0.80),      // Translucent Sequoia chrome
                bg_rail_top: rgba8(20, 22, 28, 0.82),
                bg_rail_bottom: rgba8(18, 20, 26, 0.86),
                bg_glass_top: rgba8(31, 34, 42, 0.84),   // 84% soft glass top
                bg_glass_bottom: rgba8(24, 26, 33, 0.87),// 2.5% vertical satin depth
                bg_glass_hover_top: rgba8(40, 44, 54, 0.88),
                bg_glass_hover_bottom: rgba8(33, 36, 45, 0.90),
                bg_bento_hover: rgba8(40, 44, 54, 0.88),
                bg_recessed: rgba8(17, 19, 24, 0.68),
                bg_pill_track: rgba8(16, 18, 23, 0.64),
                bg_pill_active_top: rgba8(44, 48, 60, 0.94),
                bg_pill_active_bottom: rgba8(36, 40, 50, 0.94),
                bg_elevated: rgba8(34, 37, 46, 0.94),
                bg_overlay: rgba8(28, 31, 39, 0.96),
                border_glass_bright: rgba8(255, 255, 255, 0.14),
                border_subtle: rgba8(255, 255, 255, 0.085),
                border_default: rgba8(255, 255, 255, 0.125),
                border_strong: rgba8(255, 255, 255, 0.20),
                dwm_border_rgb: (46, 50, 62),
                text_primary: rgb8(244, 246, 250),
                text_secondary: rgb8(180, 186, 198),
                text_muted: rgb8(142, 149, 164),
                text_on_accent,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_soft,
                accent_border,
                accent_text,
                // macOS System Settings semantic muted tones
                feat_cyan: rgb8(96, 165, 250),    // Cobalt Sapphire
                feat_violet: rgb8(129, 140, 248), // Soft Periwinkle Indigo
                feat_emerald: rgb8(45, 212, 191), // Sequoia Teal
                feat_amber: rgb8(251, 191, 36),   // Warm Amber
                ok: rgb8(52, 211, 153),
                ok_bg: rgba8(16, 185, 129, 0.14),
                ok_border: rgba8(52, 211, 153, 0.30),
                warn: rgb8(251, 191, 36),
                warn_bg: rgba8(245, 158, 11, 0.14),
                warn_border: rgba8(251, 191, 36, 0.30),
                err: rgb8(248, 113, 113),
                err_bg: rgba8(239, 68, 68, 0.14),
                err_border: rgba8(248, 113, 113, 0.30),
                toggle_off_bg: rgb8(52, 56, 67),
                toggle_off_knob: rgb8(220, 224, 232),
            }
        } else {
            // macOS Sequoia / Arc Light Mist (2-tone gentle cobalt-porcelain wash through 85% glass cards)
            Self {
                is_dark: false,
                is_lite,
                accent_id,
                bg_window: rgb8(245, 246, 250),          // #F5F6FA
                bg_topbar: rgba8(250, 250, 253, 0.78),   // Translucent frosted top chrome
                bg_rail_top: rgba8(248, 249, 252, 0.80),
                bg_rail_bottom: rgba8(244, 245, 249, 0.84),
                bg_glass_top: rgba8(255, 255, 255, 0.88),// 88% airy frosted card top
                bg_glass_bottom: rgba8(252, 253, 255, 0.82),
                bg_glass_hover_top: rgba8(255, 255, 255, 0.96),
                bg_glass_hover_bottom: rgba8(246, 248, 253, 0.92),
                bg_bento_hover: rgba8(255, 255, 255, 0.95),
                bg_recessed: rgba8(236, 239, 246, 0.66),
                bg_pill_track: rgba8(229, 233, 242, 0.72),
                bg_pill_active_top: rgba8(255, 255, 255, 0.96),
                bg_pill_active_bottom: rgba8(250, 251, 254, 0.94),
                bg_elevated: rgba8(255, 255, 255, 0.95),
                bg_overlay: rgba8(255, 255, 255, 0.97),
                border_glass_bright: rgba8(255, 255, 255, 0.92),
                border_subtle: rgba8(28, 36, 56, 0.085),
                border_default: rgba8(28, 36, 56, 0.13),
                border_strong: rgba8(28, 36, 56, 0.21),
                dwm_border_rgb: (214, 219, 230),
                text_primary: rgb8(20, 23, 31),
                text_secondary: rgb8(71, 78, 94),
                text_muted: rgb8(97, 105, 122),
                text_on_accent,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_soft,
                accent_border,
                accent_text,
                // macOS System Settings semantic muted tones (Light high-contrast)
                feat_cyan: rgb8(37, 99, 235),     // Cobalt Sapphire
                feat_violet: rgb8(79, 70, 229),   // Studio Indigo
                feat_emerald: rgb8(13, 148, 136), // Deep Teal
                feat_amber: rgb8(217, 119, 6),    // Warm Amber
                ok: rgb8(15, 118, 110),
                ok_bg: rgba8(13, 148, 136, 0.10),
                ok_border: rgba8(13, 148, 136, 0.26),
                warn: rgb8(180, 83, 9),
                warn_bg: rgba8(180, 83, 9, 0.10),
                warn_border: rgba8(180, 83, 9, 0.26),
                err: rgb8(185, 28, 28),
                err_bg: rgba8(220, 38, 38, 0.09),
                err_border: rgba8(220, 38, 38, 0.26),
                toggle_off_bg: rgb8(206, 211, 222),
                toggle_off_knob: Color::WHITE,
            }
        };

        if is_lite {
            let bg = tokens.bg_window;
            let card = tokens.bg_glass_top;
            tokens.bg_topbar = preblend_opaque(tokens.bg_topbar, bg);
            tokens.bg_rail_top = preblend_opaque(tokens.bg_rail_top, bg);
            tokens.bg_rail_bottom = preblend_opaque(tokens.bg_rail_bottom, bg);
            tokens.bg_glass_top = preblend_opaque(tokens.bg_glass_top, bg);
            tokens.bg_glass_bottom = preblend_opaque(tokens.bg_glass_bottom, bg);
            tokens.bg_glass_hover_top = preblend_opaque(tokens.bg_glass_hover_top, bg);
            tokens.bg_glass_hover_bottom = preblend_opaque(tokens.bg_glass_hover_bottom, bg);
            tokens.bg_bento_hover = preblend_opaque(tokens.bg_bento_hover, bg);
            tokens.bg_recessed = preblend_opaque(tokens.bg_recessed, card);
            tokens.bg_pill_track = preblend_opaque(tokens.bg_pill_track, card);
            tokens.bg_pill_active_top = preblend_opaque(tokens.bg_pill_active_top, card);
            tokens.bg_pill_active_bottom = preblend_opaque(tokens.bg_pill_active_bottom, card);
            tokens.bg_elevated = preblend_opaque(tokens.bg_elevated, bg);
            tokens.accent_soft = preblend_opaque(tokens.accent_soft, card);
            tokens.ok_bg = preblend_opaque(tokens.ok_bg, card);
            tokens.warn_bg = preblend_opaque(tokens.warn_bg, card);
            tokens.err_bg = preblend_opaque(tokens.err_bg, card);
            tokens.toggle_off_bg = preblend_opaque(tokens.toggle_off_bg, card);
        }

        tokens
    }

    pub fn iced_theme(self) -> Theme {
        Theme::custom(
            if self.is_dark {
                "MinKey Graphite Dark".to_string()
            } else {
                "MinKey Porcelain Light".to_string()
            },
            iced::theme::Palette {
                background: self.bg_window,
                text: self.text_primary,
                primary: self.accent,
                success: self.ok,
                warning: self.warn,
                danger: self.err,
            },
        )
    }

    pub fn card_shadow(self) -> Shadow {
        if self.is_lite {
            Shadow::default()
        } else if self.is_dark {
            Shadow {
                color: rgba8(0, 0, 0, 0.24),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            }
        } else {
            Shadow {
                color: rgba8(24, 24, 27, 0.045),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            }
        }
    }

    pub fn popover_shadow(self) -> Shadow {
        if self.is_lite {
            Shadow::default()
        } else if self.is_dark {
            Shadow {
                color: rgba8(0, 0, 0, 0.55),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 30.0,
            }
        } else {
            Shadow {
                color: rgba8(24, 24, 27, 0.14),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 26.0,
            }
        }
    }
}

fn preblend_opaque(fg: Color, bg: Color) -> Color {
    let a = fg.a.clamp(0.0, 1.0);
    Color {
        r: fg.r * a + bg.r * (1.0 - a),
        g: fg.g * a + bg.g * (1.0 - a),
        b: fg.b * a + bg.b * (1.0 - a),
        a: 1.0,
    }
}

/* ============================================================================
   macOS Sequoia / Arc Calm 2-Tone Ambient Wash (Zero Neon Orbs)
   ============================================================================ */

pub const BACKDROP_W: u32 = 160;
pub const BACKDROP_H: u32 = 104;

pub fn generate_liquid_glass_backdrop_bytes(is_dark: bool, accent: AccentId) -> Vec<u8> {
    let w = BACKDROP_W as usize;
    let h = BACKDROP_H as usize;
    let mut pixels = vec![0u8; w * h * 4];

    // Curated 2-tone diagonal corner washes (subtle, organic, zero circular glow blobs)
    let (base, wash_a, wash_b): ([f32; 3], [f32; 3], [f32; 3]) = if is_dark {
        let base = [16.0, 18.0, 22.0];
        let pair = match accent {
            AccentId::Indigo => ([36.0, 34.0, 62.0], [22.0, 34.0, 48.0]),
            AccentId::Emerald => ([18.0, 44.0, 40.0], [20.0, 30.0, 46.0]),
            AccentId::Amber => ([46.0, 36.0, 24.0], [26.0, 28.0, 40.0]),
            AccentId::Rose => ([46.0, 26.0, 36.0], [26.0, 26.0, 44.0]),
            AccentId::Sapphire => ([22.0, 36.0, 60.0], [32.0, 30.0, 56.0]), // Cobalt + Periwinkle
        };
        (base, pair.0, pair.1)
    } else {
        let base = [246.0, 246.0, 249.0];
        let pair = match accent {
            AccentId::Indigo => ([232.0, 234.0, 250.0], [244.0, 238.0, 248.0]),
            AccentId::Emerald => ([228.0, 245.0, 238.0], [234.0, 242.0, 248.0]),
            AccentId::Amber => ([251.0, 242.0, 228.0], [243.0, 240.0, 234.0]),
            AccentId::Rose => ([250.0, 234.0, 238.0], [242.0, 238.0, 248.0]),
            AccentId::Sapphire => ([227.0, 237.0, 252.0], [238.0, 236.0, 250.0]), // Soft Cobalt Mist + Periwinkle
        };
        (base, pair.0, pair.1)
    };

    for y in 0..h {
        let v = y as f32 / (h.saturating_sub(1).max(1) as f32);
        let top_w = (1.0 - v).powf(1.25);
        for x in 0..w {
            let u = x as f32 / (w.saturating_sub(1).max(1) as f32);
            // Smooth 2-tone wash concentrated softly along top-left & top-right, settling into clean neutral below
            let w1 = top_w * (1.0 - u) * 0.72 + (1.0 - v) * 0.14;
            let w2 = top_w * u * 0.65 + v * u * 0.18;
            let sum = (w1 + w2).min(0.88);
            let wb = 1.0 - sum;

            let r = (base[0] * wb + wash_a[0] * w1 + wash_b[0] * w2).clamp(0.0, 255.0) as u8;
            let g = (base[1] * wb + wash_a[1] * w1 + wash_b[1] * w2).clamp(0.0, 255.0) as u8;
            let b = (base[2] * wb + wash_a[2] * w1 + wash_b[2] * w2).clamp(0.0, 255.0) as u8;

            let idx = (y * w + x) * 4;
            pixels[idx] = r;
            pixels[idx + 1] = g;
            pixels[idx + 2] = b;
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

pub fn generate_liquid_glass_backdrop(is_dark: bool, accent: AccentId) -> iced_image::Handle {
    let bytes = generate_liquid_glass_backdrop_bytes(is_dark, accent);
    iced_image::Handle::from_rgba(BACKDROP_W, BACKDROP_H, bytes)
}

/* ============================================================================
   macOS Sequoia / Arc Tactile Glass & Satin Widget Styles
   ============================================================================ */

pub fn satin_vertical(top: Color, bottom: Color) -> Background {
    Background::Gradient(iced::Gradient::Linear(
        iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bottom),
    ))
}

pub fn satin_accent_bg(base: Color, lift: f32) -> Background {
    let top = Color {
        r: (base.r + (1.0 - base.r) * lift).min(1.0),
        g: (base.g + (1.0 - base.g) * lift).min(1.0),
        b: (base.b + (1.0 - base.b) * lift).min(1.0),
        a: base.a,
    };
    let bot = Color {
        r: (base.r * (1.0 - lift * 0.65)).max(0.0),
        g: (base.g * (1.0 - lift * 0.65)).max(0.0),
        b: (base.b * (1.0 - lift * 0.65)).max(0.0),
        a: base.a,
    };
    satin_vertical(top, bot)
}

pub fn bento_container_style(p: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(if p.is_lite {
            Background::Color(p.bg_glass_top)
        } else {
            satin_vertical(p.bg_glass_top, p.bg_glass_bottom)
        }),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: p.card_shadow(),
        snap: true,
    }
}

pub fn recessed_container_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_recessed)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: radius.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn pill_track_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_pill_track)),
        text_color: Some(p.text_secondary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: radius.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn primary_button_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_c) = match status {
            button::Status::Hovered => (
                if p.is_lite {
                    Background::Color(p.accent_hover)
                } else {
                    satin_accent_bg(p.accent_hover, 0.08)
                },
                rgba8(255, 255, 255, 0.24),
            ),
            button::Status::Pressed => (Background::Color(p.accent_deep), Color::TRANSPARENT),
            button::Status::Disabled => (Background::Color(p.bg_recessed), p.border_subtle),
            button::Status::Active => (
                if p.is_lite {
                    Background::Color(p.accent)
                } else {
                    satin_accent_bg(p.accent, 0.08)
                },
                rgba8(255, 255, 255, 0.20),
            ),
        };
        let txt = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text_on_accent
        };
        button::Style {
            background: Some(bg),
            text_color: txt,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: radius.into(),
            },
            shadow: if p.is_lite || matches!(status, button::Status::Disabled) {
                Shadow::default()
            } else {
                Shadow {
                    color: rgba8(0, 0, 0, if p.is_dark { 0.28 } else { 0.10 }),
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 6.0,
                }
            },
            snap: true,
        }
    }
}

pub fn secondary_button_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_c) = match status {
            button::Status::Hovered => (Background::Color(p.bg_glass_hover_top), p.border_strong),
            button::Status::Pressed => (Background::Color(p.bg_recessed), p.border_strong),
            button::Status::Disabled => (Background::Color(p.bg_recessed), p.border_subtle),
            button::Status::Active => (Background::Color(p.bg_glass_top), p.border_default),
        };
        button::Style {
            background: Some(bg),
            text_color: if matches!(status, button::Status::Disabled) {
                p.text_muted
            } else {
                p.text_primary
            },
            border: Border {
                color: border_c,
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn ghost_button_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(p.bg_glass_hover_top)),
            button::Status::Pressed => Some(Background::Color(p.bg_recessed)),
            _ => None,
        };
        let txt = match status {
            button::Status::Hovered | button::Status::Pressed => p.text_primary,
            button::Status::Disabled => p.text_muted,
            button::Status::Active => p.text_secondary,
        };
        button::Style {
            background: bg,
            text_color: txt,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn danger_button_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_c) = match status {
            button::Status::Hovered => (
                if p.is_dark {
                    rgba8(239, 68, 68, 0.24)
                } else {
                    rgba8(220, 38, 38, 0.16)
                },
                p.err,
            ),
            button::Status::Pressed => (
                if p.is_dark {
                    rgba8(239, 68, 68, 0.34)
                } else {
                    rgba8(220, 38, 38, 0.22)
                },
                p.err,
            ),
            _ => (p.err_bg, p.err_border),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.err,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn close_window_button_style(
    p: PaletteTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(if p.is_dark {
                rgba8(239, 68, 68, 0.28)
            } else {
                rgba8(220, 38, 38, 0.14)
            })),
            text_color: p.err,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 6.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        },
        _ => button::Style {
            background: None,
            text_color: p.text_secondary,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        },
    }
}

pub fn text_editor_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, status| {
        let border_color = match status {
            text_editor::Status::Focused { .. } => p.accent,
            text_editor::Status::Hovered => p.border_strong,
            _ => p.border_subtle,
        };
        text_editor::Style {
            background: Background::Color(p.bg_recessed),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: radius.into(),
            },
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_soft,
        }
    }
}

pub fn text_input_style(
    p: PaletteTokens,
    radius: f32,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.border_strong,
            _ => p.border_subtle,
        };
        text_input::Style {
            background: Background::Color(p.bg_recessed),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: radius.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent_soft,
        }
    }
}

pub fn sandbox_input_style(
    p: PaletteTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, _status| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: p.text_muted,
        placeholder: p.text_muted,
        value: p.text_primary,
        selection: p.accent_soft,
    }
}

pub fn pick_list_style(p: PaletteTokens) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        let border_color = match status {
            pick_list::Status::Opened { .. } => p.accent,
            pick_list::Status::Hovered => p.border_strong,
            pick_list::Status::Active => p.border_default,
        };
        pick_list::Style {
            text_color: p.text_primary,
            placeholder_color: p.text_muted,
            handle_color: p.text_secondary,
            background: Background::Color(p.bg_recessed),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 8.0.into(),
            },
        }
    }
}

pub fn pick_list_menu_style(p: PaletteTokens) -> impl Fn(&Theme) -> iced::overlay::menu::Style {
    move |_| iced::overlay::menu::Style {
        background: Background::Color(p.bg_overlay),
        border: Border {
            color: p.border_strong,
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: p.text_primary,
        selected_text_color: p.text_on_accent,
        selected_background: Background::Color(p.accent),
        shadow: p.popover_shadow(),
    }
}

pub fn toggler_style(p: PaletteTokens) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    colored_toggler_style(p, p.accent)
}

pub fn colored_toggler_style(
    p: PaletteTokens,
    active_color: Color,
) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_, status| {
        let is_toggled = matches!(
            status,
            toggler::Status::Active { is_toggled: true }
                | toggler::Status::Hovered { is_toggled: true }
        );
        let is_hovered = matches!(status, toggler::Status::Hovered { .. });
        let bg = if is_toggled {
            if is_hovered {
                p.accent_hover
            } else {
                active_color
            }
        } else {
            p.toggle_off_bg
        };
        toggler::Style {
            background: Background::Color(bg),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(if is_toggled {
                Color::WHITE
            } else {
                p.toggle_off_knob
            }),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(p.text_primary),
            border_radius: Some(999.0.into()),
            padding_ratio: 0.14,
        }
    }
}

pub fn scrollable_style(
    p: PaletteTokens,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_, status| {
        let scroller_color = match status {
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
                p.border_strong
            }
            _ => p.border_default,
        };
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(scroller_color),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(p.bg_overlay),
                border: Border {
                    color: p.border_default,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow::default(),
                icon: p.text_secondary,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_palette_matrix_dark_light_accents_and_lite() {
        for is_dark in [true, false] {
            for accent in AccentId::ALL {
                let q = PaletteTokens::build(is_dark, accent, false);
                let l = PaletteTokens::build(is_dark, accent, true);
                assert_eq!(q.accent_id, accent);
                assert_eq!(l.card_shadow().blur_radius, 0.0);
                assert_eq!(l.popover_shadow().blur_radius, 0.0);
                assert!((l.bg_glass_top.a - 1.0).abs() < f32::EPSILON);
                assert!((l.bg_rail_top.a - 1.0).abs() < f32::EPSILON);
                assert!((l.bg_recessed.a - 1.0).abs() < f32::EPSILON);
                assert!(q.card_shadow().blur_radius > 0.0);

                for p in [q, l] {
                    let card_bg = preblend_opaque(p.bg_glass_top, p.bg_window);
                    let rec_bg = preblend_opaque(p.bg_recessed, card_bg);
                    assert!(
                        contrast_ratio(p.text_primary, card_bg) >= 7.0,
                        "text_primary contrast failed for dark={is_dark} accent={accent:?}"
                    );
                    assert!(
                        contrast_ratio(p.text_secondary, card_bg) >= 5.0,
                        "text_secondary contrast failed for dark={is_dark} accent={accent:?}"
                    );
                    assert!(
                        contrast_ratio(p.text_muted, card_bg) >= 4.5,
                        "text_muted on card failed for dark={is_dark} accent={accent:?} ({:.2})",
                        contrast_ratio(p.text_muted, card_bg)
                    );
                    assert!(
                        contrast_ratio(p.text_muted, rec_bg) >= 4.5,
                        "text_muted on recessed failed for dark={is_dark} accent={accent:?} ({:.2})",
                        contrast_ratio(p.text_muted, rec_bg)
                    );
                    assert!(
                        contrast_ratio(p.text_on_accent, p.accent) >= 4.5,
                        "text_on_accent on accent failed for dark={is_dark} accent={accent:?} ({:.2})",
                        contrast_ratio(p.text_on_accent, p.accent)
                    );
                    assert!(
                        contrast_ratio(p.text_on_accent, p.accent_hover) >= 4.5,
                        "text_on_accent on accent_hover failed for dark={is_dark} accent={accent:?} ({:.2})",
                        contrast_ratio(p.text_on_accent, p.accent_hover)
                    );
                }

                let bytes = generate_liquid_glass_backdrop_bytes(is_dark, accent);
                assert_eq!(bytes.len(), (BACKDROP_W * BACKDROP_H * 4) as usize);
                assert_eq!(bytes[3], 255);
                assert_eq!(bytes[bytes.len() - 1], 255);
            }
        }
    }
}
