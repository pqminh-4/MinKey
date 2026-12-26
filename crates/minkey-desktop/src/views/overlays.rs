use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, space, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minkey_core::InputMethod;

use crate::app::{
    COMMAND_PALETTE_INPUT_ID, Message, MinKeyApp, NavTab, SystemSubTab, ToastTone,
};
use crate::i18n::tr;
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, ghost_button_style, primary_button_style, recessed_container_style,
    scrollable_style, secondary_button_style, text_input_style,
};
use crate::updater::GITHUB_RELEASES_URL;
use crate::widgets::bento::{PillTone, banner, bold_font, semibold_font, status_pill};

/* ============================================================================
   Shared Command Palette Item Catalog (used by both view & keyboard Up/Down/Enter)
   ============================================================================ */

pub fn filtered_palette_commands(
    query: &str,
    is_vi: bool,
) -> Vec<(&'static str, &'static str, Message)> {
    let q = query.trim().to_ascii_lowercase();
    let all_commands: Vec<(&'static str, &'static str, Message)> = vec![
        (
            tr(
                is_vi,
                "Chuyển nhanh Tiếng Việt / Tiếng Anh",
                "Toggle Vietnamese / English input",
            ),
            "VI / EN",
            Message::ToggleVietnamese,
        ),
        (
            tr(
                is_vi,
                "Đổi ngôn ngữ giao diện (Tiếng Việt / English)",
                "Switch UI language (Vietnamese / English)",
            ),
            tr(is_vi, "Ngôn ngữ", "Language"),
            Message::ToggleLanguage,
        ),
        (
            tr(
                is_vi,
                "Chuyển mã nhanh Clipboard (tự nhận diện bảng mã)",
                "Quick-Convert Clipboard (auto-detect charset)",
            ),
            "Clipboard",
            Message::QuickConvertClipboardNow,
        ),
        (
            tr(
                is_vi,
                "Bật chế độ Siêu nhẹ (Lite — 0 MB VRAM)",
                "Switch to Ultra-Light Mode (Lite — 0 MB VRAM)",
            ),
            tr(is_vi, "Hiệu năng", "Performance"),
            Message::SetPerformanceMode("lite".to_string()),
        ),
        (
            tr(
                is_vi,
                "Bật chế độ Đẹp đầy đủ (Quality GPU)",
                "Switch to Full Quality Mode (GPU + Glass)",
            ),
            tr(is_vi, "Hiệu năng", "Performance"),
            Message::SetPerformanceMode("quality".to_string()),
        ),
        (
            tr(
                is_vi,
                "Chuyển giao diện Sáng / Tối / Theo Windows",
                "Cycle theme: Dark / Light / System",
            ),
            tr(is_vi, "Giao diện", "Theme"),
            Message::ToggleTheme,
        ),
        (
            tr(is_vi, "Chọn kiểu gõ Telex", "Switch input method to Telex"),
            tr(is_vi, "Bộ gõ", "Engine"),
            Message::SetInputMethod(InputMethod::Telex),
        ),
        (
            tr(
                is_vi,
                "Chọn kiểu gõ Simple Telex",
                "Switch input method to Simple Telex",
            ),
            tr(is_vi, "Bộ gõ", "Engine"),
            Message::SetInputMethod(InputMethod::SimpleTelex),
        ),
        (
            tr(is_vi, "Chọn kiểu gõ VNI", "Switch input method to VNI"),
            tr(is_vi, "Bộ gõ", "Engine"),
            Message::SetInputMethod(InputMethod::Vni),
        ),
        (
            tr(is_vi, "Mở AI Command Bar", "Open AI Command Bar"),
            "AI",
            Message::OpenAiBar,
        ),
        (
            tr(
                is_vi,
                "Làm mới Keyboard Hook (Khắc phục kẹt phím)",
                "Reinstall Keyboard Hook (Fix stuck keys)",
            ),
            tr(is_vi, "Hệ thống", "System"),
            Message::ReinstallHook,
        ),
        (
            tr(is_vi, "Mở tab Điều khiển", "Open Control tab"),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectTab(NavTab::Control),
        ),
        (
            tr(is_vi, "Mở tab Bộ gõ chi tiết", "Open Engine tab"),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectTab(NavTab::Engine),
        ),
        (
            tr(
                is_vi,
                "Mở tab Ứng dụng (Smart Per-App)",
                "Open Apps tab (Smart Per-App)",
            ),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectTab(NavTab::Apps),
        ),
        (
            tr(
                is_vi,
                "Mở tab Gõ tắt (Dynamic Snippets)",
                "Open Snippets tab (Dynamic Snippets)",
            ),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectTab(NavTab::Snippets),
        ),
        (
            tr(is_vi, "Mở tab AI Inline Assistant", "Open AI Inline Assistant tab"),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectTab(NavTab::Ai),
        ),
        (
            tr(
                is_vi,
                "Mở tab Chuyển mã & Hồ sơ",
                "Open Convert & Profiles sub-tab",
            ),
            tr(is_vi, "Điều hướng", "Navigate"),
            Message::SelectSystemSubTab(SystemSubTab::ConvertProfiles),
        ),
        (
            tr(is_vi, "Kiểm tra cập nhật MinKey", "Check for MinKey updates"),
            tr(is_vi, "Cập nhật", "Update"),
            Message::CheckUpdatesNow(true),
        ),
        (
            tr(is_vi, "Thoát hẳn MinKey", "Quit MinKey completely"),
            tr(is_vi, "Hệ thống", "System"),
            Message::QuitApp,
        ),
    ];

    if q.is_empty() {
        return all_commands;
    }

    all_commands
        .into_iter()
        .filter(|(title, tag, _)| {
            title.to_ascii_lowercase().contains(&q) || tag.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/* ============================================================================
   Command Palette Overlay (`Ctrl + K`)
   ============================================================================ */

pub fn command_palette_modal<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
    let commands = filtered_palette_commands(&app.command_query, is_vi);
    let selected_idx = if commands.is_empty() {
        0
    } else {
        app.command_selected_idx.min(commands.len() - 1)
    };

    let mut items_col = column![].spacing(4).width(Length::Fill);
    for (idx, (title, tag, msg)) in commands.iter().enumerate() {
        let is_selected = idx == selected_idx;
        let run_msg = Message::RunPaletteCommand(Box::new(msg.clone()));
        let row_content = row![
            text(*title)
                .size(12.5)
                .font(if is_selected {
                    semibold_font()
                } else {
                    iced::Font::with_name("Inter")
                })
                .color(if is_selected {
                    p.accent_text
                } else {
                    p.text_primary
                }),
            space::horizontal(),
            status_pill(
                p,
                if is_selected {
                    PillTone::Accent
                } else {
                    PillTone::Neutral
                },
                *tag,
            ),
        ]
        .align_y(Alignment::Center);

        let btn = button(row_content)
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .on_press(run_msg)
            .style(move |_, status| {
                let (bg, border_c) = if is_selected {
                    (Some(Background::Color(p.accent_soft)), p.accent_border)
                } else if matches!(status, button::Status::Hovered) {
                    (Some(Background::Color(p.bg_bento_hover)), p.border_subtle)
                } else {
                    (None, Color::TRANSPARENT)
                };
                button::Style {
                    background: bg,
                    text_color: p.text_primary,
                    border: Border {
                        color: border_c,
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                }
            });
        items_col = items_col.push(btn);
    }

    if commands.is_empty() {
        items_col = items_col.push(
            container(
                text(tr(
                    is_vi,
                    "Không tìm thấy lệnh phù hợp.",
                    "No matching commands found.",
                ))
                .size(12.0)
                .color(p.text_muted),
            )
            .width(Length::Fill)
            .padding(16)
            .align_x(Alignment::Center),
        );
    }

    let modal_card = container(
        column![
            row![
                icon(IconKind::Search, 15.0, p.accent_text),
                text_input(
                    tr(
                        is_vi,
                        "Gõ lệnh nhanh (↑↓ chọn, Enter chạy, Esc đóng)...",
                        "Type a command (↑↓ select, Enter run, Esc close)...",
                    ),
                    &app.command_query,
                )
                .id(iced::widget::Id::new(COMMAND_PALETTE_INPUT_ID))
                .on_input(Message::CommandQueryChanged)
                .on_submit(Message::CommandPaletteConfirm)
                .size(13.0)
                .padding(Padding::from([7, 10]))
                .width(Length::Fill)
                .style(text_input_style(p, 8.0)),
                button(text("Esc").size(11.0))
                    .padding(Padding::from([5, 8]))
                    .on_press(Message::CloseOverlays)
                    .style(secondary_button_style(p, 6.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            scrollable(items_col)
                .width(Length::Fill)
                .height(Length::Fixed(270.0))
                .style(scrollable_style(p)),
        ]
        .spacing(10),
    )
    .width(Length::Fixed(500.0))
    .padding(14)
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_overlay)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_strong,
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: p.popover_shadow(),
        snap: true,
    });

    backdrop_wrap(p, modal_card.into(), true)
}

/* ============================================================================
   Signed OTA Update Modal
   ============================================================================ */

pub fn update_modal<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
    let Some(info) = &app.available_update else {
        return space::horizontal().into();
    };

    let mut content = column![
        row![
            icon(IconKind::Update, 18.0, p.ok),
            text(format!(
                "{} v{}",
                tr(is_vi, "Có bản cập nhật mới MinKey", "MinKey update available"),
                info.latest_version
            ))
            .size(15.0)
            .font(bold_font())
            .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                PillTone::Ok,
                if info.is_portable {
                    "Portable · Ed25519"
                } else {
                    "Installer · Ed25519"
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(format!(
            "{}: v{}  →  {}: v{}",
            tr(is_vi, "Phiên bản hiện tại", "Current"),
            info.current_version,
            tr(is_vi, "Mới", "Latest"),
            info.latest_version
        ))
        .size(12.0)
        .color(p.text_secondary),
        container(
            scrollable(
                text(info.release_notes.as_str())
                    .size(12.0)
                    .color(p.text_primary),
            )
            .width(Length::Fill)
            .height(Length::Fixed(165.0))
            .style(scrollable_style(p)),
        )
        .width(Length::Fill)
        .padding(10)
        .style(recessed_container_style(p, 10.0)),
    ]
    .spacing(10);

    if let Some(prog) = &app.update_progress {
        let pct = prog.percent.clamp(0.0, 100.0);
        let status_label = prog.message.clone().unwrap_or_else(|| {
            if let Some(total) = prog.total_bytes {
                let dl_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                let tot_mb = total as f64 / (1024.0 * 1024.0);
                format!(
                    "{}: {dl_mb:.1} / {tot_mb:.1} MB ({pct:.0}%)",
                    tr(is_vi, "Đang tải", "Downloading")
                )
            } else {
                let dl_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                if dl_mb > 0.05 {
                    format!("{}: {dl_mb:.1} MB...", tr(is_vi, "Đang tải", "Downloading"))
                } else {
                    tr(
                        is_vi,
                        "Đang xử lý gói cập nhật...",
                        "Processing update package...",
                    )
                    .to_string()
                }
            }
        });

        // Proportional progress bar (never overflows modal padding — `BUG-28`).
        let fill_portion = if prog.total_bytes.is_none() && pct < 1.0 {
            100u16
        } else {
            (pct.round() as u16).clamp(2, 100)
        };
        let rest_portion = 100u16.saturating_sub(fill_portion);
        let bar_color = if prog.total_bytes.is_none() && pct < 1.0 {
            p.accent_light
        } else {
            p.accent
        };

        let mut bar_row = row![
            container(space::horizontal())
                .width(Length::FillPortion(fill_portion))
                .height(Length::Fixed(7.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(bar_color)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        ]
        .width(Length::Fill);

        if rest_portion > 0 {
            bar_row = bar_row.push(space::horizontal().width(Length::FillPortion(rest_portion)));
        }

        let track = container(bar_row)
            .width(Length::Fill)
            .height(Length::Fixed(7.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_recessed)),
                border: Border {
                    radius: 999.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });

        content = content.push(
            column![
                text(status_label)
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.accent_text),
                track,
            ]
            .spacing(5),
        );
    }

    if let Some(err) = &app.update_error {
        content = content.push(banner(
            p,
            PillTone::Err,
            row![
                text(err.as_str())
                    .size(11.5)
                    .color(p.err)
                    .width(Length::Fill),
                button(
                    text(tr(
                        is_vi,
                        "Tải thủ công trên GitHub",
                        "Download manually on GitHub",
                    ))
                    .size(11.0)
                    .font(semibold_font()),
                )
                .padding(Padding::from([5, 9]))
                .on_press(Message::OpenExternalUrl(GITHUB_RELEASES_URL.to_string()))
                .style(secondary_button_style(p, 7.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ));
    }

    content = content.push(
        row![
            button(text(tr(is_vi, "Bỏ qua bản này", "Skip this version")).size(11.5))
                .padding(Padding::from([7, 11]))
                .on_press_maybe((!app.update_installing).then_some(Message::SkipUpdateVersion))
                .style(ghost_button_style(p, 8.0)),
            space::horizontal(),
            button(text(tr(is_vi, "Để sau", "Later")).size(12.0))
                .padding(Padding::from([7, 12]))
                .on_press_maybe((!app.update_installing).then_some(Message::CloseOverlays))
                .style(secondary_button_style(p, 8.0)),
            button(
                text(if app.update_installing {
                    tr(is_vi, "Đang cập nhật...", "Updating...")
                } else {
                    tr(is_vi, "Cập nhật ngay", "Update Now")
                })
                .size(12.0)
                .font(semibold_font()),
            )
            .padding(Padding::from([7, 14]))
            .on_press_maybe((!app.update_installing).then_some(Message::StartUpdateInstall))
            .style(primary_button_style(p, 8.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    let modal_card = container(content)
        .width(Length::Fixed(480.0))
        .padding(16)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_overlay)),
            text_color: Some(p.text_primary),
            border: Border {
                color: p.border_strong,
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: p.popover_shadow(),
            snap: true,
        });

    backdrop_wrap(p, modal_card.into(), !app.update_installing)
}

/* ============================================================================
   Floating Bottom Toast Banner (never pushes window controls off-screen — `BUG-19`)
   ============================================================================ */

pub fn floating_toast_overlay<'a>(
    tone: ToastTone,
    msg: &'a str,
    p: PaletteTokens,
) -> Element<'a, Message> {
    let (accent_c, border_c) = match tone {
        ToastTone::Ok => (p.ok, p.ok_border),
        ToastTone::Warn => (p.warn, p.warn_border),
        ToastTone::Err => (p.err, p.err_border),
        ToastTone::Info => (p.accent_text, p.accent_border),
    };

    let dot = container(space::horizontal())
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(accent_c)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let pill = container(
        row![
            dot,
            text(msg)
                .size(12.0)
                .font(semibold_font())
                .color(p.text_primary),
            button(icon(IconKind::Close, 12.0, p.text_secondary))
                .padding(Padding::from([3, 5]))
                .on_press(Message::DismissToast)
                .style(ghost_button_style(p, 6.0)),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .max_width(560.0)
    .padding(Padding::from([8, 13]))
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_overlay)),
        text_color: Some(p.text_primary),
        border: Border {
            color: border_c,
            width: 1.0,
            radius: 999.0.into(),
        },
        shadow: p.popover_shadow(),
        snap: true,
    });

    container(opaque(pill))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .padding(Padding {
            top: 0.0,
            right: 24.0,
            bottom: 22.0,
            left: 24.0,
        })
        .into()
}

fn backdrop_wrap<'a>(
    p: PaletteTokens,
    modal: Element<'a, Message>,
    allow_close: bool,
) -> Element<'a, Message> {
    let dim = if p.is_dark {
        Color::from_rgba(0.0, 0.0, 0.0, 0.56)
    } else {
        Color::from_rgba(15.0 / 255.0, 23.0 / 255.0, 42.0 / 255.0, 0.32)
    };

    let inner = container(opaque(mouse_area(modal).on_press(Message::NoOp)))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(dim)),
            ..container::Style::default()
        });

    let area = if allow_close {
        mouse_area(inner).on_press(Message::CloseOverlays)
    } else {
        mouse_area(inner).on_press(Message::NoOp)
    };

    // `opaque(...)` blocks hover, scroll, and clicks from leaking to the background page (`BUG-17`).
    opaque(area)
}
