use iced::widget::{button, column, container, row, space, text, toggler};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};

use crate::icons::{IconKind, icon};
use crate::theme::{PaletteTokens, bento_container_style, pill_track_style, toggler_style};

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

/// Core Bento card wrapper matching Concept 1.
pub fn bento_card<'a, Message: 'static>(
    p: PaletteTokens,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    container(content)
        .padding(16)
        .style(bento_container_style(p))
}

/// Apple Control Center style 2x2 quick toggle tile (icon badge + pill switch + crisp title).
pub fn quick_toggle_tile<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    icon_kind: IconKind,
    title: &'a str,
    subtitle: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let icon_bg = if checked { p.accent } else { p.bg_elevated };
    let icon_fg = if checked { Color::WHITE } else { p.text_secondary };

    let icon_badge = container(icon(icon_kind, 16.0, icon_fg))
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(icon_bg)),
            border: Border {
                radius: 9.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let toggle_msg = on_toggle(!checked);
    let sw = toggler(checked)
        .size(18.0)
        .on_toggle(on_toggle)
        .style(toggler_style(p));

    let body = column![
        row![icon_badge, space::horizontal(), sw].align_y(Alignment::Center),
        space::vertical(),
        text(title)
            .size(13.0)
            .font(semibold_font())
            .color(p.text_primary),
        text(subtitle).size(11.0).color(p.text_muted),
    ]
    .spacing(3);

    button(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([12, 14]))
        .on_press(toggle_msg)
        .style(move |_, status| {
            let (bg, border_c) = match status {
                button::Status::Hovered => (
                    p.bg_bento_hover,
                    if checked { p.accent_border } else { p.border_strong },
                ),
                button::Status::Pressed => (p.bg_recessed, p.border_strong),
                _ => (
                    p.bg_bento,
                    if checked { p.accent_border } else { p.border_subtle },
                ),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.text_primary,
                border: Border {
                    color: border_c,
                    width: 1.0,
                    radius: 14.0.into(),
                },
                shadow: p.card_shadow(),
                snap: true,
            }
        })
        .into()
}

/// Top pill navigation dock centered in the frameless titlebar (replaces heavy sidebar).
pub fn top_pill_dock<'a, T: Copy + PartialEq + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    items: &[(T, &'a str)],
    active: T,
    on_select: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let mut r = row![].spacing(2).align_y(Alignment::Center);
    for &(id, label) in items {
        let is_active = id == active;
        let btn = button(
            text(label)
                .size(12.5)
                .font(if is_active {
                    semibold_font()
                } else {
                    Font::with_name("Segoe UI")
                }),
        )
        .padding(Padding::from([6, 12]))
        .on_press(on_select(id))
        .style(move |_, status| {
            let (bg, txt) = if is_active {
                (Some(Background::Color(p.accent)), p.text_on_accent)
            } else {
                match status {
                    button::Status::Hovered => (
                        Some(Background::Color(p.bg_elevated)),
                        p.text_primary,
                    ),
                    _ => (None, p.text_secondary),
                }
            };
            button::Style {
                background: bg,
                text_color: txt,
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                shadow: Shadow::default(),
                snap: true,
            }
        });
        r = r.push(btn);
    }

    container(r)
        .padding(3)
        .style(pill_track_style(p, 11.0))
        .into()
}

/// Tactile segmented bar (Input Methods, Sub-tabs, Performance tiers).
pub fn segmented_bar<'a, T: Copy + PartialEq + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    items: &[(T, &'a str)],
    active: T,
    on_select: impl Fn(T) -> Message,
    fill_width: bool,
) -> Element<'a, Message> {
    let mut r = row![].spacing(3).align_y(Alignment::Center);
    for &(id, label) in items {
        let is_active = id == active;
        let mut btn = button(
            container(
                text(label)
                    .size(12.0)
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
        .padding(Padding::from([6, 11]))
        .on_press(on_select(id))
        .style(move |_, status| {
            let (bg, txt) = if is_active {
                (Some(Background::Color(p.accent)), p.text_on_accent)
            } else {
                match status {
                    button::Status::Hovered => (
                        Some(Background::Color(p.bg_elevated)),
                        p.text_primary,
                    ),
                    _ => (None, p.text_secondary),
                }
            };
            button::Style {
                background: bg,
                text_color: txt,
                border: Border {
                    radius: 7.5.into(),
                    ..Border::default()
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

    let mut wrap = container(r).padding(3).style(pill_track_style(p, 10.0));
    if fill_width {
        wrap = wrap.width(Length::Fill);
    }
    wrap.into()
}

/// Grouped setting toggle row inside a Bento card.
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
            radius: 10.0.into(),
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
        PillTone::Neutral => (p.bg_elevated, p.border_subtle, p.text_secondary),
    };
    container(text(label.into()).size(11.0).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 8]))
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
        PillTone::Neutral => (p.bg_elevated, p.border_default, p.text_secondary),
    };
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([9, 12]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(fg),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
