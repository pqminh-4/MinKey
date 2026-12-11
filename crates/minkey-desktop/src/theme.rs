use iced::gradient::Linear;
use iced::widget::{button, container, image as iced_image, pick_list, scrollable, text_input, toggler};
use iced::{Background, Border, Color, Gradient, Radians, Shadow, Theme, Vector};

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
            Self::Sapphire => "Sapphire",
            Self::Indigo => "Indigo",
            Self::Emerald => "Emerald",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
        }
    }

    pub const ALL: [AccentId; 5] = [
        Self::Sapphire,
        Self::Indigo,
        Self::Emerald,
        Self::Amber,
        Self::Rose,
    ];
}

/// Complete optical token sheet faithfully matched to Concept A (Apple Liquid Glass / VisionOS).
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokens {
    pub is_dark: bool,
    pub is_lite: bool,
    #[allow(dead_code)]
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

impl PaletteTokens {
    pub fn build(is_dark: bool, accent_id: AccentId, is_lite: bool) -> Self {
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
                rgb8(24, 122, 236),
                rgb8(18, 102, 214),
                rgb8(20, 78, 178),
                rgb8(96, 184, 255),
                rgb8(56, 174, 248),
                rgb8(20, 96, 206),
                rgba8(37, 134, 246, 0.14),
                rgba8(37, 134, 246, 0.36),
            ),
            (true, AccentId::Indigo) => (
                rgb8(124, 128, 254),
                rgb8(98, 100, 242),
                rgb8(68, 58, 204),
                rgb8(178, 190, 255),
                rgb8(146, 154, 255),
                rgb8(190, 200, 255),
                rgba8(124, 128, 254, 0.24),
                rgba8(176, 188, 255, 0.48),
            ),
            (false, AccentId::Indigo) => (
                rgb8(79, 70, 229),
                rgb8(67, 56, 202),
                rgb8(55, 48, 163),
                rgb8(129, 140, 248),
                rgb8(99, 102, 241),
                rgb8(67, 56, 202),
                rgba8(79, 70, 229, 0.13),
                rgba8(79, 70, 229, 0.34),
            ),
            (true, AccentId::Emerald) => (
                rgb8(42, 214, 160),
                rgb8(20, 188, 138),
                rgb8(8, 128, 96),
                rgb8(126, 240, 198),
                rgb8(62, 228, 176),
                rgb8(128, 242, 200),
                rgba8(32, 204, 152, 0.22),
                rgba8(124, 238, 196, 0.46),
            ),
            (false, AccentId::Emerald) => (
                rgb8(5, 150, 105),
                rgb8(4, 120, 87),
                rgb8(6, 95, 70),
                rgb8(52, 211, 153),
                rgb8(16, 185, 129),
                rgb8(4, 120, 87),
                rgba8(5, 150, 105, 0.13),
                rgba8(5, 150, 105, 0.34),
            ),
            (true, AccentId::Amber) => (
                rgb8(248, 168, 28),
                rgb8(224, 128, 12),
                rgb8(168, 82, 14),
                rgb8(254, 218, 114),
                rgb8(252, 196, 48),
                rgb8(254, 220, 124),
                rgba8(248, 168, 28, 0.22),
                rgba8(253, 214, 92, 0.46),
            ),
            (false, AccentId::Amber) => (
                rgb8(217, 119, 6),
                rgb8(180, 83, 9),
                rgb8(146, 64, 14),
                rgb8(251, 191, 36),
                rgb8(245, 158, 11),
                rgb8(180, 83, 9),
                rgba8(217, 119, 6, 0.13),
                rgba8(217, 119, 6, 0.34),
            ),
            (true, AccentId::Rose) => (
                rgb8(246, 76, 108),
                rgb8(225, 38, 78),
                rgb8(164, 22, 60),
                rgb8(254, 156, 174),
                rgb8(252, 122, 144),
                rgb8(254, 182, 196),
                rgba8(246, 76, 108, 0.22),
                rgba8(252, 134, 156, 0.46),
            ),
            (false, AccentId::Rose) => (
                rgb8(225, 29, 72),
                rgb8(190, 18, 60),
                rgb8(159, 18, 57),
                rgb8(251, 113, 133),
                rgb8(244, 63, 94),
                rgb8(190, 18, 60),
                rgba8(225, 29, 72, 0.12),
                rgba8(225, 29, 72, 0.32),
            ),
        };

        if is_dark {
            // Matched 1:1 to Concept A Demo — Airy Luminous Frosted Slate-Sapphire Glass
            Self {
                is_dark: true,
                is_lite,
                accent_id,
                bg_window: rgb8(24, 42, 66),
                bg_topbar: rgba8(28, 48, 74, 0.28),
                bg_rail_top: rgba8(116, 148, 182, 0.22),
                bg_rail_bottom: rgba8(56, 84, 116, 0.28),
                bg_glass_top: rgba8(214, 234, 250, 0.165),
                bg_glass_bottom: rgba8(158, 194, 226, 0.085),
                bg_glass_hover_top: rgba8(226, 242, 255, 0.225),
                bg_glass_hover_bottom: rgba8(178, 212, 242, 0.125),
                bg_bento_hover: rgba8(120, 158, 196, 0.28),
                bg_recessed: rgba8(20, 36, 58, 0.34),
                bg_pill_track: rgba8(22, 38, 62, 0.26),
                bg_pill_active_top: rgba8(225, 242, 255, 0.28),
                bg_pill_active_bottom: rgba8(168, 212, 246, 0.15),
                bg_elevated: rgba8(116, 152, 188, 0.28),
                bg_overlay: rgb8(28, 46, 70),
                border_glass: rgba8(230, 244, 255, 0.24),
                border_glass_bright: rgba8(242, 250, 255, 0.42),
                border_subtle: rgba8(218, 236, 252, 0.16),
                border_default: rgba8(226, 242, 255, 0.24),
                border_strong: rgba8(240, 250, 255, 0.40),
                dwm_border_rgb: (106, 138, 172),
                text_primary: rgb8(246, 250, 255),
                text_secondary: rgb8(204, 220, 238),
                text_muted: rgb8(160, 184, 208),
                text_on_accent: Color::WHITE,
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
                feat_amber: rgb8(146, 168, 196),
                ok: rgb8(64, 228, 162),
                ok_bg: rgba8(28, 204, 144, 0.20),
                ok_border: rgba8(88, 236, 180, 0.42),
                warn: rgb8(252, 202, 68),
                warn_bg: rgba8(245, 168, 20, 0.20),
                warn_border: rgba8(252, 202, 68, 0.42),
                err: rgb8(254, 134, 152),
                err_bg: rgba8(244, 63, 94, 0.20),
                err_border: rgba8(254, 134, 152, 0.42),
                toggle_off_bg: rgba8(204, 224, 244, 0.24),
                toggle_off_knob: rgb8(232, 242, 252),
            }
        } else {
            // Luminous Frosted Glacial Glass Light Twin
            Self {
                is_dark: false,
                is_lite,
                accent_id,
                bg_window: rgb8(226, 238, 252),
                bg_topbar: rgba8(255, 255, 255, 0.42),
                bg_rail_top: rgba8(255, 255, 255, 0.72),
                bg_rail_bottom: rgba8(238, 246, 255, 0.56),
                bg_glass_top: rgba8(255, 255, 255, 0.80),
                bg_glass_bottom: rgba8(240, 247, 255, 0.58),
                bg_glass_hover_top: rgba8(255, 255, 255, 0.90),
                bg_glass_hover_bottom: rgba8(246, 250, 255, 0.74),
                bg_bento_hover: rgba8(255, 255, 255, 0.86),
                bg_recessed: rgba8(210, 226, 246, 0.46),
                bg_pill_track: rgba8(206, 222, 244, 0.44),
                bg_pill_active_top: rgba8(255, 255, 255, 0.96),
                bg_pill_active_bottom: rgba8(240, 248, 255, 0.84),
                bg_elevated: rgba8(255, 255, 255, 0.82),
                bg_overlay: rgb8(246, 250, 255),
                border_glass: rgba8(255, 255, 255, 0.90),
                border_glass_bright: Color::WHITE,
                border_subtle: rgba8(148, 176, 214, 0.30),
                border_default: rgba8(136, 164, 204, 0.42),
                border_strong: rgba8(102, 134, 182, 0.56),
                dwm_border_rgb: (196, 214, 236),
                text_primary: rgb8(15, 23, 42),
                text_secondary: rgb8(54, 72, 98),
                text_muted: rgb8(94, 114, 142),
                text_on_accent: Color::WHITE,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_glow,
                accent_soft,
                accent_border,
                accent_text,
                feat_cyan: rgb8(18, 158, 232),
                feat_violet: rgb8(98, 90, 238),
                feat_emerald: rgb8(14, 174, 120),
                feat_amber: rgb8(100, 116, 139),
                ok: rgb8(4, 134, 94),
                ok_bg: rgba8(16, 185, 129, 0.14),
                ok_border: rgba8(16, 185, 129, 0.34),
                warn: rgb8(180, 83, 9),
                warn_bg: rgba8(245, 158, 11, 0.14),
                warn_border: rgba8(217, 119, 6, 0.34),
                err: rgb8(190, 18, 60),
                err_bg: rgba8(244, 63, 94, 0.12),
                err_border: rgba8(225, 29, 72, 0.32),
                toggle_off_bg: rgba8(148, 168, 198, 0.42),
                toggle_off_knob: Color::WHITE,
            }
        }
    }

    pub fn iced_theme(self) -> Theme {
        Theme::custom(
            if self.is_dark {
                "MinKey Liquid Glass Dark".to_string()
            } else {
                "MinKey Liquid Glass Light".to_string()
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

    pub fn rail_shadow(self) -> Shadow {
        if self.is_lite {
            Shadow::default()
        } else if self.is_dark {
            Shadow {
                color: rgba8(4, 12, 26, 0.32),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 26.0,
            }
        } else {
            Shadow {
                color: rgba8(24, 52, 104, 0.10),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 22.0,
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

/// Translucent Liquid Glass card container (bright top sheen -> airy mist glass).
pub fn bento_container_style(p: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(glass_gradient(p.bg_glass_top, p.bg_glass_bottom)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_glass,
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
            button::Status::Hovered => glass_gradient(p.accent_light, p.accent),
            button::Status::Pressed => Background::Color(p.accent_deep),
            button::Status::Disabled => Background::Color(p.bg_elevated),
            button::Status::Active => glass_gradient(p.accent, p.accent_hover),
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
                glass_gradient(p.bg_glass_hover_top, p.bg_glass_hover_bottom),
                p.border_glass_bright,
            ),
            button::Status::Pressed => (Background::Color(p.bg_recessed), p.border_strong),
            button::Status::Disabled => (Background::Color(p.bg_recessed), p.border_subtle),
            button::Status::Active => (
                glass_gradient(p.bg_glass_top, p.bg_glass_bottom),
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
            button::Status::Hovered => Some(glass_gradient(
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
        let (bg, txt) = match status {
            button::Status::Hovered | button::Status::Pressed => (p.err, Color::WHITE),
            _ => (p.err_bg, p.err),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: txt,
            border: Border {
                color: p.err_border,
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
            background: Some(Background::Color(rgb8(225, 29, 72))),
            text_color: Color::WHITE,
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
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
            color: p.border_glass,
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
                assert!(q.card_shadow().blur_radius > 0.0);
                let bytes = generate_liquid_glass_backdrop_bytes(is_dark, accent);
                assert_eq!(bytes.len(), (BACKDROP_W * BACKDROP_H * 4) as usize);
                assert_eq!(bytes[3], 255);
                assert_eq!(bytes[bytes.len() - 1], 255);
            }
        }
    }
}
