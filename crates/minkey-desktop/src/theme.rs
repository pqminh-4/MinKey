use iced::gradient::Linear;
use iced::widget::{
    button, container, image as iced_image, pick_list, scrollable, text_editor, text_input, toggler,
};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};
use minstudio_ui::{AppId, BackdropStatus, GlassSettings, MoodId, StudioTheme, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentId {
    Indigo,
    Sapphire,
    Violet,
    Emerald,
    Amber,
    Rose,
}

impl AccentId {
    pub fn from_str_name(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "sapphire" | "borealis" => Self::Sapphire,
            "violet" | "nebula" => Self::Violet,
            "emerald" => Self::Emerald,
            "amber" | "gold" => Self::Amber,
            "rose" | "solar_rose" => Self::Rose,
            _ => Self::Indigo,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Indigo => "indigo",
            Self::Sapphire => "sapphire",
            Self::Violet => "violet",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
            Self::Rose => "rose",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Indigo => "Royal Iris",
            Self::Sapphire => "Borealis",
            Self::Violet => "Nebula",
            Self::Emerald => "Emerald",
            Self::Amber => "Gold",
            Self::Rose => "Solar Rose",
        }
    }

    /// Maps MinKey accent swatch to MinDesign v3.1 Signature (`None` = Royal Iris) or Shared Mood.
    pub const fn to_mood(self) -> Option<MoodId> {
        match self {
            Self::Indigo => None, // Default MinKey Signature: Royal Iris (#6366F1 -> #22D3EE -> #818CF8)
            Self::Sapphire => Some(MoodId::BorealisCyan),
            Self::Violet => Some(MoodId::NebulaViolet),
            Self::Emerald => Some(MoodId::EmeraldPrism),
            Self::Amber => Some(MoodId::ObsidianGold),
            Self::Rose => Some(MoodId::SolarRose),
        }
    }

    /// Maps to native Caret HUD accent identifier (`minkey-platform-win`).
    pub const fn hud_accent_name(self) -> &'static str {
        match self {
            Self::Indigo | Self::Violet => "indigo",
            Self::Sapphire => "sapphire",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
            Self::Rose => "rose",
        }
    }

    pub const ALL: [AccentId; 6] = [
        Self::Indigo,
        Self::Sapphire,
        Self::Violet,
        Self::Emerald,
        Self::Amber,
        Self::Rose,
    ];
}

