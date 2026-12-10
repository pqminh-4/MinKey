use iced::widget::{button, container, pick_list, scrollable, text_input, toggler};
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

/// Complete semantic visual token sheet for Concept 1 (Bento Control Center).
#[derive(Debug, Clone, Copy)]
pub struct PaletteTokens {
    pub is_dark: bool,
    pub is_lite: bool,
    #[allow(dead_code)]
    pub accent_id: AccentId,

    // Window & Bento surface elevation hierarchy
    pub bg_window: Color,
    pub bg_topbar: Color,
    pub bg_bento: Color,
    pub bg_bento_hover: Color,
    pub bg_recessed: Color,
    pub bg_pill_track: Color,
    pub bg_elevated: Color,
    pub bg_overlay: Color,

    // Borders
    pub border_subtle: Color,
    pub border_default: Color,
    pub border_strong: Color,
    pub dwm_border_rgb: (u8, u8, u8),

    // Typography
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_on_accent: Color,

    // Accent tones
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_deep: Color,
    pub accent_light: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_text: Color,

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
        let (accent, accent_hover, accent_deep, accent_light, accent_text, accent_soft, accent_border) =
            match (is_dark, accent_id) {
                (true, AccentId::Sapphire) => (
                    rgb8(59, 130, 246),
                    rgb8(37, 99, 235),
                    rgb8(29, 78, 216),
                    rgb8(96, 165, 250),
                    rgb8(118, 178, 255),
                    rgba8(59, 130, 246, 0.16),
                    rgba8(96, 165, 250, 0.38),
                ),
                (false, AccentId::Sapphire) => (
                    rgb8(37, 99, 235),
                    rgb8(29, 78, 216),
                    rgb8(30, 64, 175),
                    rgb8(96, 165, 250),
                    rgb8(29, 78, 216),
                    rgba8(37, 99, 235, 0.11),
                    rgba8(37, 99, 235, 0.32),
                ),
                (true, AccentId::Indigo) => (
                    rgb8(99, 102, 241),
                    rgb8(79, 70, 229),
                    rgb8(67, 56, 202),
                    rgb8(129, 140, 248),
                    rgb8(165, 180, 252),
                    rgba8(99, 102, 241, 0.17),
                    rgba8(129, 140, 248, 0.38),
                ),
                (false, AccentId::Indigo) => (
                    rgb8(79, 70, 229),
                    rgb8(67, 56, 202),
                    rgb8(55, 48, 163),
                    rgb8(129, 140, 248),
                    rgb8(67, 56, 202),
                    rgba8(79, 70, 229, 0.11),
                    rgba8(79, 70, 229, 0.32),
                ),
                (true, AccentId::Emerald) => (
                    rgb8(16, 185, 129),
                    rgb8(5, 150, 105),
                    rgb8(4, 120, 87),
                    rgb8(52, 211, 153),
                    rgb8(52, 211, 153),
                    rgba8(16, 185, 129, 0.16),
                    rgba8(52, 211, 153, 0.36),
                ),
                (false, AccentId::Emerald) => (
                    rgb8(5, 150, 105),
                    rgb8(4, 120, 87),
                    rgb8(6, 95, 70),
                    rgb8(52, 211, 153),
                    rgb8(4, 120, 87),
                    rgba8(5, 150, 105, 0.11),
                    rgba8(5, 150, 105, 0.32),
                ),
                (true, AccentId::Amber) => (
                    rgb8(217, 119, 6),
                    rgb8(180, 83, 9),
                    rgb8(146, 64, 14),
                    rgb8(245, 158, 11),
                    rgb8(251, 191, 36),
                    rgba8(245, 158, 11, 0.16),
                    rgba8(251, 191, 36, 0.36),
                ),
                (false, AccentId::Amber) => (
                    rgb8(217, 119, 6),
                    rgb8(180, 83, 9),
                    rgb8(146, 64, 14),
                    rgb8(245, 158, 11),
                    rgb8(180, 83, 9),
                    rgba8(217, 119, 6, 0.11),
                    rgba8(217, 119, 6, 0.32),
                ),
                (true, AccentId::Rose) => (
                    rgb8(225, 29, 72),
                    rgb8(190, 18, 60),
                    rgb8(159, 18, 57),
                    rgb8(251, 113, 133),
                    rgb8(253, 164, 175),
                    rgba8(244, 63, 94, 0.16),
                    rgba8(251, 113, 133, 0.36),
                ),
                (false, AccentId::Rose) => (
                    rgb8(225, 29, 72),
                    rgb8(190, 18, 60),
                    rgb8(159, 18, 57),
                    rgb8(251, 113, 133),
                    rgb8(190, 18, 60),
                    rgba8(225, 29, 72, 0.10),
                    rgba8(225, 29, 72, 0.30),
                ),
            };

