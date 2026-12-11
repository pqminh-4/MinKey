use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minkey_core::InputMethod;

use crate::app::{Message, MinKeyApp, NavTab, SystemSubTab};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, ghost_button_style, primary_button_style, recessed_container_style,
    scrollable_style, secondary_button_style, text_input_style,
};
use crate::widgets::bento::{PillTone, banner, bold_font, semibold_font, status_pill};

/* ============================================================================
   Command Palette Overlay (`Ctrl + K`)
   ============================================================================ */

pub fn command_palette_modal<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let q = app.command_query.trim().to_ascii_lowercase();

    let all_commands: Vec<(&'static str, &'static str, Message)> = vec![
        (
            "Chuyển nhanh Tiếng Việt / Tiếng Anh",
            "VI / EN",
            Message::ToggleVietnamese,
        ),
        (
            "Bật chế độ Siêu nhẹ (Lite — 0 MB VRAM)",
            "Hiệu năng",
            Message::SetPerformanceMode("lite".to_string()),
        ),
        (
            "Bật chế độ Đẹp đầy đủ (Quality GPU)",
            "Hiệu năng",
            Message::SetPerformanceMode("quality".to_string()),
        ),
        (
            "Chuyển giao diện Sáng / Tối",
            "Giao diện",
            Message::ToggleTheme,
        ),
        (
            "Chọn kiểu gõ Telex",
            "Bộ gõ",
            Message::SetInputMethod(InputMethod::Telex),
        ),
        (
            "Chọn kiểu gõ VNI",
            "Bộ gõ",
            Message::SetInputMethod(InputMethod::Vni),
        ),
        (
            "Mở AI Command Bar (Ctrl+Shift+Space)",
            "AI",
            Message::OpenAiBar,
        ),
        (
            "Làm mới Keyboard Hook (Khắc phục kẹt phím)",
            "Hệ thống",
            Message::ReinstallHook,
        ),
        (
            "Mở tab Điều khiển",
            "Điều hướng",
            Message::SelectTab(NavTab::Control),
        ),
        (
            "Mở tab Bộ gõ chi tiết",
            "Điều hướng",
            Message::SelectTab(NavTab::Engine),
        ),
        (
            "Mở tab Ứng dụng (Smart Per-App)",
            "Điều hướng",
            Message::SelectTab(NavTab::Apps),
        ),
        (
            "Mở tab Gõ tắt (Dynamic Snippets)",
            "Điều hướng",
            Message::SelectTab(NavTab::Snippets),
        ),
        (
            "Mở tab AI Inline Assistant",
            "Điều hướng",
            Message::SelectTab(NavTab::Ai),
        ),
        (
            "Mở tab Chuyển mã & Hồ sơ",
            "Điều hướng",
            Message::SelectSystemSubTab(SystemSubTab::ConvertProfiles),
        ),
        (
            "Kiểm tra cập nhật MinKey",
            "Cập nhật",
            Message::CheckUpdatesNow(true),
        ),
        (
            "Thoát hẳn MinKey",
            "Hệ thống",
            Message::QuitApp,
        ),
    ];

    let mut items_col = column![].spacing(4).width(Length::Fill);
    let mut matched = 0usize;
    for (title, tag, msg) in all_commands {
        if !q.is_empty()
            && !title.to_ascii_lowercase().contains(&q)
            && !tag.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        matched += 1;
        items_col = items_col.push(
            button(
                row![
                    text(title).size(12.5).color(p.text_primary),
                    space::horizontal(),
                    status_pill(p, PillTone::Neutral, tag),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .on_press(msg)
            .style(ghost_button_style(p, 8.0)),
        );
    }

    if matched == 0 {
        items_col = items_col.push(
            container(
                text("Không tìm thấy lệnh phù hợp.")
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
                text_input("Gõ lệnh nhanh (vd: nhẹ, telex, ai, hook)...", &app.command_query)
                    .on_input(Message::CommandQueryChanged)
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
    .width(Length::Fixed(480.0))
    .padding(14)
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_overlay)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_glass_bright,
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: p.popover_shadow(),
        snap: true,
    });

    backdrop_wrap(p, modal_card.into())
}

/* ============================================================================
   Signed OTA Update Modal
   ============================================================================ */

pub fn update_modal<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let Some(info) = &app.available_update else {
        return space::horizontal().into();
    };

    let mut content = column![
        row![
            icon(IconKind::Update, 18.0, p.ok),
            text(format!("Có bản cập nhật mới MinKey v{}", info.latest_version))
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
            "Phiên bản hiện tại: v{}  →  Mới: v{}",
            info.current_version, info.latest_version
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
        let fill_w = (pct * 4.4).max(4.0);
        let status_label = prog.message.clone().unwrap_or_else(|| {
            if let Some(total) = prog.total_bytes {
                let dl_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                let tot_mb = total as f64 / (1024.0 * 1024.0);
                format!("Đang tải: {dl_mb:.1} / {tot_mb:.1} MB ({pct:.0}%)")
            } else {
                format!("Đang xử lý ({pct:.0}%)...")
            }
        });
        let track = container(
            container(space::horizontal())
                .width(Length::Fixed(fill_w))
                .height(Length::Fixed(7.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(p.accent)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }),
        )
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
            text(err.as_str()).size(11.5).color(p.err),
        ));
    }

    content = content.push(
        row![
            button(text("Bỏ qua bản này").size(11.5))
                .padding(Padding::from([7, 11]))
                .on_press_maybe((!app.update_installing).then_some(Message::SkipUpdateVersion))
                .style(ghost_button_style(p, 8.0)),
            space::horizontal(),
            button(text("Để sau").size(12.0))
                .padding(Padding::from([7, 12]))
                .on_press_maybe((!app.update_installing).then_some(Message::CloseOverlays))
                .style(secondary_button_style(p, 8.0)),
            button(
                text(if app.update_installing {
                    "Đang cập nhật..."
                } else {
                    "Cập nhật ngay"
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

    backdrop_wrap(p, modal_card.into())
}

fn backdrop_wrap<'a>(p: PaletteTokens, modal: Element<'a, Message>) -> Element<'a, Message> {
    let dim = if p.is_dark {
        Color::from_rgba(0.0, 0.0, 0.0, 0.56)
    } else {
        Color::from_rgba(15.0 / 255.0, 23.0 / 255.0, 42.0 / 255.0, 0.32)
    };

    mouse_area(
        container(mouse_area(modal).on_press(Message::NoOp))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(dim)),
                ..container::Style::default()
            }),
    )
    .on_press(Message::CloseOverlays)
    .into()
}
