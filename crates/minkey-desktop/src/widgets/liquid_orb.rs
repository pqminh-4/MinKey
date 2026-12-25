use std::sync::OnceLock;

use iced::widget::{button, container, image as iced_image, row, space, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};

use crate::icons::{IconKind, icon};
use crate::theme::{PaletteTokens, satin_accent_bg};

const MINKEY_LOGO_PNG: &[u8] = include_bytes!("../../../../packaging/icons/128x128.png");

fn logo_handle() -> iced_image::Handle {
    static HANDLE: OnceLock<iced_image::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| iced_image::Handle::from_bytes(MINKEY_LOGO_PNG))
        .clone()
}

/// Tactile Dieter Rams / Things 3 inspired VI / EN mode switch (replaces glowing neon Fresnel orb).
pub fn liquid_vi_orb<'a, Message: Clone + 'static>(
    vietnamese_enabled: bool,
    palette: PaletteTokens,
    on_press: Message,
) -> Element<'a, Message> {
    let dot_color = if vietnamese_enabled {
        palette.text_on_accent
    } else {
        palette.text_muted
    };

    let dot = container(space::horizontal())
        .width(Length::Fixed(7.0))
        .height(Length::Fixed(7.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(dot_color)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let label = text(if vietnamese_enabled { "VI" } else { "EN" })
        .size(21.0)
        .font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::with_name("Be Vietnam Pro")
        })
        .color(if vietnamese_enabled {
            palette.text_on_accent
        } else {
            palette.text_primary
        });

    let inner = row![dot, label]
        .spacing(8)
        .align_y(Alignment::Center);

    button(
        container(inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(86.0))
    .height(Length::Fixed(52.0))
    .padding(Padding::from([0, 12]))
    .on_press(on_press)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let (bg, border_c, fg) = if vietnamese_enabled {
            let bg = if pressed {
                Background::Color(palette.accent_deep)
            } else if hovered {
                if palette.is_lite {
                    Background::Color(palette.accent_hover)
                } else {
                    satin_accent_bg(palette.accent_hover, 0.09)
                }
            } else if palette.is_lite {
                Background::Color(palette.accent)
            } else {
                satin_accent_bg(palette.accent, 0.09)
            };
            (
                bg,
                Color::from_rgba(1.0, 1.0, 1.0, if palette.is_dark { 0.22 } else { 0.30 }),
                palette.text_on_accent,
            )
        } else {
            let c = if pressed {
                palette.bg_recessed
            } else if hovered {
                palette.bg_glass_hover_top
            } else {
                palette.bg_recessed
            };
            (Background::Color(c), palette.border_default, palette.text_primary)
        };
        button::Style {
            background: Some(bg),
            text_color: fg,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 12.0.into(),
            },
            shadow: if vietnamese_enabled && !palette.is_lite {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if palette.is_dark { 0.32 } else { 0.12 }),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                }
            } else {
                Shadow::default()
            },
            snap: true,
        }
    })
    .into()
}

/// macOS System Settings semantic tinted icon tile (calm per-feature hue).
pub fn luminous_icon_orb<'a, Message: 'static>(
    kind: IconKind,
    tint: Color,
    active: bool,
    palette: PaletteTokens,
) -> Element<'a, Message> {
    let fg = if active { tint } else { palette.text_muted };
    let bg = if active {
        Color {
            r: tint.r,
            g: tint.g,
            b: tint.b,
            a: if palette.is_dark { 0.16 } else { 0.11 },
        }
    } else {
        palette.bg_recessed
    };
    let border_c = if active {
        Color {
            r: tint.r,
            g: tint.g,
            b: tint.b,
            a: if palette.is_dark { 0.34 } else { 0.24 },
        }
    } else {
        palette.border_subtle
    };

    container(icon(kind, 16.0, fg))
        .width(Length::Fixed(34.0))
        .height(Length::Fixed(34.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 9.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
            ..container::Style::default()
        })
        .into()
}

/// Official MinLogo v2.0 mark for MinKey.
pub fn brand_emblem<'a, Message: 'static>(
    _palette: PaletteTokens,
    size: f32,
) -> Element<'a, Message> {
    container(
        iced_image(logo_handle())
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .content_fit(iced::ContentFit::Contain),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}
