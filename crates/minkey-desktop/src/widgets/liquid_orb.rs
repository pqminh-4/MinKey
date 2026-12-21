use iced::gradient::Linear;
use iced::widget::{container, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Gradient, Length, Radians, Shadow};
use minstudio_ui::StudioTheme;

use crate::theme::{PaletteTokens, best_contrast_ink};

/* ============================================================================
   MinDesign v3.2 Option 2 — Radiant Crystal "V / E" Focus Centerpiece Orb
   Pure native Iced container + gradient + GPU SDF aura (zero Canvas overhead!)
   ============================================================================ */

pub fn focus_v_e_orb<'a, Message: 'static>(
    vietnamese_enabled: bool,
    palette: PaletteTokens,
    studio: StudioTheme,
) -> Element<'a, Message> {
    let orb_size = 44.0;

    let (bg, rim, glow, fg) = if vietnamese_enabled {
        if palette.is_lite {
            let fill = palette.accent_light;
            (
                Background::Color(fill),
                Color::from_rgba(1.0, 1.0, 1.0, 0.85),
                Shadow::default(),
                best_contrast_ink(fill),
            )
        } else {
            let hi = blend_white(studio.accent_to, 0.42);
            let mid = studio.accent_from;
            let deep = studio.accent_lobe3;
            let bg = Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.42))
                    .add_stop(0.0, hi)
                    .add_stop(0.54, mid)
                    .add_stop(1.0, deep),
            ));
            let rim = Color::from_rgba(1.0, 1.0, 1.0, 0.86);
            let glow = Shadow {
                color: Color {
                    a: if palette.is_dark { 0.72 } else { 0.42 },
                    ..studio.accent_to
                },
                offset: iced::Vector::ZERO,
                blur_radius: 18.0,
            };
            (bg, rim, glow, Color::WHITE)
        }
    } else if palette.is_lite {
        (
            Background::Color(palette.bg_recessed),
            palette.border_strong,
            Shadow::default(),
            palette.text_primary,
        )
    } else {
        let bg = if palette.is_dark {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.42))
                    .add_stop(0.0, Color::from_rgba(0.92, 0.96, 1.0, 0.24))
                    .add_stop(1.0, Color::from_rgba(0.55, 0.68, 0.86, 0.14)),
            ))
        } else {
            Background::Gradient(Gradient::Linear(
                Linear::new(Radians(2.42))
                    .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.96))
                    .add_stop(1.0, Color::from_rgba(0.84, 0.90, 0.98, 0.80)),
            ))
        };
        let rim = if palette.is_dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.46)
        } else {
            palette.border_strong
        };
        (bg, rim, Shadow::default(), palette.text_primary)
    };

    container(
        text(if vietnamese_enabled { "V" } else { "E" })
            .size(20.5)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            })
            .color(fg),
    )
    .width(Length::Fixed(orb_size))
    .height(Length::Fixed(orb_size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(bg),
        border: Border {
            color: rim,
            width: 1.4,
            radius: 999.0.into(),
        },
        shadow: glow,
        snap: true,
        ..container::Style::default()
    })
    .into()
}

/* ============================================================================
   Glowing Frosted Glass Brand Emblem (`M`) — Pure Native Container (Zero Canvas!)
   ============================================================================ */

pub fn brand_emblem<'a, Message: 'static>(
    palette: PaletteTokens,
    size: f32,
) -> Element<'a, Message> {
    let bg = if palette.is_lite {
        Background::Color(palette.accent)
    } else {
        Background::Gradient(Gradient::Linear(
            Linear::new(Radians(std::f32::consts::FRAC_PI_4 * 3.0))
                .add_stop(0.0, palette.accent_light)
                .add_stop(0.55, palette.accent)
                .add_stop(1.0, palette.accent_deep),
        ))
    };

    container(
        text("M")
            .size(size * 0.52)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Segoe UI")
            })
            .color(palette.text_on_accent),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(bg),
        border: Border {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.56),
            width: 1.2,
            radius: (size * 0.28).into(),
        },
        shadow: Shadow::default(),
        snap: true,
        ..container::Style::default()
    })
    .into()
}

fn blend_white(c: Color, factor: f32) -> Color {
    Color {
        r: c.r + (1.0 - c.r) * factor,
        g: c.g + (1.0 - c.g) * factor,
        b: c.b + (1.0 - c.b) * factor,
        a: c.a,
    }
}
