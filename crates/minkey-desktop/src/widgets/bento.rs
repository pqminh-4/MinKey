use iced::widget::{button, column, container, row, space, text, toggler, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};

use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, bento_container_style, colored_toggler_style, pill_track_style, satin_vertical,
    toggler_style,
};
use crate::widgets::liquid_orb::luminous_icon_orb;

pub fn ui_font() -> Font {
    Font::with_name("Inter")
}

pub fn semibold_font() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..Font::with_name("Inter")
    }
}

pub fn bold_font() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::with_name("Be Vietnam Pro")
    }
}

pub fn mono_font() -> Font {
    Font::with_name("JetBrains Mono")
}

/// 1px top specular catchlight hairline for translucent glass cards (skipped in Lite mode).
fn top_specular_hairline<'a, Message: 'static>(
    p: PaletteTokens,
    radius: f32,
) -> Element<'a, Message> {
    let peak = p.border_glass_bright;
    let edge = Color { a: 0.0, ..peak };
    let inset = (radius * 0.85).max(8.0);
    container(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |_| container::Style {
                background: Some(Background::Gradient(iced::Gradient::Linear(
                    iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
                        .add_stop(0.0, edge)
                        .add_stop(0.18, peak)
                        .add_stop(0.82, peak)
                        .add_stop(1.0, edge),
                ))),
                ..container::Style::default()
            }),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 0.0,
        right: inset,
        bottom: 0.0,
        left: inset,
    })
    .into()
}

/// Crisp surface card container with 1px top specular hairline (opaque flat surface in Lite mode).
pub fn bento_card<'a, Message: 'static>(
    p: PaletteTokens,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    if p.is_lite {
        return container(content)
            .padding(15)
            .style(bento_container_style(p));
    }

    let inner = column![
        top_specular_hairline(p, 12.0),
        container(content)
            .width(Length::Fill)
            .padding(Padding {
                top: 14.0,
                right: 15.0,
                bottom: 15.0,
                left: 15.0,
            }),
    ]
    .width(Length::Fill);

    container(inner).style(bento_container_style(p))
}

/// Airy frosted studio card with 1px top specular hairline (auto-switches to crisp solid surface in Lite mode).
pub fn optical_glass_card<'a, Message: 'static>(
    p: PaletteTokens,
    radius: f32,
    padding: Padding,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    let card_style = move |_: &iced::Theme| container::Style {
        background: Some(if p.is_lite {
            Background::Color(p.bg_glass_top)
        } else {
            satin_vertical(p.bg_glass_top, p.bg_glass_bottom)
        }),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: radius.into(),
        },
        shadow: p.card_shadow(),
        snap: true,
    };

    if p.is_lite {
        return container(content).padding(padding).style(card_style);
    }

    let adjusted = Padding {
        top: (padding.top - 1.0).max(0.0),
        right: padding.right,
        bottom: padding.bottom,
        left: padding.left,
    };
    let inner = column![
        top_specular_hairline(p, radius),
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(adjusted),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    container(inner).style(card_style)
}

/// Calm precision toggle card (semantic icon tile + label + flat switch + 1px top specular hairline).
pub fn glass_feature_tile<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    icon_kind: IconKind,
    tint_color: Color,
    title: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let icon_tile = luminous_icon_orb(icon_kind, tint_color, checked, p);
    let toggle_msg = on_toggle(!checked);
    let sw = toggler(checked)
        .size(20.0)
        .on_toggle(on_toggle)
        .style(colored_toggler_style(p, tint_color));

    let body = row![
        icon_tile,
        text(title)
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary)
            .width(Length::Fill),
        sw,
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let tile_content: Element<'a, Message> = if p.is_lite {
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([12, 15]))
            .align_y(Alignment::Center)
            .into()
    } else {
        column![
            top_specular_hairline(p, 12.0),
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 11.0,
                    right: 15.0,
                    bottom: 12.0,
                    left: 15.0,
                })
                .align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

    let clickable = button(tile_content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0)
        .on_press(toggle_msg)
        .style(move |_, status| {
            let (bg, border_c) = match status {
                button::Status::Hovered => (
                    if p.is_lite {
                        Background::Color(p.bg_glass_hover_top)
                    } else {
                        satin_vertical(p.bg_glass_hover_top, p.bg_glass_hover_bottom)
                    },
                    p.border_strong,
                ),
                button::Status::Pressed => (Background::Color(p.bg_recessed), p.border_strong),
                _ => (
                    if p.is_lite {
                        Background::Color(p.bg_glass_top)
                    } else {
                        satin_vertical(p.bg_glass_top, p.bg_glass_bottom)
                    },
                    p.border_subtle,
                ),
            };
            button::Style {
                background: Some(bg),
                text_color: p.text_primary,
                border: Border {
                    color: border_c,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                shadow: p.card_shadow(),
                snap: true,
            }
        });

    container(clickable)
        .width(Length::Fill)
        .height(Length::Fixed(62.0))
        .into()
}

