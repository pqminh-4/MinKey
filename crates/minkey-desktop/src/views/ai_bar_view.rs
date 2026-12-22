use iced::widget::{
    button, column, container, image as iced_image, mouse_area, row, scrollable, space, stack,
    text, text_editor, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, window};
use minkey_ai::AiQuickAction;

use crate::app::{Message, MinKeyApp};
use crate::i18n::{provider_display_name, tr};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, close_window_button_style, danger_button_style, primary_button_style,
    recessed_container_style, scrollable_style, secondary_button_style, text_editor_style,
    text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bold_font, regular_font, semibold_font, status_pill,
};

const BAR_PROVIDERS: [(&str, &str); 7] = [
    ("gemini_web", "Gem Web"),
    ("chatgpt_web", "GPT Web"),
    ("gemini_cli", "Agy CLI"),
    ("codex_cli", "Codex"),
    ("gemini", "Gemini"),
    ("openai", "OpenAI"),
    ("ollama", "Ollama"),
];

pub fn view<'a>(app: &'a MinKeyApp, id: window::Id, p: PaletteTokens) -> Element<'a, Message> {
    let ai = &app.active_profile().ai;
    let active_prov = ai.provider.as_str();
    let is_vi = app.ui_is_vi();

    // 1. Draggable Floating Header
    let mut prov_pills = row![].spacing(3).align_y(Alignment::Center);
    for (pid, label) in BAR_PROVIDERS {
        let active = active_prov == pid;
        prov_pills = prov_pills.push(
            button(text(label).size(10.0).font(if active {
                semibold_font()
            } else {
                regular_font()
            }))
            .padding(Padding::from([3, 6]))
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

    let drag_spacer = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::DragWindow(id));

    let header = container(
        row![
            header_drag,
            drag_spacer,
            prov_pills,
            button(icon(IconKind::Close, 13.0, p.text_secondary))
                .padding(Padding::from([4, 6]))
                .on_press(Message::CloseAiBar)
                .style(close_window_button_style(p)),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(38.0))
    .padding(Padding::from([6, 10]))
    .style(move |_| container::Style {
        background: Some(Background::Color(p.bg_topbar)),
        ..container::Style::default()
    });

    // 2. Multi-line Source Text Editor + Custom Prompt
    let source_input = text_editor(&app.ai_bar_source_content)
        .placeholder(if app.ai_bar_has_selection {
            tr(is_vi, "Văn bản đã bôi đen...", "Captured selection...")
        } else {
            tr(
                is_vi,
                "Nhập hoặc dán văn bản cần xử lý (hỗ trợ nhiều dòng)...",
                "Type or paste text to process (multi-line supported)...",
            )
        })
        .on_action(Message::AiBarSourceAction)
        .height(Length::Fixed(72.0))
        .size(12.5)
        .padding(Padding::from([7, 10]))
        .style(text_editor_style(p, 9.0));

    let custom_row = row![
        text_input(
            tr(
                is_vi,
                "Yêu cầu tuỳ chỉnh (vd: viết email từ chối lịch sự)...",
                "Custom instruction (e.g. write a polite decline email)...",
            ),
            &app.ai_bar_custom_prompt,
        )
        .on_input(Message::AiBarCustomPromptChanged)
        .on_submit(Message::AiBarRunCustom)
        .size(12.0)
        .padding(Padding::from([7, 10]))
        .width(Length::Fill)
        .style(text_input_style(p, 9.0)),
        if app.ai_bar_busy {
            Element::from(
                button(
                    row![
                        icon(IconKind::Stop, 12.0, p.err),
                        text(tr(is_vi, "Huỷ", "Cancel"))
                            .size(12.0)
                            .font(semibold_font()),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([7, 12]))
                .on_press(Message::AiBarCancel)
                .style(danger_button_style(p, 9.0)),
            )
        } else {
            Element::from(
                button(
                    text(tr(is_vi, "Gửi", "Send"))
                        .size(12.0)
                        .font(semibold_font()),
                )
                .padding(Padding::from([7, 14]))
                .on_press(Message::AiBarRunCustom)
                .style(primary_button_style(p, 9.0)),
            )
        },
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // 3. 2x2 Quick Action Buttons with Keycap Badges (1-4)
    let quick_grid = column![
        row![
            quick_action_btn(
                p,
                "1",
                tr(is_vi, "Sửa dấu & Chính tả", "Fix Accents & Spelling"),
                app.ai_bar_busy,
                AiQuickAction::RestoreAccentsAndFix,
            ),
            quick_action_btn(
                p,
                "2",
                tr(is_vi, "Dịch Việt ↔ Anh", "Translate VI ↔ EN"),
                app.ai_bar_busy,
                AiQuickAction::TranslateBilingual,
            ),
        ]
        .spacing(7),
        row![
            quick_action_btn(
                p,
                "3",
                tr(is_vi, "Văn phong Chuyên nghiệp", "Professional Tone"),
                app.ai_bar_busy,
                AiQuickAction::RewriteProfessional,
            ),
            quick_action_btn(
                p,
                "4",
                tr(is_vi, "Viết gọn súc tích", "Make Concise"),
                app.ai_bar_busy,
                AiQuickAction::RewriteConcise,
            ),
        ]
        .spacing(7),
    ]
    .spacing(7);

    let mut body_col = column![source_input, custom_row, quick_grid]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill);

    // Uncapped scrollable custom presets row
    if !ai.presets.is_empty() {
        let mut preset_row = row![text("Preset:").size(10.5).color(p.text_muted)]
            .spacing(5)
            .align_y(Alignment::Center);
        for pr in &ai.presets {
            preset_row = preset_row.push(
                button(text(pr.name.as_str()).size(10.5))
                    .padding(Padding::from([3, 8]))
                    .on_press_maybe((!app.ai_bar_busy).then_some(Message::AiBarRunAction(
                        AiQuickAction::Custom {
                            instruction: pr.instruction.clone(),
                        },
                    )))
                    .style(secondary_button_style(p, 999.0)),
            );
        }
        body_col = body_col.push(
            scrollable(preset_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(scrollable_style(p)),
        );
    }

    if let Some(err) = &app.ai_bar_error {
        let mut err_row = row![
            text(err.as_str())
                .size(11.5)
                .color(p.err)
                .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if app.ai_bar_last_action.is_some() && !app.ai_bar_busy {
            err_row = err_row.push(
                button(
                    text(tr(is_vi, "Thử lại", "Retry"))
                        .size(11.0)
                        .font(semibold_font()),
                )
                .padding(Padding::from([4, 9]))
                .on_press(Message::AiBarRetry)
                .style(secondary_button_style(p, 6.0)),
            );
        }
        body_col = body_col.push(banner(p, PillTone::Err, err_row));
    }

    // 4. Streaming / Result / Web Handoff / History Area
    if app.ai_bar_busy {
        let prov_name = provider_display_name(active_prov, is_vi);
        let streaming_box = column![
            row![
                icon(IconKind::Sparkles, 13.5, p.accent_text),
                text(if is_vi {
                    format!("Đang nhận phản hồi từ {prov_name} ({})...", ai.model)
                } else {
                    format!("Streaming response from {prov_name} ({})...", ai.model)
                })
                .size(11.5)
                .font(semibold_font())
                .color(p.accent_text),
                space::horizontal(),
                button(text(tr(is_vi, "Huỷ", "Cancel")).size(11.0))
                    .padding(Padding::from([3, 9]))
                    .on_press(Message::AiBarCancel)
                    .style(danger_button_style(p, 6.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            if app.ai_bar_result.is_some() {
                Element::from(
                    text_editor(&app.ai_bar_result_content)
                        .on_action(Message::AiBarResultAction)
                        .height(Length::Fill)
                        .size(12.5)
                        .padding(Padding::from([7, 9]))
                        .style(text_editor_style(p, 8.0)),
                )
            } else {
                Element::from(
                    container(
                        text(tr(
                            is_vi,
                            "Đang chờ những token đầu tiên...",
                            "Waiting for first tokens...",
                        ))
                        .size(12.0)
                        .color(p.text_muted),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                )
            },
        ]
        .spacing(6)
        .height(Length::Fill);

        body_col = body_col.push(
            container(streaming_box)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(10)
                .style(recessed_container_style(p, 10.0)),
        );
    } else if let Some(web_name) = &app.ai_bar_web_handoff {
        body_col = body_col.push(
            container(
                column![
                    row![
                        status_pill(
                            p,
                            PillTone::Ok,
                            if is_vi {
                                format!("Đã mở {web_name}")
                            } else {
                                format!("Opened {web_name}")
                            },
                        ),
                        text(tr(
                            is_vi,
                            "Prompt đã được copy sẵn vào Clipboard",
                            "Prompt copied to Clipboard",
                        ))
                        .size(11.5)
                        .color(p.text_secondary),
                        space::horizontal(),
                        button(text(tr(is_vi, "← Chọn lệnh khác", "← Other action")).size(11.0))
                            .padding(Padding::from([3, 8]))
                            .on_press(Message::AiBarClearResult)
                            .style(secondary_button_style(p, 6.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(tr(
                        is_vi,
                        "Dán (Ctrl+V) vào trình duyệt nếu cần, sao chép câu trả lời từ AI, rồi nhấn nút bên dưới để thay thế ngay vào ứng dụng gốc:",
                        "Paste (Ctrl+V) in your browser if needed, copy the AI answer, then click below to replace your selection inline:",
                    ))
                    .size(11.5)
                    .color(p.text_muted),
                    space::vertical(),
                    row![
                        space::horizontal(),
                        button(
                            text(tr(
                                is_vi,
                                "Dán kết quả vừa Copy vào ứng dụng gốc (Enter)",
                                "Paste Copied Answer Inline (Enter)",
                            ))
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
    } else if app.ai_bar_result.is_some() {
        let elapsed = app.ai_bar_elapsed_ms.unwrap_or(0);
        let mut res_header = row![status_pill(
            p,
            PillTone::Ok,
            format!("{} · {elapsed} ms", ai.model),
        )]
        .spacing(5)
        .align_y(Alignment::Center);

        if app.ai_bar_copied_feedback {
            res_header = res_header.push(status_pill(
                p,
                PillTone::Accent,
                tr(is_vi, "Đã copy!", "Copied!"),
            ));
        }

        res_header = res_header
            .push(space::horizontal())
            .push(
                button(text(tr(is_vi, "← Khác", "← Back")).size(11.0))
                    .padding(Padding::from([4, 8]))
                    .on_press(Message::AiBarClearResult)
                    .style(secondary_button_style(p, 7.0)),
            )
            .push(
                button(text(tr(is_vi, "Thử lại", "Retry")).size(11.0))
                    .padding(Padding::from([4, 8]))
                    .on_press(Message::AiBarRetry)
                    .style(secondary_button_style(p, 7.0)),
            )
            .push(
                button(
                    row![
                        icon(IconKind::Copy, 11.5, p.text_primary),
                        text("Copy").size(11.0),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([4, 9]))
                .on_press(Message::AiBarCopyResult)
                .style(secondary_button_style(p, 7.0)),
            )
            .push(
                button(
                    text(tr(is_vi, "Thay thế (Enter)", "Replace (Enter)"))
                        .size(11.5)
                        .font(semibold_font()),
                )
                .padding(Padding::from([4, 11]))
                .on_press(Message::AiBarCommitResult)
                .style(primary_button_style(p, 7.0)),
            );

        body_col = body_col.push(
            container(
                column![
                    res_header,
                    text_editor(&app.ai_bar_result_content)
                        .on_action(Message::AiBarResultAction)
                        .height(Length::Fill)
                        .size(12.5)
                        .padding(Padding::from([7, 9]))
                        .style(text_editor_style(p, 8.0)),
                ]
                .spacing(6)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(9)
            .style(recessed_container_style(p, 10.0)),
        );
    } else {
        let mut idle_col = column![
            text(tr(
                is_vi,
                "Nhấn phím 1–4, chọn Preset hoặc nhập yêu cầu riêng · Nhấn Esc để đóng",
                "Press 1–4, pick a Preset, or type a custom prompt · Press Esc to close",
            ))
            .size(11.5)
            .color(p.text_muted),
        ]
        .spacing(8)
        .align_x(Alignment::Center);

        if !app.ai_bar_history.is_empty() {
            let mut hist_row = row![
                text(tr(is_vi, "Gần đây:", "Recent:"))
                    .size(10.5)
                    .color(p.text_muted)
            ]
            .spacing(5)
            .align_y(Alignment::Center);
            for (idx, (label, _)) in app.ai_bar_history.iter().enumerate() {
                hist_row = hist_row.push(
                    button(text(label.as_str()).size(10.5))
                        .padding(Padding::from([3, 8]))
                        .on_press(Message::AiBarRestoreHistory(idx))
                        .style(secondary_button_style(p, 999.0)),
                );
            }
            idle_col = idle_col.push(
                scrollable(hist_row)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(3).scroller_width(3),
                    ))
                    .width(Length::Fill)
                    .style(scrollable_style(p)),
            );
        }

        body_col = body_col.push(
            container(idle_col)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding::from([8, 12]))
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

    let panel = container(column![
        header,
        divider,
        container(body_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(11),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(if p.is_lite {
            p.window_backdrop_solid()
        } else {
            Background::Color(Color {
                a: if p.is_dark { 0.42 } else { 0.56 },
                ..p.bg_window
            })
        }),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border_glass_bright,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    });

    if p.is_lite {
        return panel.into();
    }

    let backdrop = iced_image(app.backdrop_handle.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(iced::ContentFit::Cover)
        .filter_method(iced_image::FilterMethod::Linear);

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
    .padding(Padding::from([7, 10]))
    .on_press_maybe((!disabled).then_some(Message::AiBarRunAction(action)))
    .style(secondary_button_style(p, 9.0))
    .into()
}
