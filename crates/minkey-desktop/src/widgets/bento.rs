use iced::widget::{button, column, container, mouse_area, row, space, text, toggler, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow};

use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, bento_container_style, colored_toggler_style, glass_fill, pill_track_style,
    toggler_style,
};
use crate::widgets::liquid_orb::{brand_emblem, liquid_glass_panel, luminous_icon_orb};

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

/// Core Liquid Glass card wrapper used across settings & detail views.
pub fn bento_card<'a, Message: 'static>(
    p: PaletteTokens,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    container(content)
        .padding(16)
        .style(bento_container_style(p))
}

/// True optical Top-Lit Cut-Glass card (Canvas Fresnel perimeter + GPU soft elevation shadow).
/// In Lite (`tiny-skia`) mode, renders directly as a single flat frosted container (zero Stack, zero Canvas, zero Shadow).
pub fn optical_glass_card<'a, Message: 'static>(
    p: PaletteTokens,
    radius: f32,
    padding: Padding,
    content: impl Into<Element<'a, Message>>,
) -> container::Container<'a, Message> {
    if p.is_lite {
        let rim = if p.is_dark {
            Color::from_rgba(0.88, 0.95, 1.0, 0.26)
        } else {
            p.border_glass
        };
        return container(content)
            .padding(padding)
            .style(move |_| container::Style {
                background: Some(glass_fill(p, p.bg_glass_top, p.bg_glass_bottom)),
                text_color: Some(p.text_primary),
                border: Border {
                    color: rim,
                    width: 1.0,
                    radius: radius.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            });
    }

    let inner = container(content)
        .padding(padding)
        .width(Length::Fill)
        .height(Length::Fill);

    container(liquid_glass_panel(p, radius, false, inner))
        .style(move |_| container::Style {
            shadow: p.card_shadow(),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

/// Concept A 1:1 Horizontal Liquid Glass Feature Card:
/// - Uniform silver-white top-lit Fresnel glass rim
/// - Silky GPU Gaussian SDF glow radiating from circular icon orb & glowing pill switch (ZERO rings!)
/// - Serene single-line typography matching Concept A demo!
pub fn glass_feature_tile<'a, Message: Clone + 'static>(
    p: PaletteTokens,
    icon_kind: IconKind,
    tint_color: Color,
    title: &'a str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let orb = luminous_icon_orb(icon_kind, tint_color, checked, p);
    let toggle_msg = on_toggle(!checked);
    let sw_widget = toggler(checked)
        .size(22.0)
        .on_toggle(on_toggle)
        .style(colored_toggler_style(p, tint_color));

    let sw_glow = if checked && !p.is_lite {
        Shadow {
            color: Color {
                a: if p.is_dark { 0.56 } else { 0.28 },
                ..tint_color
            },
            offset: iced::Vector::ZERO,
            blur_radius: 16.0,
        }
    } else {
        Shadow::default()
    };

    let sw = container(sw_widget).style(move |_| container::Style {
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        shadow: sw_glow,
        ..container::Style::default()
    });

    let body = row![
        orb,
        text(title)
            .size(14.5)
            .font(semibold_font())
            .color(p.text_primary)
            .width(Length::Fill),
        sw,
    ]
    .spacing(14)
    .align_y(Alignment::Center);

    let clickable = button(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([14, 18]))
        .on_press(toggle_msg)
        .style(move |_, status| {
            let bg = match status {
                button::Status::Hovered => Some(Background::Color(Color::from_rgba(
                    1.0,
                    1.0,
                    1.0,
                    if p.is_dark { 0.06 } else { 0.18 },
                ))),
                button::Status::Pressed => Some(Background::Color(Color::from_rgba(
                    0.0,
                    0.0,
                    0.0,
                    if p.is_dark { 0.08 } else { 0.04 },
                ))),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: p.text_primary,
                border: Border {
                    radius: 18.0.into(),
                    ..Border::default()
                },
                shadow: Shadow::default(),
                snap: true,
            }
        });

    optical_glass_card(p, 18.0, Padding::ZERO, clickable)
        .width(Length::Fill)
        .height(Length::Fixed(76.0))
        .into()
}

/// Concept A 1:1 Floating Left Frosted Glass Sidebar Rail (clean, serene, zero bottom clutter).
pub fn glass_nav_rail<'a, T: Copy + PartialEq + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    primary_items: &[(T, IconKind, &'a str)],
    bottom_item: (T, IconKind, &'a str),
    active: T,
    on_select: impl Fn(T) -> Message,
    on_drag: Message,
) -> Element<'a, Message> {
    let brand_header = mouse_area(
        row![
            brand_emblem(p, 30.0),
            text("MinKey")
                .size(17.5)
                .font(bold_font())
                .color(p.text_primary),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(on_drag.clone());

    let mut nav_col = column![].spacing(6).width(Length::Fill);
    for &(id, ic, label) in primary_items {
        nav_col = nav_col.push(nav_rail_item(p, id, ic, label, id == active, &on_select));
    }

    let (sys_id, sys_ic, sys_label) = bottom_item;
    let sys_btn = nav_rail_item(p, sys_id, sys_ic, sys_label, sys_id == active, &on_select);
    // Give the frameless drag spacer full width & height so dragging works anywhere on empty rail (`BUG-17`).
    let drag_fill = mouse_area(
        container(space::vertical())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_drag);

    let rail_col = column![
        container(brand_header).padding(Padding {
            top: 6.0,
            right: 4.0,
            bottom: 20.0,
            left: 6.0,
        }),
        nav_col,
        drag_fill,
        sys_btn,
    ]
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fill);

    if p.is_lite {
        let rim = if p.is_dark {
            Color::from_rgba(0.88, 0.95, 1.0, 0.26)
        } else {
            p.border_glass
        };
        return container(rail_col)
            .padding(Padding::from([14, 12]))
            .width(Length::Fixed(186.0))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(glass_fill(p, p.bg_rail_top, p.bg_rail_bottom)),
                text_color: Some(p.text_primary),
                border: Border {
                    color: rim,
                    width: 1.0,
                    radius: 18.0.into(),
                },
                shadow: Shadow::default(),
                snap: true,
            })
            .into();
    }

    let rail_inner = container(rail_col)
        .padding(Padding::from([14, 12]))
        .width(Length::Fill)
        .height(Length::Fill);

    container(liquid_glass_panel(p, 18.0, true, rail_inner))
        .width(Length::Fixed(186.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            shadow: p.rail_shadow(),
            border: Border {
                radius: 18.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn nav_rail_item<'a, T: Copy + 'static, Message: Clone + 'static>(
    p: PaletteTokens,
    id: T,
    ic: IconKind,
    label: &'a str,
    is_active: bool,
    on_select: &impl Fn(T) -> Message,
) -> Element<'a, Message> {
    let fg = if is_active {
        p.text_primary
    } else {
        p.text_secondary
    };
    let ic_color = if is_active {
        if p.is_dark { Color::WHITE } else { p.accent }
    } else {
        p.text_muted
    };

    let mut content = row![
        icon(ic, 16.0, ic_color),
        text(label)
            .size(13.5)
            .font(if is_active {
                semibold_font()
            } else {
                Font::with_name("Segoe UI")
            })
            .color(fg),
        space::horizontal(),
    ]
    .spacing(11)
    .align_y(Alignment::Center);

    if is_active {
        let dot_color = p.accent_glow;
        let dot = container(space::horizontal())
            .width(Length::Fixed(7.5))
            .height(Length::Fixed(7.5))
            .style(move |_| container::Style {
                background: Some(Background::Color(dot_color)),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                shadow: if p.is_lite {
                    Shadow::default()
                } else {
                    Shadow {
                        color: Color { a: 0.85, ..dot_color },
                        offset: iced::Vector::ZERO,
                        blur_radius: 8.0,
                    }
                },
                ..container::Style::default()
            });
        content = content.push(dot);
    }

    button(content)
        .width(Length::Fill)
        .padding(Padding::from([10, 13]))
        .on_press(on_select(id))
        .style(move |_, status| {
            let (bg, border_c) = if is_active {
                (
                    Some(glass_fill(p, p.bg_pill_active_top, p.bg_pill_active_bottom)),
                    p.border_glass_bright,
                )
            } else if matches!(status, button::Status::Hovered) {
                (
                    Some(glass_fill(p, p.bg_glass_top, p.bg_glass_bottom)),
                    p.border_subtle,
                )
            } else {
                (None, Color::TRANSPARENT)
            };
            button::Style {
                background: bg,
                text_color: fg,
                border: Border {
                    color: border_c,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                shadow: if is_active && !p.is_lite {
                    Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, if p.is_dark { 0.16 } else { 0.05 }),
                        offset: iced::Vector::new(0.0, 3.0),
                        blur_radius: 10.0,
                    }
                } else {
                    Shadow::default()
                },
                snap: true,
            }
        })
        .into()
}

/// Frosted Liquid Glass pill segmented bar (Telex | VNI | VIQR | Custom inside Hero card).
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
        .padding(Padding::from([6, 12]))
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

/// Grouped setting toggle row inside a Liquid Glass card.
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
                    radius: 8.0.into(),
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
