use iced::widget::{button, column, container, row, space, text, toggler, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};
use minstudio_ui::StudioTheme;

use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, bento_container_style, focus_capsule_btn_style, glass_fill, pill_track_style,
    toggler_style,
};

pub fn semibold_font() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..Font::with_name("Segoe UI")
    }
}

pub fn bold_font() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::with_name("Segoe UI")
    }
}

pub fn mono_font() -> Font {
    Font::with_name("Consolas")
}

/// Core Frosted Glass card wrapper used across secondary settings & detail views,
/// harmonized with MinDesign v3.2 Option 2 (`VisionGlass` clarity + `tiny-skia` Lite fast path).
pub fn bento_card<'a, Message: 'static>(
    p: PaletteTokens,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    container(content)
        .padding(16)
        .style(bento_container_style(p))
}

/// Glowing live status LED dot used inside the Option 2 Dynamic Island & telemetry strips.
pub fn focus_live_dot<'a, Message: 'static>(
    p: PaletteTokens,
    color: Color,
    size: f32,
) -> Element<'a, Message> {
    container(space::horizontal())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            shadow: if p.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color { a: 0.85, ..color },
                    offset: iced::Vector::ZERO,
                    blur_radius: 8.0,
                }
            },
            ..container::Style::default()
        })
        .into()
}

/// Option 2 compact floating quick-action / toggle capsule pill for the focal hero stage.
pub fn focus_quick_capsule<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    t: StudioTheme,
    kind: IconKind,
    tint: Color,
    label: impl Into<String>,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let icon_color = if active { tint } else { p.text_secondary };
    button(
        row![
            icon(kind, 13.5, icon_color),
            text(label.into())
                .size(11.5)
                .font(if active {
                    semibold_font()
                } else {
                    Font::with_name("Segoe UI")
                }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([6, 12]))
    .on_press(on_press)
    .style(focus_capsule_btn_style(p, t, active, Some(tint)))
    .into()
}

/// Option 2 featherlight frosted chip for inline syllable breakdown & word preview pills.
pub fn focus_syllable_chip<'a, Message: 'static>(
    p: PaletteTokens,
    label: impl Into<String>,
    highlight: bool,
) -> Element<'a, Message> {
    let (bg, border_c, fg) = if highlight {
        (
            if p.is_lite {
                p.accent_soft
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, if p.is_dark { 0.16 } else { 0.78 })
            },
            if p.is_lite {
                p.accent_border
            } else {
                p.border_glass
            },
            p.text_primary,
        )
    } else {
        (
            if p.is_lite {
                p.bg_recessed
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, if p.is_dark { 0.08 } else { 0.54 })
            },
            p.border_subtle,
            p.text_secondary,
        )
    };

    container(text(label.into()).size(11.0).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 9]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Frosted Liquid Glass pill segmented bar (Telex | VNI | Simple Telex | VIQR | Custom).
pub fn segmented_bar<'a, T: Copy + PartialEq + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    items: &[(T, &'a str)],
    active: T,
    on_select: impl Fn(T) -> Message,
    fill_width: bool,
) -> Element<'a, Message> {
    let mut r = row![].spacing(2).align_y(Alignment::Center);
    for &(id, label) in items {
        let is_active = id == active;
        let mut btn = button(
            container(
                text(label)
                    .size(11.5)
                    .font(if is_active {
                        semibold_font()
                    } else {
                        Font::with_name("Segoe UI")
                    }),
            )
            .width(if fill_width {
                Length::Fill
            } else {
                Length::Shrink
            })
            .align_x(Alignment::Center),
        )
        .padding(Padding::from([5, 11]))
        .on_press(on_select(id))
        .style(move |_, status| {
            let (bg, border_c, txt) = if is_active {
                (
                    Some(glass_fill(p, p.bg_pill_active_top, p.bg_pill_active_bottom)),
                    p.border_glass_bright,
                    if p.is_dark { Color::WHITE } else { p.accent },
                )
            } else {
                match status {
                    button::Status::Hovered => (
                        Some(glass_fill(p, p.bg_glass_top, p.bg_glass_bottom)),
                        Color::TRANSPARENT,
                        p.text_primary,
                    ),
                    _ => (None, Color::TRANSPARENT, p.text_secondary),
                }
            };
            button::Style {
                background: bg,
                text_color: txt,
                border: Border {
                    color: border_c,
                    width: if is_active { 1.0 } else { 0.0 },
                    radius: 999.0.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        });
        if fill_width {
            btn = btn.width(Length::Fill);
        }
        r = r.push(btn);
    }

    let mut wrap = container(r).padding(3).style(pill_track_style(p, 999.0));
    if fill_width {
        wrap = wrap.width(Length::Fill);
    }
    wrap.into()
}

/// Grouped setting toggle row inside a Frosted Glass card.
pub fn switch_row<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    label: &'a str,
    description: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let sw = toggler(checked)
        .size(19.0)
        .on_toggle(on_toggle)
        .style(toggler_style(p));

    container(
        row![
            column![
                text(label)
                    .size(13.0)
                    .font(semibold_font())
                    .color(p.text_primary),
                text(description).size(11.5).color(p.text_secondary),
            ]
            .spacing(2)
            .width(Length::Fill),
            sw
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 14]))
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_recessed)),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

#[derive(Debug, Clone, Copy)]
pub enum PillTone {
    Accent,
    Ok,
    Warn,
    Err,
    Neutral,
}

pub fn status_pill<'a, Message: 'static>(
    p: PaletteTokens,
    tone: PillTone,
    label: impl Into<String>,
) -> Element<'a, Message> {
    let (bg, border_c, fg) = match tone {
        PillTone::Accent => (p.accent_soft, p.accent_border, p.accent_text),
        PillTone::Ok => (p.ok_bg, p.ok_border, p.ok),
        PillTone::Warn => (p.warn_bg, p.warn_border, p.warn),
        PillTone::Err => (p.err_bg, p.err_border, p.err),
        PillTone::Neutral => (p.bg_recessed, p.border_subtle, p.text_secondary),
    };
    container(text(label.into()).size(11.0).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 9]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

pub fn tip_top<'a, Message: 'static>(
    content: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    p: PaletteTokens,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(label.into()).size(11.0).color(p.text_primary))
            .padding(Padding::from([5, 9]))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_overlay)),
                text_color: Some(p.text_primary),
                border: Border {
                    color: p.border_strong,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: p.popover_shadow(),
                snap: true,
            }),
        tooltip::Position::Top,
    )
    .gap(6)
    .into()
}

pub fn banner<'a, Message: 'static>(
    p: PaletteTokens,
    tone: PillTone,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let (bg, border_c, fg) = match tone {
        PillTone::Accent => (p.accent_soft, p.accent_border, p.text_primary),
        PillTone::Ok => (p.ok_bg, p.ok_border, p.ok),
        PillTone::Warn => (p.warn_bg, p.warn_border, p.warn),
        PillTone::Err => (p.err_bg, p.err_border, p.err),
        PillTone::Neutral => (p.bg_recessed, p.border_glass, p.text_secondary),
    };
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([9, 13]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(fg),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