        if is_dark {
            // Concept 1 — Warm Matte Charcoal (Zero neon fog, tactile precision)
            Self {
                is_dark: true,
                is_lite,
                accent_id,
                bg_window: rgb8(18, 19, 23),
                bg_topbar: rgb8(22, 24, 29),
                bg_bento: rgb8(26, 28, 34),
                bg_bento_hover: rgb8(32, 35, 43),
                bg_recessed: rgb8(15, 16, 20),
                bg_pill_track: rgb8(28, 31, 38),
                bg_elevated: rgb8(36, 40, 49),
                bg_overlay: rgb8(24, 26, 32),
                border_subtle: rgb8(40, 44, 53),
                border_default: rgb8(50, 55, 67),
                border_strong: rgb8(68, 75, 92),
                dwm_border_rgb: (50, 55, 67),
                text_primary: rgb8(244, 245, 247),
                text_secondary: rgb8(160, 167, 181),
                text_muted: rgb8(110, 118, 134),
                text_on_accent: Color::WHITE,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_soft,
                accent_border,
                accent_text,
                ok: rgb8(52, 211, 153),
                ok_bg: rgba8(16, 185, 129, 0.14),
                ok_border: rgba8(52, 211, 153, 0.32),
                warn: rgb8(251, 191, 36),
                warn_bg: rgba8(245, 158, 11, 0.14),
                warn_border: rgba8(251, 191, 36, 0.34),
                err: rgb8(251, 113, 133),
                err_bg: rgba8(244, 63, 94, 0.15),
                err_border: rgba8(251, 113, 133, 0.34),
                toggle_off_bg: rgb8(58, 63, 76),
                toggle_off_knob: rgb8(226, 232, 240),
            }
        } else {
            // Ceramic Porcelain Studio (Crisp, airy daylight Bento)
            Self {
                is_dark: false,
                is_lite,
                accent_id,
                bg_window: rgb8(242, 244, 248),
                bg_topbar: rgb8(248, 249, 252),
                bg_bento: rgb8(255, 255, 255),
                bg_bento_hover: rgb8(248, 250, 253),
                bg_recessed: rgb8(237, 240, 246),
                bg_pill_track: rgb8(233, 237, 243),
                bg_elevated: rgb8(241, 244, 249),
                bg_overlay: rgb8(255, 255, 255),
                border_subtle: rgb8(226, 230, 238),
                border_default: rgb8(210, 216, 228),
                border_strong: rgb8(180, 189, 204),
                dwm_border_rgb: (206, 212, 224),
                text_primary: rgb8(17, 24, 39),
                text_secondary: rgb8(75, 85, 99),
                text_muted: rgb8(113, 125, 145),
                text_on_accent: Color::WHITE,
                accent,
                accent_hover,
                accent_deep,
                accent_light,
                accent_soft,
                accent_border,
                accent_text,
                ok: rgb8(4, 120, 87),
                ok_bg: rgba8(16, 185, 129, 0.11),
                ok_border: rgba8(16, 185, 129, 0.30),
                warn: rgb8(180, 83, 9),
                warn_bg: rgba8(245, 158, 11, 0.12),
                warn_border: rgba8(217, 119, 6, 0.32),
                err: rgb8(190, 18, 60),
                err_bg: rgba8(244, 63, 94, 0.10),
                err_border: rgba8(225, 29, 72, 0.30),
                toggle_off_bg: rgb8(203, 213, 225),
                toggle_off_knob: Color::WHITE,
            }
        }
    }

    pub fn iced_theme(self) -> Theme {
        Theme::custom(
            if self.is_dark {
                "MinKey Bento Dark".to_string()
            } else {
                "MinKey Bento Light".to_string()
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
                color: rgba8(15, 23, 42, 0.055),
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
                color: rgba8(0, 0, 0, 0.52),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 26.0,
            }
        } else {
            Shadow {
                color: rgba8(15, 23, 42, 0.16),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 24.0,
            }
        }
    }
}

/* ============================================================================
   Reusable Widget Style Constructors
   ============================================================================ */

pub fn bento_container_style(p: PaletteTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg_bento)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 14.0.into(),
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

pub fn primary_button_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_hover,
            button::Status::Pressed => p.accent_deep,
            button::Status::Disabled => p.bg_elevated,
            button::Status::Active => p.accent,
        };
        let txt = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text_on_accent
        };
        button::Style {
            background: Some(Background::Color(bg)),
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

pub fn secondary_button_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_c) = match status {
            button::Status::Hovered => (p.bg_bento_hover, p.border_strong),
            button::Status::Pressed => (p.bg_recessed, p.border_strong),
            button::Status::Disabled => (p.bg_recessed, p.border_subtle),
            button::Status::Active => (p.bg_elevated, p.border_default),
        };
        button::Style {
            background: Some(Background::Color(bg)),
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

pub fn ghost_button_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(p.bg_elevated)),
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

pub fn danger_button_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, txt) = match status {
            button::Status::Hovered => (p.err, Color::WHITE),
            button::Status::Pressed => (p.err, Color::WHITE),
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

pub fn close_window_button_style(p: PaletteTokens) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(rgb8(225, 29, 72))),
            text_color: Color::WHITE,
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        },
        _ => button::Style {
            background: None,
            text_color: p.text_secondary,
            border: Border {
                radius: 7.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        },
    }
}

pub fn text_input_style(p: PaletteTokens, radius: f32) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.border_strong,
            _ => p.border_default,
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
            handle_color: p.text_muted,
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
            color: p.border_default,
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
    move |_, status| {
        let is_toggled = matches!(
            status,
            toggler::Status::Active { is_toggled: true }
                | toggler::Status::Hovered { is_toggled: true }
        );
        let is_hovered = matches!(status, toggler::Status::Hovered { .. });
        let bg = if is_toggled {
            if is_hovered { p.accent_hover } else { p.accent }
        } else {
            p.toggle_off_bg
        };
        toggler::Style {
            background: Background::Color(bg),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(if is_toggled { Color::WHITE } else { p.toggle_off_knob }),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(p.text_primary),
            border_radius: Some(999.0.into()),
            padding_ratio: 0.14,
        }
    }
}

pub fn scrollable_style(p: PaletteTokens) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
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
                assert!(q.card_shadow().blur_radius > 0.0);
            }
        }
    }
}