/// Compact Top Segmented Navigation (distinct precision-utility layout — zero heavy left sidebar!).
pub fn top_nav_tabs<'a, T: Copy + PartialEq + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    items: &[(T, IconKind, &'a str)],
    active: T,
    on_select: impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let mut tabs = row![].spacing(2).align_y(Alignment::Center);
    for &(id, ic, label) in items {
        let is_active = id == active;
        let fg = if is_active {
            p.text_primary
        } else {
            p.text_secondary
        };
        let ic_color = if is_active {
            p.accent_text
        } else {
            p.text_muted
        };

        let btn = button(
            row![
                icon(ic, 13.5, ic_color),
                text(label)
                    .size(12.0)
                    .font(if is_active { semibold_font() } else { ui_font() })
                    .color(fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([5, 9]))
        .on_press(on_select(id))
        .style(move |_, status| {
            let (bg, border_c) = if is_active {
                (Some(Background::Color(p.bg_pill_active_top)), p.border_default)
            } else if matches!(status, button::Status::Hovered) {
                (Some(Background::Color(p.bg_glass_hover_top)), Color::TRANSPARENT)
            } else {
                (None, Color::TRANSPARENT)
            };
            button::Style {
                background: bg,
                text_color: fg,
                border: Border {
                    color: border_c,
                    width: if is_active { 1.0 } else { 0.0 },
                    radius: 7.0.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        });
        tabs = tabs.push(btn);
    }

    container(tabs)
        .padding(3)
        .style(pill_track_style(p, 9.0))
        .into()
}

/// Clean segmented pill selector (Telex | VNI | VIQR | Custom, System SubTabs).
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
                    .size(12.0)
                    .font(if is_active { semibold_font() } else { ui_font() }),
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
                    Some(Background::Color(p.bg_pill_active_top)),
                    p.border_default,
                    p.text_primary,
                )
            } else {
                match status {
                    button::Status::Hovered => (
                        Some(Background::Color(p.bg_glass_hover_top)),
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
                    radius: 7.0.into(),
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

    let mut wrap = container(r).padding(3).style(pill_track_style(p, 9.0));
    if fill_width {
        wrap = wrap.width(Length::Fill);
    }
    wrap.into()
}

/// Clean macOS / Linear style grouped preference row.
pub fn switch_row<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    label: &'a str,
    description: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let sw = toggler(checked)
        .size(18.5)
        .on_toggle(on_toggle)
        .style(toggler_style(p));

    container(
        row![
            column![
                text(label)
                    .size(12.5)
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
    .padding(Padding::from([10, 13]))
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
        PillTone::Neutral => (p.bg_recessed, p.border_subtle, p.text_secondary),
    };
    container(text(label.into()).size(11.0).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 8]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

pub fn tip<'a, Message: 'static>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    p: PaletteTokens,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(label).size(11.0).color(p.text_primary))
            .padding(Padding::from([5, 9]))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_overlay)),
                text_color: Some(p.text_primary),
                border: Border {
                    color: p.border_strong,
                    width: 1.0,
                    radius: 7.0.into(),
                },
                shadow: p.popover_shadow(),
                snap: true,
            }),
        tooltip::Position::Bottom,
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
        PillTone::Neutral => (p.bg_recessed, p.border_subtle, p.text_secondary),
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
