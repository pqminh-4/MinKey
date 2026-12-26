use std::sync::OnceLock;

use iced::widget::{button, container, image as iced_image, row, space, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};

use crate::icons::{IconKind, icon};
use crate::theme::{AccentId, PaletteTokens, satin_accent_bg};

const MINKEY_LOGO_PNG: &[u8] = include_bytes!("../../../../packaging/icons/128x128.png");

/// Calm 2-tone diagonal ambient backdrop dimensions (linearly filtered by GPU, skipped in Lite mode).
pub const BACKDROP_W: u32 = 160;
pub const BACKDROP_H: u32 = 104;

/// Generates a calm 2-tone diagonal ambient wash (`160×104` RGBA) matching MinKey's
/// macOS Sequoia / Arc Tactile Craft palette (Cobalt Sapphire + Soft Periwinkle on Dark `#12141A`
/// and Warm Porcelain Light `#F5F6F9`). Zero circular aurora orbs, zero neon navy.
/// Pass `alpha < 255` (e.g. `206`) when Windows 11 DirectComposition glass is active behind the surface.
pub fn generate_ambient_wash_backdrop_bytes(is_dark: bool, accent: AccentId, alpha: u8) -> Vec<u8> {
    let w = BACKDROP_W as usize;
    let h = BACKDROP_H as usize;
    let mut pixels = vec![0u8; w * h * 4];

    let (base, wash_a, wash_b): ([f32; 3], [f32; 3], [f32; 3]) = if is_dark {
        let base = [18.0, 20.0, 26.0]; // #12141A Dark Charcoal/Slate
        let pair = match accent {
            AccentId::Sapphire => ([28.0, 42.0, 70.0], [36.0, 38.0, 64.0]), // Cobalt Sapphire + Soft Periwinkle
            AccentId::Indigo => ([35.0, 34.0, 64.0], [26.0, 34.0, 52.0]),
            AccentId::Emerald => ([20.0, 44.0, 42.0], [24.0, 32.0, 48.0]),
            AccentId::Amber => ([46.0, 36.0, 24.0], [30.0, 30.0, 42.0]),
            AccentId::Rose => ([46.0, 28.0, 38.0], [30.0, 28.0, 46.0]),
        };
        (base, pair.0, pair.1)
    } else {
        let base = [245.0, 246.0, 249.0]; // #F5F6F9 Warm Porcelain Light
        let pair = match accent {
            AccentId::Sapphire => ([229.0, 237.0, 252.0], [237.0, 238.0, 251.0]), // Cobalt Mist + Soft Periwinkle Mist
            AccentId::Indigo => ([233.0, 235.0, 250.0], [243.0, 238.0, 249.0]),
            AccentId::Emerald => ([229.0, 245.0, 239.0], [235.0, 242.0, 248.0]),
            AccentId::Amber => ([250.0, 242.0, 229.0], [244.0, 241.0, 235.0]),
            AccentId::Rose => ([250.0, 235.0, 239.0], [242.0, 238.0, 248.0]),
        };
        (base, pair.0, pair.1)
    };

    for y in 0..h {
        let v = y as f32 / (h.saturating_sub(1).max(1) as f32);
        let top_w = (1.0 - v).powf(1.25);
        for x in 0..w {
            let u = x as f32 / (w.saturating_sub(1).max(1) as f32);
            // Smooth diagonal 2-tone sweep (top-left Cobalt -> bottom-right Periwinkle), settling into neutral base
            let diag_tl = ((1.0 - u) * 0.58 + (1.0 - v) * 0.42).clamp(0.0, 1.0);
            let diag_br = (u * 0.54 + v * 0.46).clamp(0.0, 1.0);
            let w1 = (top_w * (1.0 - u) * 0.66 + diag_tl * 0.18).min(0.76);
            let w2 = (top_w * u * 0.34 + diag_br * diag_br * 0.38).min(0.58);
            let sum = (w1 + w2).min(0.86);
            let scale = if w1 + w2 > 0.86 { 0.86 / (w1 + w2) } else { 1.0 };
            let wa = w1 * scale;
            let wb2 = w2 * scale;
            let w_base = 1.0 - sum;

            let r = (base[0] * w_base + wash_a[0] * wa + wash_b[0] * wb2).clamp(0.0, 255.0) as u8;
            let g = (base[1] * w_base + wash_a[1] * wa + wash_b[1] * wb2).clamp(0.0, 255.0) as u8;
            let b = (base[2] * w_base + wash_a[2] * wa + wash_b[2] * wb2).clamp(0.0, 255.0) as u8;

            let idx = (y * w + x) * 4;
            pixels[idx] = r;
            pixels[idx + 1] = g;
            pixels[idx + 2] = b;
            pixels[idx + 3] = alpha;
        }
    }
    pixels
}

pub fn generate_ambient_wash_backdrop(
    is_dark: bool,
    accent: AccentId,
    direct_glass_active: bool,
) -> iced_image::Handle {
    let alpha = if direct_glass_active {
        if is_dark { 206 } else { 224 }
    } else {
        255
    };
    let bytes = generate_ambient_wash_backdrop_bytes(is_dark, accent, alpha);
    iced_image::Handle::from_rgba(BACKDROP_W, BACKDROP_H, bytes)
}

/// Renders the cached `160×104` 2-tone diagonal backdrop with smooth linear GPU filtering.
pub fn ambient_wash_backdrop<'a, Message: 'static>(
    handle: iced_image::Handle,
) -> Element<'a, Message> {
    iced_image(handle)
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(iced::ContentFit::Fill)
        .filter_method(iced_image::FilterMethod::Linear)
        .into()
}

fn logo_handle() -> iced_image::Handle {
    static HANDLE: OnceLock<iced_image::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| iced_image::Handle::from_bytes(MINKEY_LOGO_PNG))
        .clone()
}

/// Tactile macOS Sequoia satin VI / EN mode switch (subtle ~5% vertical satin sheen, crisp top edge).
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

    let inner = row![dot, label].spacing(8).align_y(Alignment::Center);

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
                    satin_accent_bg(palette.accent_hover, 0.055)
                }
            } else if palette.is_lite {
                Background::Color(palette.accent)
            } else {
                satin_accent_bg(palette.accent, 0.055)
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
                    color: Color::from_rgba(
                        0.0,
                        0.0,
                        0.0,
                        if palette.is_dark { 0.28 } else { 0.10 },
                    ),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 7.0,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ambient_wash_backdrop_matrix_and_no_neon_navy() {
        for is_dark in [true, false] {
            for accent in AccentId::ALL {
                for alpha in [255u8, 206u8] {
                    let bytes = generate_ambient_wash_backdrop_bytes(is_dark, accent, alpha);
                    assert_eq!(bytes.len(), (BACKDROP_W * BACKDROP_H * 4) as usize);
                    for px in bytes.as_chunks::<4>().0 {
                        assert_eq!(px[3], alpha);
                        if is_dark {
                            // Never regress to forbidden dark neon navy (#0B0F1A / #070912)
                            assert!(px[0] >= 18 && px[1] >= 20 && px[2] >= 24);
                        }
                    }
                }
            }
        }
    }
}