/// Complete optical token sheet for MinDesign v3.1 (VisionOS Floating Dock & See-Through Frosted Glass).
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokens {
    pub is_dark: bool,
    pub is_lite: bool,
    pub is_translucent: bool,
    pub backdrop_active: bool,
    pub theme_mode: ThemeMode,
    pub backdrop_status: BackdropStatus,
    pub glass: GlassSettings,
    pub accent_id: AccentId,

    // Luminous Misty Frosted Glass Surface Hierarchy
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

    // Specular Cut-Glass Rim Borders (Top-Lit Fresnel)
    pub border_glass: Color,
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

    // Primary Accent tones
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_deep: Color,
    pub accent_light: Color,
    pub accent_glow: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_text: Color,

    // Signature Concept A backlit feature tints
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

/// Picks crisp white or deep obsidian ink for highest WCAG AA/AAA readability on solid accents (`BUG-18`).
pub fn best_contrast_ink(bg: Color) -> Color {
    let dark_ink = rgb8(11, 18, 32);
    if contrast_ratio(Color::WHITE, bg) >= contrast_ratio(dark_ink, bg) {
        Color::WHITE
    } else {
        dark_ink
    }
}

impl PaletteTokens {
    pub fn to_studio_theme(self) -> StudioTheme {
        let mut t = StudioTheme::with_glass(
            AppId::MinKey,
            self.theme_mode,
            self.accent_id.to_mood(),
            self.backdrop_status,
            self.glass,
        );
        if self.is_lite {
            t.is_lite = true;
            t.is_translucent = false;
            t.backdrop_active = false;
        }
        t
    }

    pub fn build(is_dark: bool, accent_id: AccentId, is_lite: bool) -> Self {
        let mode = if is_lite {
            ThemeMode::OpticalLite
        } else if is_dark {
            ThemeMode::ObsidianAurora
        } else {
            ThemeMode::LuminousPearl
        };
        Self::build_v3(
            mode,
            accent_id,
            is_lite,
            BackdropStatus::Disabled,
            GlassSettings::balanced(),
        )
    }

    pub fn build_v3(
        mode: ThemeMode,
        accent_id: AccentId,
        force_lite: bool,
        backdrop_status: BackdropStatus,
        glass: GlassSettings,
    ) -> Self {
        let is_lite = force_lite || mode.is_lite();
        let is_dark = mode.is_dark();
        let is_translucent = !is_lite && mode.is_translucent();
        let effective_backdrop = if is_lite {
            if mode.is_translucent() {
                BackdropStatus::OpaqueFallback
            } else {
                BackdropStatus::Disabled
            }
        } else {
            backdrop_status
        };
        let backdrop_active = is_translucent && effective_backdrop.is_translucent_active();

        let (
            accent,
            accent_hover,
            accent_deep,
            accent_light,
            accent_glow,
            accent_text,
            accent_soft,
            accent_border,
        ) = match (is_dark, accent_id) {
            (true, AccentId::Sapphire) => (
                rgb8(64, 184, 246),
                rgb8(42, 158, 232),
                rgb8(26, 108, 192),
                rgb8(152, 226, 255),
                rgb8(76, 212, 252),
                rgb8(156, 224, 255),
                rgba8(84, 198, 250, 0.24),
                rgba8(158, 226, 255, 0.48),
            ),
            (false, AccentId::Sapphire) => (
                rgb8(14, 104, 212),
                rgb8(12, 86, 186),
                rgb8(12, 68, 156),
                rgb8(44, 134, 236),
                rgb8(56, 174, 248),
                rgb8(12, 82, 184),
                rgba8(37, 134, 246, 0.14),
                rgba8(37, 134, 246, 0.36),
            ),
            (true, AccentId::Indigo) => (
                rgb8(136, 142, 255),
                rgb8(116, 122, 246),
                rgb8(76, 70, 214),
                rgb8(182, 192, 255),
                rgb8(34, 211, 238), // Royal Iris secondary cyan glow (#22D3EE)
                rgb8(192, 202, 255),
                rgba8(124, 128, 254, 0.24),
                rgba8(176, 188, 255, 0.48),
            ),
            (false, AccentId::Indigo) => (
                rgb8(79, 70, 229),
                rgb8(67, 56, 202),
                rgb8(55, 48, 163),
                rgb8(99, 92, 240),
                rgb8(99, 102, 241),
                rgb8(67, 56, 202),
                rgba8(79, 70, 229, 0.13),
                rgba8(79, 70, 229, 0.34),
            ),
            (true, AccentId::Violet) => (
                rgb8(168, 124, 255),
                rgb8(148, 98, 246),
                rgb8(109, 40, 217),
                rgb8(206, 180, 255),
                rgb8(192, 132, 252),
                rgb8(216, 194, 255),
                rgba8(168, 85, 247, 0.24),
                rgba8(204, 176, 255, 0.48),
            ),
            (false, AccentId::Violet) => (
                rgb8(116, 46, 214),
                rgb8(98, 34, 188),
                rgb8(82, 24, 160),
                rgb8(142, 74, 236),
                rgb8(168, 85, 247),
                rgb8(94, 34, 182),
                rgba8(124, 58, 237, 0.13),
                rgba8(124, 58, 237, 0.34),
            ),
            (true, AccentId::Emerald) => (
                rgb8(42, 214, 160),
                rgb8(26, 192, 140),
                rgb8(8, 128, 96),
                rgb8(126, 240, 198),
                rgb8(62, 228, 176),
                rgb8(128, 242, 200),
                rgba8(32, 204, 152, 0.22),
                rgba8(124, 238, 196, 0.46),
            ),
            (false, AccentId::Emerald) => (
                rgb8(4, 120, 87),
                rgb8(4, 98, 72),
                rgb8(6, 78, 59),
                rgb8(16, 148, 108),
                rgb8(16, 185, 129),
                rgb8(4, 108, 78),
                rgba8(5, 150, 105, 0.13),
                rgba8(5, 150, 105, 0.34),
            ),
            (true, AccentId::Amber) => (
                rgb8(248, 168, 28),
                rgb8(232, 146, 18),
                rgb8(168, 82, 14),
                rgb8(254, 218, 114),
                rgb8(252, 196, 48),
                rgb8(254, 220, 124),
                rgba8(248, 168, 28, 0.22),
                rgba8(253, 214, 92, 0.46),
            ),
            (false, AccentId::Amber) => (
                rgb8(168, 76, 4),
                rgb8(142, 62, 4),
                rgb8(120, 53, 15),
                rgb8(194, 96, 10),
                rgb8(245, 158, 11),
                rgb8(154, 68, 6),
                rgba8(217, 119, 6, 0.13),
                rgba8(217, 119, 6, 0.34),
            ),
            (true, AccentId::Rose) => (
                rgb8(252, 98, 128),
                rgb8(242, 76, 108),
                rgb8(164, 22, 60),
                rgb8(254, 164, 182),
                rgb8(252, 122, 144),
                rgb8(254, 182, 196),
                rgba8(246, 76, 108, 0.22),
                rgba8(252, 134, 156, 0.46),
            ),
            (false, AccentId::Rose) => (
                rgb8(204, 22, 64),
                rgb8(178, 16, 56),
                rgb8(148, 14, 50),
                rgb8(226, 46, 86),
                rgb8(244, 63, 94),
                rgb8(180, 18, 58),
                rgba8(225, 29, 72, 0.12),
                rgba8(225, 29, 72, 0.32),
            ),
        };

        let text_on_accent = best_contrast_ink(accent);

        let lite_window_bg = match (is_dark, accent_id) {
            (true, AccentId::Sapphire) => rgb8(28, 48, 76),
            (true, AccentId::Indigo) => rgb8(32, 40, 74),
            (true, AccentId::Violet) => rgb8(36, 36, 72),
            (true, AccentId::Emerald) => rgb8(24, 52, 66),
            (true, AccentId::Amber) => rgb8(40, 38, 60),
            (true, AccentId::Rose) => rgb8(42, 34, 62),
            (false, AccentId::Sapphire) => rgb8(219, 234, 250),
            (false, AccentId::Indigo) => rgb8(224, 230, 251),
            (false, AccentId::Violet) => rgb8(232, 226, 252),
            (false, AccentId::Emerald) => rgb8(218, 242, 238),
            (false, AccentId::Amber) => rgb8(244, 237, 228),
            (false, AccentId::Rose) => rgb8(244, 232, 242),
        };

        let frost = glass.backdrop_frost.clamp(0.0, 1.0);
        let glass_scale = if backdrop_active {
            0.62 + 0.40 * frost
        } else {
            1.0
        };

        let mut tokens = if is_dark {
            // MinDesign v3.1 — VisionOS Dark Frosted / Obsidian Aurora (Royal Iris & Moods)
            Self {
                is_dark: true,
                is_lite,
                is_translucent,
                backdrop_active,
                theme_mode: mode,
                backdrop_status: effective_backdrop,
                glass,
                accent_id,
                bg_window: if is_lite { rgb8(10, 15, 28) } else { rgb8(4, 7, 17) },
                bg_topbar: rgba8(15, 23, 46, 0.46),
                bg_rail_top: rgba8(255, 255, 255, 0.14),
                bg_rail_bottom: rgba8(12, 19, 38, 0.52),
                bg_glass_top: rgba8(255, 255, 255, (0.16 * glass_scale).clamp(0.09, 0.22)),
                bg_glass_bottom: rgba8(11, 18, 36, (0.52 * glass_scale).clamp(0.28, 0.62)),
                bg_glass_hover_top: rgba8(255, 255, 255, (0.23 * glass_scale).clamp(0.14, 0.28)),
                bg_glass_hover_bottom: rgba8(15, 24, 48, (0.58 * glass_scale).clamp(0.36, 0.68)),
                bg_bento_hover: rgba8(32, 48, 88, (0.48 * glass_scale).clamp(0.32, 0.58)),
                bg_recessed: rgba8(5, 9, 20, (0.54 * glass_scale).clamp(0.34, 0.62)),
                bg_pill_track: rgba8(8, 13, 28, (0.48 * glass_scale).clamp(0.32, 0.58)),
                bg_pill_active_top: rgba8(255, 255, 255, 0.24),
                bg_pill_active_bottom: rgba8(20, 32, 62, 0.56),
                bg_elevated: rgba8(22, 34, 66, 0.72),
                bg_overlay: rgb8(10, 16, 34),
                border_glass: rgba8(255, 255, 255, if is_translucent { 0.24 } else { 0.20 }),
                border_glass_bright: rgba8(255, 255, 255, if is_translucent { 0.52 } else { 0.44 }),
                border_subtle: rgba8(255, 255, 255, 0.14),
                border_default: rgba8(255, 255, 255, 0.22),
                border_strong: rgba8(255, 255, 255, 0.34),
                dwm_border_rgb: (99, 102, 241),
                text_primary: rgb8(248, 250, 255),
                text_secondary: rgb8(196, 209, 230),
                text_muted: rgb8(146, 163, 191),
                text_on_accent,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_glow,
                accent_soft,
                accent_border,
                accent_text,
                feat_cyan: rgb8(68, 204, 250),
                feat_violet: rgb8(130, 122, 255),
                feat_emerald: rgb8(56, 222, 154),
                feat_amber: rgb8(245, 168, 42),
                ok: rgb8(64, 228, 162),
                ok_bg: rgba8(28, 204, 144, 0.20),
                ok_border: rgba8(88, 236, 180, 0.42),
                warn: rgb8(252, 202, 68),
                warn_bg: rgba8(245, 168, 20, 0.20),
                warn_border: rgba8(252, 202, 68, 0.42),
                err: rgb8(254, 142, 160),
                err_bg: rgba8(244, 63, 94, 0.20),
                err_border: rgba8(254, 142, 160, 0.44),
                toggle_off_bg: rgba8(204, 224, 244, 0.24),
                toggle_off_knob: rgb8(232, 242, 252),
            }
        } else {
            // MinDesign v3.1 — VisionOS Light Frosted Mist / Luminous Pearl
            Self {
                is_dark: false,
                is_lite,
                is_translucent,
                backdrop_active,
                theme_mode: mode,
                backdrop_status: effective_backdrop,
                glass,
                accent_id,
                bg_window: if is_lite { lite_window_bg } else { rgb8(226, 238, 252) },
                bg_topbar: rgba8(255, 255, 255, 0.42),
                bg_rail_top: rgba8(255, 255, 255, 0.72),
                bg_rail_bottom: rgba8(238, 246, 255, 0.56),
                bg_glass_top: rgba8(255, 255, 255, (0.80 * glass_scale).clamp(0.56, 0.88)),
                bg_glass_bottom: rgba8(240, 247, 255, (0.58 * glass_scale).clamp(0.40, 0.70)),
                bg_glass_hover_top: rgba8(255, 255, 255, (0.90 * glass_scale).clamp(0.68, 0.94)),
                bg_glass_hover_bottom: rgba8(246, 250, 255, (0.74 * glass_scale).clamp(0.52, 0.82)),
                bg_bento_hover: rgba8(255, 255, 255, (0.86 * glass_scale).clamp(0.66, 0.92)),
                bg_recessed: rgba8(210, 226, 246, (0.46 * glass_scale).clamp(0.32, 0.58)),
                bg_pill_track: rgba8(206, 222, 244, (0.44 * glass_scale).clamp(0.32, 0.56)),
                bg_pill_active_top: rgba8(255, 255, 255, 0.96),
                bg_pill_active_bottom: rgba8(240, 248, 255, 0.84),
                bg_elevated: rgba8(255, 255, 255, 0.86),
                bg_overlay: rgb8(246, 250, 255),
                border_glass: rgba8(255, 255, 255, 0.90),
                border_glass_bright: Color::WHITE,
                border_subtle: rgba8(148, 176, 214, 0.34),
                border_default: rgba8(136, 164, 204, 0.46),
                border_strong: rgba8(96, 128, 176, 0.62),
                dwm_border_rgb: (196, 214, 236),
                text_primary: rgb8(15, 23, 42),
                text_secondary: rgb8(46, 62, 86),
                text_muted: rgb8(70, 88, 114),
                text_on_accent,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_glow,
                accent_soft,
                accent_border,
                accent_text,
                feat_cyan: rgb8(14, 140, 214),
                feat_violet: rgb8(92, 82, 228),
                feat_emerald: rgb8(10, 152, 104),
                feat_amber: rgb8(194, 96, 8),
                ok: rgb8(4, 120, 84),
                ok_bg: rgba8(16, 185, 129, 0.14),
                ok_border: rgba8(16, 185, 129, 0.34),
                warn: rgb8(164, 72, 6),
                warn_bg: rgba8(245, 158, 11, 0.14),
                warn_border: rgba8(217, 119, 6, 0.34),
                err: rgb8(186, 18, 58),
                err_bg: rgba8(244, 63, 94, 0.12),
                err_border: rgba8(225, 29, 72, 0.36),
                toggle_off_bg: rgba8(148, 168, 198, 0.42),
                toggle_off_knob: Color::WHITE,
            }
        };

        // In Lite (`tiny-skia` CPU) mode, pre-composite translucent card/rail/row fills over
        // `bg_window` into 100% opaque RGB colors so `tiny-skia` uses its fast SIMD overwrite
        // path instead of reading & alpha-blending destination pixels on every card and row.
        if is_lite {
            let bg = tokens.bg_window;
            tokens.bg_topbar = preblend_opaque(tokens.bg_topbar, bg);
            tokens.bg_rail_top = preblend_opaque(tokens.bg_rail_top, bg);
            tokens.bg_rail_bottom = preblend_opaque(tokens.bg_rail_bottom, bg);
            tokens.bg_glass_top = preblend_opaque(tokens.bg_glass_top, bg);
            tokens.bg_glass_bottom = preblend_opaque(tokens.bg_glass_bottom, bg);
            tokens.bg_glass_hover_top = preblend_opaque(tokens.bg_glass_hover_top, bg);
            tokens.bg_glass_hover_bottom = preblend_opaque(tokens.bg_glass_hover_bottom, bg);
            tokens.bg_bento_hover = preblend_opaque(tokens.bg_bento_hover, bg);
            let card_mid = preblend_opaque(tokens.bg_glass_top, bg);
            tokens.bg_recessed = preblend_opaque(tokens.bg_recessed, card_mid);
            tokens.bg_pill_track = preblend_opaque(tokens.bg_pill_track, card_mid);
            tokens.bg_pill_active_top = preblend_opaque(tokens.bg_pill_active_top, card_mid);
            tokens.bg_pill_active_bottom = preblend_opaque(tokens.bg_pill_active_bottom, card_mid);
            tokens.bg_elevated = preblend_opaque(tokens.bg_elevated, bg);
            tokens.accent_soft = preblend_opaque(tokens.accent_soft, card_mid);
            tokens.ok_bg = preblend_opaque(tokens.ok_bg, card_mid);
            tokens.warn_bg = preblend_opaque(tokens.warn_bg, card_mid);
            tokens.err_bg = preblend_opaque(tokens.err_bg, card_mid);
            tokens.toggle_off_bg = preblend_opaque(tokens.toggle_off_bg, card_mid);
        }

        tokens
    }

    pub fn iced_theme_ai_bar(self) -> Theme {
        Theme::custom(
            if self.is_dark {
                "MinKey AI Bar Dark".to_string()
            } else {
                "MinKey AI Bar Light".to_string()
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
                color: rgba8(6, 14, 28, 0.28),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            }
        } else {
            Shadow {
                color: rgba8(24, 52, 104, 0.085),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            }
        }
    }

    pub fn popover_shadow(self) -> Shadow {
        if self.is_lite {
            Shadow::default()
        } else if self.is_dark {
            Shadow {
                color: rgba8(2, 8, 20, 0.56),
                offset: Vector::new(0.0, 14.0),
                blur_radius: 34.0,
            }
        } else {
            Shadow {
                color: rgba8(15, 30, 68, 0.18),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 28.0,
            }
        }
    }

    /// Lightweight Liquid Glass backdrop background for `tiny-skia` CPU mode.
    /// Uses opaque `bg_window` (already cleared in one `BlendMode::Source` pass by `tiny-skia`).
    pub fn window_backdrop_solid(self) -> Background {
        Background::Color(self.bg_window)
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
   Cached Misty Atmospheric Backdrop Generator (200 x 125 RGBA)
   Faithfully reproduces Concept A's luminous twilight cobalt + misty teal sheen
   ============================================================================ */

pub const BACKDROP_W: u32 = 200;
pub const BACKDROP_H: u32 = 125;

type BackdropOrb = (f32, f32, f32, f32, f32, f32, f32);

pub fn generate_liquid_glass_backdrop_bytes(is_dark: bool, accent: AccentId) -> Vec<u8> {
    let w = BACKDROP_W as usize;
    let h = BACKDROP_H as usize;
    let mut pixels = vec![0u8; w * h * 4];

    // Brighter, mistier twilight slate-cobalt + luminous silvery-teal diagonal wash (matches Concept A!)
    let (base_top, base_bot, orbs): ([f32; 3], [f32; 3], [BackdropOrb; 5]) =
        match (is_dark, accent) {
            (true, AccentId::Sapphire) => (
                [30.0, 48.0, 74.0],
                [26.0, 42.0, 68.0],
                [
                    (0.84, 0.18, 0.72, 74.0, 134.0, 166.0, 0.58), // luminous misty teal top-right wash
                    (0.18, 0.30, 0.62, 52.0, 108.0, 178.0, 0.46), // glowing cobalt behind rail & VI orb
                    (0.24, 0.86, 0.64, 86.0, 124.0, 166.0, 0.44), // soft silvery-slate mist bottom-left
                    (0.76, 0.78, 0.60, 64.0, 114.0, 156.0, 0.38), // misty twilight cyan bottom-right
                    (0.52, 0.48, 0.46, 36.0, 56.0, 90.0, 0.30),   // subtle deep center contrast pool
                ],
            ),
            (true, AccentId::Indigo) => (
                [32.0, 38.0, 72.0],
                [26.0, 32.0, 64.0],
                [
                    (0.84, 0.18, 0.72, 86.0, 124.0, 186.0, 0.54),
                    (0.18, 0.30, 0.62, 98.0, 96.0, 204.0, 0.46),
                    (0.24, 0.86, 0.64, 112.0, 98.0, 178.0, 0.42),
                    (0.76, 0.78, 0.60, 76.0, 108.0, 168.0, 0.36),
                    (0.52, 0.48, 0.46, 36.0, 44.0, 84.0, 0.28),
                ],
            ),
            (true, AccentId::Violet) => (
                [38.0, 34.0, 72.0],
                [30.0, 28.0, 62.0],
                [
                    (0.84, 0.18, 0.72, 118.0, 104.0, 198.0, 0.54),
                    (0.18, 0.30, 0.62, 134.0, 84.0, 212.0, 0.46),
                    (0.24, 0.86, 0.64, 122.0, 92.0, 184.0, 0.40),
                    (0.76, 0.78, 0.60, 84.0, 114.0, 182.0, 0.36),
                    (0.52, 0.48, 0.46, 40.0, 38.0, 82.0, 0.28),
                ],
            ),
            (true, AccentId::Emerald) => (
                [24.0, 50.0, 64.0],
                [20.0, 42.0, 56.0],
                [
                    (0.84, 0.18, 0.72, 66.0, 152.0, 158.0, 0.54),
                    (0.18, 0.30, 0.62, 42.0, 146.0, 128.0, 0.46),
                    (0.24, 0.86, 0.64, 72.0, 132.0, 142.0, 0.42),
                    (0.76, 0.78, 0.60, 56.0, 134.0, 124.0, 0.36),
                    (0.52, 0.48, 0.46, 26.0, 58.0, 72.0, 0.28),
                ],
            ),
            (true, AccentId::Amber) => (
                [44.0, 40.0, 58.0],
                [34.0, 34.0, 52.0],
                [
                    (0.84, 0.18, 0.72, 104.0, 124.0, 158.0, 0.50),
                    (0.18, 0.30, 0.62, 164.0, 114.0, 68.0, 0.38),
                    (0.24, 0.86, 0.64, 134.0, 104.0, 94.0, 0.38),
                    (0.76, 0.78, 0.60, 96.0, 106.0, 142.0, 0.34),
                    (0.52, 0.48, 0.46, 46.0, 44.0, 66.0, 0.26),
                ],
            ),
            (true, AccentId::Rose) => (
                [46.0, 34.0, 62.0],
                [36.0, 30.0, 56.0],
                [
                    (0.84, 0.18, 0.72, 102.0, 122.0, 174.0, 0.50),
                    (0.18, 0.30, 0.62, 166.0, 78.0, 122.0, 0.40),
                    (0.24, 0.86, 0.64, 134.0, 92.0, 148.0, 0.38),
                    (0.76, 0.78, 0.60, 96.0, 102.0, 154.0, 0.34),
                    (0.52, 0.48, 0.46, 48.0, 38.0, 70.0, 0.26),
                ],
            ),
            // Light Frosted Glacial Glass backdrops
            (false, AccentId::Sapphire) => (
                [218.0, 234.0, 250.0],
                [230.0, 240.0, 252.0],
                [
                    (0.84, 0.18, 0.72, 148.0, 220.0, 244.0, 0.48),
                    (0.18, 0.26, 0.64, 140.0, 198.0, 254.0, 0.44),
                    (0.22, 0.86, 0.60, 184.0, 204.0, 252.0, 0.38),
                    (0.78, 0.80, 0.60, 248.0, 252.0, 255.0, 0.54),
                    (0.50, 0.50, 0.45, 224.0, 236.0, 250.0, 0.25),
                ],
            ),
            (false, AccentId::Indigo) => (
                [226.0, 230.0, 252.0],
                [236.0, 238.0, 252.0],
                [
                    (0.84, 0.18, 0.72, 162.0, 212.0, 250.0, 0.44),
                    (0.18, 0.26, 0.64, 174.0, 178.0, 254.0, 0.44),
                    (0.22, 0.86, 0.60, 202.0, 186.0, 254.0, 0.36),
                    (0.78, 0.80, 0.60, 248.0, 250.0, 255.0, 0.52),
                    (0.50, 0.50, 0.45, 228.0, 234.0, 252.0, 0.24),
                ],
            ),
            (false, AccentId::Violet) => (
                [234.0, 226.0, 252.0],
                [242.0, 236.0, 254.0],
                [
                    (0.84, 0.18, 0.72, 184.0, 198.0, 252.0, 0.44),
                    (0.18, 0.26, 0.64, 196.0, 168.0, 254.0, 0.44),
                    (0.22, 0.86, 0.60, 212.0, 184.0, 254.0, 0.36),
                    (0.78, 0.80, 0.60, 250.0, 248.0, 255.0, 0.52),
                    (0.50, 0.50, 0.45, 234.0, 230.0, 252.0, 0.24),
                ],
            ),
            (false, AccentId::Emerald) => (
                [218.0, 244.0, 240.0],
                [230.0, 246.0, 244.0],
                [
                    (0.84, 0.18, 0.72, 152.0, 224.0, 240.0, 0.46),
                    (0.18, 0.26, 0.64, 138.0, 228.0, 198.0, 0.42),
                    (0.22, 0.86, 0.60, 172.0, 232.0, 222.0, 0.36),
                    (0.78, 0.80, 0.60, 248.0, 254.0, 252.0, 0.54),
                    (0.50, 0.50, 0.45, 224.0, 242.0, 240.0, 0.24),
                ],
            ),
            (false, AccentId::Amber) => (
                [246.0, 238.0, 228.0],
                [248.0, 242.0, 236.0],
                [
                    (0.84, 0.18, 0.72, 188.0, 218.0, 246.0, 0.40),
                    (0.18, 0.26, 0.64, 252.0, 210.0, 154.0, 0.42),
                    (0.22, 0.86, 0.60, 248.0, 214.0, 184.0, 0.36),
                    (0.78, 0.80, 0.60, 255.0, 252.0, 248.0, 0.54),
                    (0.50, 0.50, 0.45, 244.0, 238.0, 232.0, 0.24),
                ],
            ),
            (false, AccentId::Rose) => (
                [246.0, 232.0, 240.0],
                [246.0, 238.0, 246.0],
                [
                    (0.84, 0.18, 0.72, 180.0, 212.0, 250.0, 0.42),
                    (0.18, 0.26, 0.64, 252.0, 182.0, 208.0, 0.42),
                    (0.22, 0.86, 0.60, 224.0, 194.0, 248.0, 0.36),
                    (0.78, 0.80, 0.60, 255.0, 250.0, 254.0, 0.54),
                    (0.50, 0.50, 0.45, 244.0, 236.0, 244.0, 0.24),
                ],
            ),
        };

    const BAYER: [[f32; 2]; 2] = [[-0.375, 0.125], [0.375, -0.125]];

    for y in 0..h {
        let ny = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let nx = x as f32 / (w - 1) as f32;
            let mut r = base_top[0] + (base_bot[0] - base_top[0]) * ny;
            let mut g = base_top[1] + (base_bot[1] - base_top[1]) * ny;
            let mut b = base_top[2] + (base_bot[2] - base_top[2]) * ny;

            for &(cx, cy, rad, cr, cg, cb, strength) in &orbs {
                let dx = (nx - cx) * 1.12;
                let dy = ny - cy;
                let dist = (dx * dx + dy * dy).sqrt() / rad;
                if dist < 1.0 {
                    let w_orb = ((1.0 + (std::f32::consts::PI * dist).cos()) * 0.5).powf(1.35)
                        * strength;
                    r += (cr - r) * w_orb;
                    g += (cg - g) * w_orb;
                    b += (cb - b) * w_orb;
                }
            }

            let d = BAYER[y & 1][x & 1];
            let idx = (y * w + x) * 4;
            pixels[idx] = (r + d).clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (g + d).clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (b + d).clamp(0.0, 255.0) as u8;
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
   Reusable Liquid Glass Widget Style Constructors
   ============================================================================ */

pub fn glass_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bottom),
    ))
}

/// Uses a GPU linear gradient in Quality mode and a fast SIMD single-color frosted blend
/// in Lite (`tiny-skia`) mode to eliminate per-pixel CPU gradient math on every card/button.
pub fn glass_fill(p: PaletteTokens, top: Color, bottom: Color) -> Background {
    if p.is_lite {
        let t = 0.42;
        Background::Color(Color {
            r: top.r + (bottom.r - top.r) * t,
            g: top.g + (bottom.g - top.g) * t,
            b: top.b + (bottom.b - top.b) * t,
            a: top.a + (bottom.a - top.a) * t,
        })
    } else {
        glass_gradient(top, bottom)
    }
}

/// Translucent Frosted Glass card container (bright top sheen -> airy mist glass),
/// adapting its specular rim cleanly when live DWM Acrylic / ClearGlass backdrop is active.
pub fn bento_container_style(p: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_fill(p, p.bg_glass_top, p.bg_glass_bottom)),
        text_color: Some(p.text_primary),
        border: Border {
            color: if p.is_translucent && p.backdrop_active {
                p.border_glass_bright
            } else {
                p.border_glass
            },
            width: 1.0,
            radius: 18.0.into(),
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
            color: p.border_glass,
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
        let bg = match status {
            button::Status::Hovered => glass_fill(p, p.accent_light, p.accent),
            button::Status::Pressed => {
                if p.is_dark {
                    Background::Color(p.accent_hover)
                } else {
                    Background::Color(p.accent_deep)
                }
            }
            button::Status::Disabled => Background::Color(p.bg_elevated),
            button::Status::Active => glass_fill(p, p.accent, p.accent_hover),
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
                color: if matches!(status, button::Status::Disabled) {
                    Color::TRANSPARENT
                } else {
                    rgba8(255, 255, 255, if p.is_dark { 0.26 } else { 0.32 })
                },
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow::default(),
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
            button::Status::Hovered => (
                glass_fill(p, p.bg_glass_hover_top, p.bg_glass_hover_bottom),
                p.border_glass_bright,
            ),
            button::Status::Pressed => (Background::Color(p.bg_recessed), p.border_strong),
            button::Status::Disabled => (Background::Color(p.bg_recessed), p.border_subtle),
            button::Status::Active => (
                glass_fill(p, p.bg_glass_top, p.bg_glass_bottom),
                p.border_glass,
            ),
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
            button::Status::Hovered => Some(glass_fill(
                p,
                p.bg_glass_hover_top,
                p.bg_glass_hover_bottom,
            )),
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
                color: if matches!(status, button::Status::Hovered) {
                    p.border_subtle
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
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
        // Keep tinted danger fill on hover/pressed so `icon(..., p.err)` stays crisp & never vanishes (`BUG-18`).
        let (bg, border_c) = match status {
            button::Status::Hovered => (
                if p.is_dark {
                    rgba8(244, 63, 94, 0.34)
                } else {
                    rgba8(225, 29, 72, 0.22)
                },
                p.err,
            ),
            button::Status::Pressed => (
                if p.is_dark {
                    rgba8(244, 63, 94, 0.44)
                } else {
                    rgba8(225, 29, 72, 0.30)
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
        // Tinted crimson hover keeps `icon(Close, ..., p.text_secondary)` legible in both Dark & Light (`BUG-18`).
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(if p.is_dark {
                rgba8(244, 63, 94, 0.36)
            } else {
                rgba8(225, 29, 72, 0.18)
            })),
            text_color: p.err,
            border: Border {
                color: p.err_border,
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        },
        _ => button::Style {
            background: None,
            text_color: p.text_secondary,
            border: Border {
                radius: 8.0.into(),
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
            text_editor::Status::Focused { .. } => p.accent_light,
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
            text_input::Status::Focused { .. } => p.accent_light,
            text_input::Status::Hovered => p.border_glass_bright,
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

/// 100% Borderless crystal-clear inline typing input floating directly on the Liquid Glass Sandbox card!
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
            pick_list::Status::Opened { .. } => p.accent_light,
            pick_list::Status::Hovered => p.border_glass_bright,
            pick_list::Status::Active => p.border_glass,
        };
        pick_list::Style {
            text_color: p.text_primary,
            placeholder_color: p.text_muted,
            handle_color: p.text_secondary,
            background: Background::Color(p.bg_recessed),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 999.0.into(),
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
            radius: 12.0.into(),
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

/// Concept A luminous pill switch (Cyan / Violet / Emerald / Slate) with glowing rim sheen.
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
                Color {
                    r: (active_color.r * 1.08).min(1.0),
                    g: (active_color.g * 1.08).min(1.0),
                    b: (active_color.b * 1.08).min(1.0),
                    a: 1.0,
                }
            } else {
                active_color
            }
        } else {
            p.toggle_off_bg
        };
        toggler::Style {
            background: Background::Color(bg),
            background_border_width: 1.0,
            background_border_color: if is_toggled {
                rgba8(255, 255, 255, if p.is_dark { 0.34 } else { 0.28 })
            } else {
                p.border_glass
            },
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
                    color: p.border_glass,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow::default(),
                icon: p.text_secondary,
            },
        }
    }
}

/* ============================================================================
   MinDesign v3.2 Option 2 — Ultra-Minimal Focus Styles
   ============================================================================ */

fn mix_rgb(a: Color, b: Color, t: f32, alpha: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
        alpha,
    )
}

/// Computes the guaranteed WCAG-compliant foreground ink color for the focal V/E toggle pill.
pub fn focus_toggle_ink(p: PaletteTokens, vi: bool) -> Color {
    if !vi {
        return p.text_primary;
    }
    if p.is_lite {
        return p.text_on_accent;
    }
    if p.is_dark {
        Color::WHITE
    } else {
        p.text_on_accent
    }
}

/// Option 2 oversized tactile V/E centerpiece toggle capsule with luminous Royal Iris / Shared Mood
/// gradient rim & aura glow in GPU mode, degrading to a crisp zero-shadow solid pill in `tiny-skia` Lite.
pub fn focus_toggle_capsule_style(
    p: PaletteTokens,
    t: StudioTheme,
    vi: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let text_color = focus_toggle_ink(p, vi);

        if p.is_lite {
            let (bg, border_c) = if vi {
                let c = if pressed {
                    if p.is_dark {
                        p.accent_hover
                    } else {
                        p.accent_deep
                    }
                } else if hovered {
                    p.accent_light
                } else {
                    p.accent
                };
                (Background::Color(c), rgba8(255, 255, 255, 0.65))
            } else {
                let c = if pressed {
                    p.bg_recessed
                } else if hovered {
                    p.bg_bento_hover
                } else {
                    p.bg_glass_top
                };
                (Background::Color(c), p.border_strong)
            };
            return button::Style {
                background: Some(bg),
                text_color,
                border: Border {
                    color: border_c,
                    width: 1.5,
                    radius: 999.0.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            };
        }

        if vi {
            let bg = if p.is_dark {
                let base = rgb8(14, 20, 40);
                let boost: f32 = if hovered { 0.08 } else if pressed { -0.04 } else { 0.0 };
                let s0 = mix_rgb(base, t.accent_from, (0.58_f32 + boost).clamp(0.35, 0.78), 0.88);
                let s1 = mix_rgb(base, t.accent_lobe3, (0.44_f32 + boost).clamp(0.28, 0.68), 0.82);
                let s2 = mix_rgb(base, t.accent_to, (0.48_f32 + boost).clamp(0.30, 0.72), 0.82);
                Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(1.62))
                        .add_stop(0.0, s0)
                        .add_stop(0.52, s1)
                        .add_stop(1.0, s2),
                ))
            } else {
                let s0 = if hovered { p.accent } else { p.accent_deep };
                let s1 = p.accent;
                let s2 = mix_rgb(p.accent, t.accent_to, 0.28, 0.94);
                Background::Gradient(Gradient::Linear(
                    Linear::new(Radians(1.62))
                        .add_stop(0.0, Color { a: 0.95, ..s0 })
                        .add_stop(0.55, Color { a: 0.93, ..s1 })
                        .add_stop(1.0, s2),
                ))
            };

            let rim = if p.is_dark {
                Color {
                    a: if hovered { 0.96 } else { 0.80 },
                    ..p.accent_glow
                }
            } else {
                rgba8(255, 255, 255, if hovered { 0.95 } else { 0.78 })
            };

            let shadow = if pressed {
                Shadow::default()
            } else {
                Shadow {
                    color: Color {
                        a: if p.is_dark {
                            if hovered { 0.58 } else { 0.44 }
                        } else if hovered {
                            0.36
                        } else {
                            0.26
                        },
                        ..t.accent_from
                    },
                    offset: Vector::new(0.0, if hovered { 12.0 } else { 10.0 }),
                    blur_radius: if hovered { 38.0 } else { 30.0 },
                }
            };

            button::Style {
                background: Some(bg),
                text_color,
                border: Border {
                    color: rim,
                    width: 1.6,
                    radius: 999.0.into(),
                },
                shadow,
                snap: true,
            }
        } else {
            let bg = if hovered {
                glass_fill(p, p.bg_glass_hover_top, p.bg_glass_hover_bottom)
            } else if pressed {
                Background::Color(p.bg_recessed)
            } else {
                t.cut_glass_bg(true)
            };

            button::Style {
                background: Some(bg),
                text_color,
                border: Border {
                    color: if hovered { t.specular_top } else { t.border_strong },
                    width: 1.3,
                    radius: 999.0.into(),
                },
                shadow: if pressed {
                    Shadow::default()
                } else {
                    Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, if p.is_dark { 0.42 } else { 0.12 }),
                        offset: Vector::new(0.0, 10.0),
                        blur_radius: 24.0,
                    }
                },
                snap: true,
            }
        }
    }
}

