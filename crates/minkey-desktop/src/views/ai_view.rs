use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding};

use crate::app::{Message, MinKeyApp, provider_display_name};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, primary_button_style, recessed_container_style,
    scrollable_style, secondary_button_style, text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, mono_font, semibold_font, status_pill, switch_row,
};

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let ai = &app.active_profile().ai;
    let prov = ai.provider.as_str();
    let is_web = matches!(prov, "gemini_web" | "chatgpt_web");
    let is_cli = matches!(prov, "gemini_cli" | "codex_cli");
    let is_api = matches!(prov, "gemini" | "openai" | "ollama");
    let hotkey_label = app.platform().ai_hotkey.display_label();

    // 1. Header Control Card
    let header_card = bento_card(
        p,
        column![
            row![
                icon(IconKind::Sparkles, 16.0, p.accent_text),
                text("AI Inline Assistant")
                    .size(14.0)
                    .font(semibold_font())
                    .color(p.text_primary),
                status_pill(p, PillTone::Accent, provider_display_name(prov)),
                space::horizontal(),
                button(
                    row![
                        icon(IconKind::Sparkles, 13.0, p.text_on_accent),
                        text("Mở thử AI Command Bar").size(12.0).font(semibold_font()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([6, 12]))
                .on_press(Message::OpenAiBar)
                .style(primary_button_style(p, 8.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            switch_row(
                p,
                "Bật phím tắt toàn cục gọi AI Command Bar",
                if !ai.enabled || !app.platform().ai_hotkey.enabled {
                    "Phím tắt AI đang tắt — bật công tắc này hoặc chọn tổ hợp phím trong tab Bộ gõ"
                } else {
                    "Bôi đen đoạn văn bản ở bất kỳ ứng dụng nào rồi nhấn phím tắt để sửa dấu, dịch hoặc viết lại"
                },
                ai.enabled && app.platform().ai_hotkey.enabled,
                Message::SetAiEnabled,
            ),
            row![
                text("Phím tắt đang dùng:")
                    .size(11.5)
                    .color(p.text_muted),
                status_pill(p, PillTone::Neutral, hotkey_label),
                space::horizontal(),
                text("Đổi phím tắt trong tab Bộ gõ")
                    .size(11.0)
                    .color(p.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 2. Tier 1 — Zero-API (System Browser Web Companion & Official CLI OAuth)
    let tier1_card = bento_card(
        p,
        column![
            row![
                text("Nhóm 1 — Dùng tài khoản sẵn có (Miễn phí, không cần API Key)")
                    .size(12.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                button(text("Quét lại CLI").size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::RefreshCliStatus)
                    .style(secondary_button_style(p, 7.0)),
            ]
            .align_y(Alignment::Center),
            row![
                provider_card(
                    p,
                    "Gemini Web",
                    "Mở trình duyệt mặc định · 0 MB WebView",
                    "Sẵn sàng",
                    true,
                    prov == "gemini_web",
                    "gemini_web",
                ),
                provider_card(
                    p,
                    "ChatGPT Web",
                    "Mở trình duyệt mặc định · 0 MB WebView",
                    "Sẵn sàng",
                    true,
                    prov == "chatgpt_web",
                    "chatgpt_web",
                ),
            ]
            .spacing(8),
            row![
                provider_card(
                    p,
                    "Gemini / Agy CLI",
                    "Chạy ngầm 100% Native · Hạ quyền an toàn",
                    if app.cli_status.gemini_cli_installed {
                        "Đã cài"
                    } else {
                        "Chưa cài"
                    },
                    app.cli_status.gemini_cli_installed,
                    prov == "gemini_cli",
                    "gemini_cli",
                ),
                provider_card(
                    p,
                    "Codex CLI",
                    "Chạy ngầm bằng tài khoản ChatGPT Plus/Pro",
                    if app.cli_status.codex_cli_installed {
                        "Đã cài"
                    } else {
                        "Chưa cài"
                    },
                    app.cli_status.codex_cli_installed,
                    prov == "codex_cli",
                    "codex_cli",
                ),
            ]
            .spacing(8),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 3. Tier 2 — Direct API (Streaming SSE) & Local Ollama
    let tier2_card = bento_card(
        p,
        column![
            text("Nhóm 2 — API Key (Streaming thời gian thực · Windows Vault) & Local Ollama")
                .size(12.5)
                .font(semibold_font())
                .color(p.text_primary),
            row![
                provider_card(
                    p,
                    "Gemini API",
                    "Google AI Studio · Streaming cực nhanh",
                    if prov == "gemini" && ai.has_api_key {
                        "Đã lưu Key"
                    } else {
                        "API Key"
                    },
                    prov == "gemini" && ai.has_api_key,
                    prov == "gemini",
                    "gemini",
                ),
                provider_card(
                    p,
                    "OpenAI / Custom",
                    "GPT-4o-mini, DeepSeek, Groq, OpenRouter...",
                    if prov == "openai" && ai.has_api_key {
                        "Đã lưu Key"
                    } else {
                        "API Key"
                    },
                    prov == "openai" && ai.has_api_key,
                    prov == "openai",
                    "openai",
                ),
                provider_card(
                    p,
                    "Local Ollama",
                    "Chạy offline 100% · Tự quét model cục bộ",
                    "Offline",
                    true,
                    prov == "ollama",
                    "ollama",
                ),
            ]
            .spacing(8),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 4. Active Provider Config Card (persisted independently per provider via `provider_slots` — `FEAT-10`)
    let mut cfg_col = column![
        row![
            text(format!("Cấu hình chi tiết: {}", provider_display_name(prov)))
                .size(13.0)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            status_pill(p, PillTone::Neutral, "Tự nhớ cấu hình riêng từng Provider"),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    if is_web {
        cfg_col = cfg_col.push(banner(
            p,
            PillTone::Accent,
            text("Chế độ Native Zero-WebView: Khi nhấn thao tác trong AI Command Bar, MinKey tự sao chép prompt chuẩn và mở trình duyệt mặc định (hạ quyền Standard User an toàn). Sau khi sao chép câu trả lời từ AI, chỉ cần nhấn Enter trên AI Bar để dán thay thế ngay.")
                .size(11.5)
                .color(p.text_primary),
        ));
    }

    if is_cli {
        let installed = if prov == "codex_cli" {
            app.cli_status.codex_cli_installed
        } else {
            app.cli_status.gemini_cli_installed
        };
        let path_str = if prov == "codex_cli" {
            app.cli_status.codex_cli_path.as_deref()
        } else {
            app.cli_status.gemini_cli_path.as_deref()
        };

        cfg_col = cfg_col.push(
            row![
                status_pill(
                    p,
                    if installed { PillTone::Ok } else { PillTone::Warn },
                    if installed {
                        format!("Đã phát hiện CLI ({})", path_str.unwrap_or("PATH"))
                    } else {
                        "Chưa tìm thấy CLI trên máy".to_string()
                    },
                ),
                space::horizontal(),
                button(text("Mở Terminal đăng nhập OAuth").size(11.5))
                    .padding(Padding::from([6, 11]))
                    .on_press(Message::LaunchCliLogin(prov.to_string()))
                    .style(secondary_button_style(p, 8.0)),
            ]
            .align_y(Alignment::Center),
        );
        cfg_col = cfg_col.push(
            row![
                text("Model CLI (để `default` dùng mặc định):")
                    .size(12.0)
                    .color(p.text_secondary),
                text_input("default", &ai.model)
                    .on_input(Message::SetAiModel)
                    .size(12.0)
                    .padding(Padding::from([6, 10]))
                    .width(Length::Fill)
                    .style(text_input_style(p, 8.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }

    if is_api {
        cfg_col = cfg_col.push(
            row![
                column![
                    text("Tên Model").size(11.5).color(p.text_secondary),
                    text_input("gemini-2.5-flash", &ai.model)
                        .on_input(Message::SetAiModel)
                        .font(mono_font())
                        .size(12.0)
                        .padding(Padding::from([7, 10]))
                        .width(Length::Fill)
                        .style(text_input_style(p, 8.0)),
                ]
                .spacing(4)
                .width(Length::FillPortion(42)),
                column![
                    text(if prov == "ollama" {
                        "Địa chỉ Ollama (localhost hoặc HTTPS proxy)"
                    } else {
                        "Endpoint URL (HTTPS — để trống dùng mặc định)"
                    })
                    .size(11.5)
                    .color(p.text_secondary),
                    text_input(
                        if prov == "ollama" {
                            "http://localhost:11434"
                        } else {
                            "Để trống dùng mặc định chính chủ"
                        },
                        &ai.endpoint_url,
                    )
                    .on_input(Message::SetAiEndpoint)
                    .font(mono_font())
                    .size(12.0)
                    .padding(Padding::from([7, 10]))
                    .width(Length::Fill)
                    .style(text_input_style(p, 8.0)),
                ]
                .spacing(4)
                .width(Length::FillPortion(58)),
            ]
            .spacing(10),
        );

        // Ollama automatic model discovery (`FEAT-10`)
        if prov == "ollama" {
            let mut ollama_row = row![
                button(
                    text(if app.ollama_scanning {
                        "Đang quét /api/tags..."
                    } else {
                        "Quét model Ollama cục bộ"
                    })
                    .size(11.5)
                    .font(semibold_font()),
                )
                .padding(Padding::from([5, 11]))
                .on_press_maybe((!app.ollama_scanning).then_some(Message::RefreshOllamaModels))
                .style(secondary_button_style(p, 8.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            for m in &app.ollama_models {
                let is_cur = ai.model == *m;
                ollama_row = ollama_row.push(
                    button(text(m.as_str()).size(11.0).font(mono_font()))
                        .padding(Padding::from([4, 8]))
                        .on_press(Message::SelectOllamaModel(m.clone()))
                        .style(if is_cur {
                            Box::new(primary_button_style(p, 999.0))
                                as Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>
                        } else {
                            Box::new(secondary_button_style(p, 999.0))
                        }),
                );
            }
            cfg_col = cfg_col.push(
                scrollable(ollama_row)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .width(Length::Fill)
                    .style(scrollable_style(p)),
            );
        }

        // API Key / optional Bearer token input (also available for remote Ollama proxies — `FEAT-10`)
        let placeholder = if ai.has_api_key {
            "•••••••••••••••• (Đã lưu bảo mật trong Windows Vault)"
        } else if prov == "ollama" {
            "Tuỳ chọn: Bearer Token nếu dùng Ollama qua HTTPS proxy..."
        } else {
            "Nhập API Key để lưu mã hoá vào Windows Credential Manager..."
        };
        let mut key_row = row![
            text_input(placeholder, &app.ai_api_key_input)
                .secure(true)
                .on_input(Message::AiApiKeyInputChanged)
                .on_submit(Message::SaveAiApiKey)
                .size(12.0)
                .padding(Padding::from([7, 10]))
                .width(Length::Fill)
                .style(text_input_style(p, 8.0)),
            button(text("Lưu Vault").size(12.0).font(semibold_font()))
                .padding(Padding::from([7, 12]))
                .on_press(Message::SaveAiApiKey)
                .style(primary_button_style(p, 8.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if ai.has_api_key {
            key_row = key_row.push(
                button(text("Xoá Key").size(12.0))
                    .padding(Padding::from([7, 10]))
                    .on_press(Message::DeleteAiApiKey)
                    .style(danger_button_style(p, 8.0)),
            );
        }
        cfg_col = cfg_col.push(key_row);
    }

    if is_cli || is_api {
        cfg_col = cfg_col.push(
            row![
                button(
                    text(if app.ai_testing {
                        "Đang kiểm tra kết nối..."
                    } else {
                        "Kiểm tra kết nối AI"
                    })
                    .size(12.0)
                    .font(semibold_font()),
                )
                .padding(Padding::from([6, 12]))
                .on_press_maybe((!app.ai_testing).then_some(Message::TestAiConnection))
                .style(secondary_button_style(p, 8.0)),
                space::horizontal(),
            ]
            .align_y(Alignment::Center),
        );
    }

    if let Some((ok, msg)) = &app.ai_test_feedback {
        cfg_col = cfg_col.push(banner(
            p,
            if *ok { PillTone::Ok } else { PillTone::Err },
            text(msg.as_str())
                .size(11.5)
                .color(if *ok { p.ok } else { p.err }),
        ));
    }

    // 5. Custom AI Prompt Presets Card (`FEAT-10`)
    let mut presets_list = column![].spacing(6).width(Length::Fill);
    for preset in &ai.presets {
        presets_list = presets_list.push(
            container(
                row![
                    status_pill(p, PillTone::Accent, preset.name.as_str()),
                    text(preset.instruction.as_str())
                        .size(11.5)
                        .color(p.text_secondary)
                        .width(Length::Fill),
                    button(icon(IconKind::Trash, 12.5, p.err))
                        .padding(Padding::from([4, 6]))
                        .on_press(Message::DeleteAiPreset(preset.id.clone()))
                        .style(danger_button_style(p, 6.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding::from([7, 10]))
            .style(recessed_container_style(p, 9.0)),
        );
    }

    let presets_card = bento_card(
        p,
        column![
            text("Preset câu lệnh AI tuỳ chỉnh (hiển thị nhanh trong AI Command Bar)")
                .size(12.5)
                .font(semibold_font())
                .color(p.text_primary),
            presets_list,
            row![
                text_input("Tên Preset (vd: Viết email)", &app.ai_preset_name_input)
                    .on_input(Message::AiPresetNameChanged)
                    .size(12.0)
                    .padding(Padding::from([6, 9]))
                    .width(Length::FillPortion(30))
                    .style(text_input_style(p, 8.0)),
                text_input("Hướng dẫn cho AI...", &app.ai_preset_instr_input)
                    .on_input(Message::AiPresetInstrChanged)
                    .on_submit(Message::AddAiPreset)
                    .size(12.0)
                    .padding(Padding::from([6, 9]))
                    .width(Length::FillPortion(58))
                    .style(text_input_style(p, 8.0)),
                button(text("Thêm").size(12.0).font(semibold_font()))
                    .padding(Padding::from([6, 12]))
                    .on_press(Message::AddAiPreset)
                    .style(primary_button_style(p, 8.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 6. Quick Actions Reference Card
    let actions_ref = bento_card(
        p,
        column![
            text("4 Phím tắt nhanh mặc định trong AI Command Bar")
                .size(12.5)
                .font(semibold_font())
                .color(p.text_secondary),
            row![
                action_pill(p, "1", "Sửa dấu & Chính tả"),
                action_pill(p, "2", "Dịch Việt ↔ Anh"),
                action_pill(p, "3", "Văn phong Chuyên nghiệp"),
                action_pill(p, "4", "Viết gọn súc tích"),
            ]
            .spacing(8),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    scrollable(
        column![
            header_card,
            tier1_card,
            tier2_card,
            bento_card(p, cfg_col).width(Length::Fill),
            presets_card,
            actions_ref,
        ]
        .spacing(12)
        .padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 8.0,
            left: 0.0,
        }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(scrollable_style(p))
    .into()
}

fn provider_card<'a>(
    p: PaletteTokens,
    title: &'static str,
    subtitle: &'static str,
    badge: &'static str,
    badge_ok: bool,
    selected: bool,
    provider_id: &'static str,
) -> Element<'a, Message> {
    button(
        column![
            row![
                text(title)
                    .size(12.5)
                    .font(semibold_font())
                    .color(if selected {
                        p.accent_text
                    } else {
                        p.text_primary
                    }),
                space::horizontal(),
                status_pill(
                    p,
                    if badge_ok {
                        PillTone::Ok
                    } else {
                        PillTone::Neutral
                    },
                    badge,
                ),
            ]
            .align_y(Alignment::Center),
            text(subtitle)
                .size(11.0)
                .color(if selected {
                    p.text_secondary
                } else {
                    p.text_muted
                }),
        ]
        .spacing(4),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 12]))
    .on_press(Message::SetAiProvider(provider_id.to_string()))
    .style(move |_, status| {
        let bg = if selected {
            p.accent_soft
        } else if matches!(status, button::Status::Hovered) {
            p.bg_bento_hover
        } else {
            p.bg_recessed
        };
        let border_c = if selected {
            p.accent_border
        } else if matches!(status, button::Status::Hovered) {
            p.border_strong
        } else {
            p.border_subtle
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text_primary,
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn action_pill<'a>(p: PaletteTokens, key: &'static str, label: &'static str) -> Element<'a, Message> {
    container(
        row![
            status_pill(p, PillTone::Accent, key),
            text(label).size(11.5).color(p.text_primary),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([7, 9]))
    .style(recessed_container_style(p, 9.0))
    .into()
}
