use iced::widget::{
    button, column, container, image as iced_image, mouse_area, row, scrollable, space, stack,
    text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, window};
use minkey_ai::AiQuickAction;

use crate::app::{Message, MinKeyApp, provider_display_name};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, close_window_button_style, primary_button_style, recessed_container_style,
    scrollable_style, secondary_button_style, text_input_style,
};
use crate::widgets::bento::{PillTone, banner, bold_font, semibold_font, status_pill};

const BAR_PROVIDERS: [(&str, &str); 5] = [
    ("gemini_web", "Gemini Web"),
    ("chatgpt_web", "ChatGPT Web"),
    ("gemini_cli", "Agy CLI"),
    ("gemini", "Gemini API"),
    ("ollama", "Ollama"),
];

pub fn view<'a>(app: &'a MinKeyApp, id: window::Id, p: PaletteTokens) -> Element<'a, Message> {
    let active_prov = app.active_profile().ai.provider.as_str();

    // 1. Draggable Floating Header
    let mut prov_pills = row![].spacing(4).align_y(Alignment::Center);
    for (pid, label) in BAR_PROVIDERS {
        let active = active_prov == pid;
        prov_pills = prov_pills.push(
            button(text(label).size(10.5).font(if active {
                semibold_font()
            } else {
                iced::Font::with_name("Segoe UI")
            }))
            .padding(Padding::from([3, 7]))
            .on_press(Message::SetAiProvider(pid.to_string()))
            .style(move |_, status| {
                let (bg, fg) = if active {
                    (Some(Background::Color(p.accent)), p.text_on_accent)
                } else if matches!(status, button::Status::Hovered) {
                    (Some(Background::Color(p.bg_elevated)), p.text_primary)
                } else {
                    (Some(Background::Color(p.bg_recessed)), p.text_secondary)
                };
                button::Style {
                    background: bg,
                    text_color: fg,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            }),
        );
    }

    let header_drag = mouse_area(
        row![
            icon(IconKind::Sparkles, 14.0, p.accent_text),
            text("MinKey AI")
                .size(13.0)
                .font(bold_font())
                .color(p.text_primary),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::DragWindow(id));

    let header = container(
        row![
            header_drag,
            mouse_area(space::horizontal()).on_press(Message::DragWindow(id)),
            prov_pills,
            button(icon(IconKind::Close, 13.0, p.text_secondary))
                .padding(Padding::from([4, 6]))
                .on_press(Message::CloseAiBar)
                .style(close_window_button_style(p)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([9, 12]))
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_topbar)),
        ..container::Style::default()
    });

    // 2. Source Text + Custom Prompt
    let source_input = text_input(
        if app.ai_bar_has_selection {
            "Văn bản đã bôi đen..."
        } else {
            "Nhập hoặc dán văn bản cần xử lý..."
        },
        &app.ai_bar_source_text,
    )
    .on_input(Message::AiBarSourceChanged)
    .size(12.5)
    .padding(Padding::from([8, 10]))
    .width(Length::Fill)
    .style(text_input_style(p, 9.0));

    let custom_row = row![
        text_input(
            "Yêu cầu tuỳ chỉnh (vd: viết email từ chối lịch sự)...",
            &app.ai_bar_custom_prompt,
        )
        .on_input(Message::AiBarCustomPromptChanged)
        .on_submit(Message::AiBarRunCustom)
        .size(12.5)
        .padding(Padding::from([7, 10]))
        .width(Length::Fill)
        .style(text_input_style(p, 9.0)),
        button(
            text(if app.ai_bar_busy { "Đang xử lý..." } else { "Gửi" })
                .size(12.0)
                .font(semibold_font()),
        )
        .padding(Padding::from([7, 14]))
        .on_press_maybe((!app.ai_bar_busy).then_some(Message::AiBarRunCustom))
        .style(primary_button_style(p, 9.0)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // 3. 2x2 Quick Action Buttons with Keycap Badges (1-4)
    let quick_grid = column![
        row![
            quick_action_btn(
                p,
                "1",
                "Sửa dấu & Chính tả",
                app.ai_bar_busy,
                AiQuickAction::RestoreAccentsAndFix,
            ),
            quick_action_btn(
                p,
                "2",
                "Dịch Việt ↔ Anh",
                app.ai_bar_busy,
                AiQuickAction::TranslateBilingual,
            ),
        ]
        .spacing(8),
        row![
            quick_action_btn(
                p,
                "3",
                "Văn phong Chuyên nghiệp",
                app.ai_bar_busy,
                AiQuickAction::RewriteProfessional,
            ),
            quick_action_btn(
                p,
                "4",
                "Viết gọn súc tích",
                app.ai_bar_busy,
                AiQuickAction::RewriteConcise,
            ),
        ]
        .spacing(8),
    ]
    .spacing(8);

    // 4. Dynamic Output / Web Handoff / Error / Status Area
    let mut body_col = column![source_input, custom_row, quick_grid]
        .spacing(9)
        .width(Length::Fill)
        .height(Length::Fill);

    if let Some(err) = &app.ai_bar_error {
        body_col = body_col.push(banner(
            p,
            PillTone::Err,
            text(err.as_str()).size(11.5).color(p.err),
        ));
    }

    if app.ai_bar_busy {
        body_col = body_col.push(
            container(
                row![
                    icon(IconKind::Sparkles, 14.0, p.accent_text),
                    text(format!(
                        "Đang gọi {} xử lý văn bản...",
                        provider_display_name(active_prov)
                    ))
                    .size(12.5)
                    .color(p.text_secondary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(recessed_container_style(p, 10.0)),
        );
    } else if let Some(web_name) = &app.ai_bar_web_handoff {
        body_col = body_col.push(
            container(
                column![
                    row![
                        status_pill(p, PillTone::Ok, format!("Đã mở {web_name}")),
                        text("Prompt đã được copy sẵn vào Clipboard")
                            .size(11.5)
                            .color(p.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text("Dán (Ctrl+V) vào trình duyệt nếu cần, sao chép câu trả lời từ AI, rồi nhấn nút bên dưới để thay thế ngay vào ứng dụng gốc:")
                        .size(11.5)
                        .color(p.text_muted),
                    space::vertical(),
                    row![
                        space::horizontal(),
                        button(
                            text("Dán kết quả vừa Copy vào ứng dụng gốc (Enter)")
                                .size(12.0)
                                .font(semibold_font()),
                        )
                        .padding(Padding::from([7, 14]))
                        .on_press(Message::AiBarCommitClipboardWeb)
                        .style(primary_button_style(p, 8.0)),
                    ],
                ]
                .spacing(8)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .style(recessed_container_style(p, 10.0)),
        );
    } else if let Some(output) = &app.ai_bar_result {
        let elapsed = app.ai_bar_elapsed_ms.unwrap_or(0);
        body_col = body_col.push(
            container(
                column![
                    row![
                        status_pill(p, PillTone::Ok, format!("Hoàn tất · {elapsed} ms")),
                        space::horizontal(),
                        button(text("Sao chép").size(11.5))
                            .padding(Padding::from([4, 10]))
                            .on_press(Message::AiBarCopyResult)
                            .style(secondary_button_style(p, 7.0)),
                        button(
                            text("Thay thế tại chỗ (Enter)")
                                .size(11.5)
                                .font(semibold_font()),
                        )
                        .padding(Padding::from([4, 11]))
                        .on_press(Message::AiBarCommitResult)
                        .style(primary_button_style(p, 7.0)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    scrollable(text(output.as_str()).size(12.5).color(p.text_primary))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(scrollable_style(p)),
                ]
                .spacing(8)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(recessed_container_style(p, 10.0)),
        );
    } else {
        body_col = body_col.push(
            container(
                text("Nhấn phím 1–4 hoặc nhập yêu cầu riêng để xử lý nhanh · Nhấn Esc để đóng")
                    .size(11.5)
                    .color(p.text_muted),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(recessed_container_style(p, 10.0)),
        );
    }

    let divider = container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.border_subtle)),
            ..container::Style::default()
        });

    let backdrop = iced_image(app.backdrop_handle.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(iced::ContentFit::Cover)
        .filter_method(iced_image::FilterMethod::Linear);

    let panel = container(column![
        header,
        divider,
        container(body_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(Color {
            a: if p.is_dark { 0.42 } else { 0.56 },
            ..p.bg_window
        })),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_glass_bright,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    });

    stack![backdrop, panel]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn quick_action_btn<'a>(
    p: PaletteTokens,
    key: &'static str,
    label: &'static str,
    disabled: bool,
    action: AiQuickAction,
) -> Element<'a, Message> {
    button(
        row![
            status_pill(p, PillTone::Accent, key),
            text(label)
                .size(12.0)
                .font(semibold_font())
                .color(p.text_primary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([8, 10]))
    .on_press_maybe((!disabled).then_some(Message::AiBarRunAction(action)))
    .style(secondary_button_style(p, 9.0))
    .into()
}