/// Option 2 ultra-minimal translucent typing sandbox bar container.
pub fn focus_sandbox_container_style(
    p: PaletteTokens,
    t: StudioTheme,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_primary),
        background: Some(Background::Color(if p.is_lite {
            p.bg_recessed
        } else {
            t.surface_inset
        })),
        border: Border {
            color: if p.is_lite {
                p.border_strong
            } else {
                t.border_hairline
            },
            width: 1.1,
            radius: 14.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Option 2 compact floating quick-action / context toggle capsule button.
pub fn focus_capsule_btn_style(
    p: PaletteTokens,
    t: StudioTheme,
    active: bool,
    tint: Option<Color>,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let accent_c = tint.unwrap_or(t.accent_from);

        let (bg, border_c, fg) = if active {
            let fill = if p.is_lite {
                p.accent_soft
            } else {
                Color {
                    a: if p.is_dark {
                        if hovered { 0.28 } else { 0.20 }
                    } else if hovered {
                        0.22
                    } else {
                        0.15
                    },
                    ..accent_c
                }
            };
            let rim = if p.is_lite {
                p.accent_border
            } else {
                Color {
                    a: if hovered { 0.72 } else { 0.50 },
                    ..accent_c
                }
            };
            (fill, rim, p.text_primary)
        } else if hovered {
            (
                if p.is_lite {
                    p.bg_bento_hover
                } else {
                    t.surface_card_hover
                },
                t.border_strong,
                p.text_primary,
            )
        } else {
            (
                if p.is_lite {
                    p.bg_recessed
                } else {
                    t.surface_subtle
                },
                t.border_hairline,
                p.text_secondary,
            )
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Featherlight circular Shared Mood dot button for the Bottom Floating Action Dock.
#[allow(dead_code)]
pub fn mood_dot_btn_style(
    dot_color: Color,
    active: bool,
    is_dark: bool,
    is_lite: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let ring_color = if active {
            if is_dark {
                Color::WHITE
            } else {
                rgb8(15, 23, 42)
            }
        } else if hovered {
            rgba8(255, 255, 255, if is_dark { 0.78 } else { 0.90 })
        } else {
            rgba8(255, 255, 255, if is_dark { 0.24 } else { 0.45 })
        };

        button::Style {
            background: Some(Background::Color(dot_color)),
            text_color: best_contrast_ink(dot_color),
            border: Border {
                color: ring_color,
                width: if active { 2.0 } else { 1.0 },
                radius: 999.0.into(),
            },
            shadow: if active && !is_lite {
                Shadow {
                    color: Color {
                        a: if is_dark { 0.65 } else { 0.40 },
                        ..dot_color
                    },
                    offset: Vector::ZERO,
                    blur_radius: 10.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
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

                // WCAG AA contrast matrix (`BUG-18`): >= 4.5:1 across all themes/accents/modes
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

                // Option 2 Ultra-Minimal Focus centerpiece toggle contrast & Lite zero-shadow guard
                let ink_q = focus_toggle_ink(q, true);
                let ink_l = focus_toggle_ink(l, true);
                assert!(contrast_ratio(ink_l, l.accent) >= 4.5);
                if !is_dark {
                    assert!(contrast_ratio(ink_q, q.accent) >= 4.5);
                } else {
                    assert_eq!(ink_q, Color::WHITE);
                }
            }
        }
    }
}
