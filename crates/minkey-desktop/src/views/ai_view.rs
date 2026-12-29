use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding};

use crate::app::{Message, MinKeyApp};
use crate::i18n::{hotkey_display_localized, provider_display_name, tr};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, primary_button_style, recessed_container_style,
    scrollable_style, secondary_button_style, text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, mono_font, semibold_font, status_pill, switch_row,
};

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
    let ai = &app.active_profile().ai;
    let prov = ai.provider.as_str();
    let is_web = matches!(prov, "gemini_web" | "chatgpt_web");
    let is_cli = matches!(prov, "gemini_cli" | "codex_cli");
    let is_api = matches!(prov, "gemini" | "openai" | "ollama");
    let hotkey_label = hotkey_display_localized(&app.platform().ai_hotkey, is_vi);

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
                status_pill(p, PillTone::Accent, provider_display_name(prov, is_vi)),
                space::horizontal(),
                button(
                    row![
                        icon(IconKind::Sparkles, 13.0, p.text_on_accent),
                        text(tr(is_vi, "Mở thử AI Command Bar", "Preview AI Command Bar"))
                            .size(12.0)
                            .font(semibold_font()),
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
                tr(
                    is_vi,
                    "Bật phím tắt toàn cục gọi AI Command Bar",
                    "Enable global hotkey for AI Command Bar",
                ),
                if !ai.enabled || !app.platform().ai_hotkey.enabled {
                    tr(
                        is_vi,
                        "Phím tắt AI đang tắt — bật công tắc này hoặc ghi phím tắt mới trong tab Bộ gõ",
                        "AI hotkey is disabled — turn this on or record a shortcut in the Engine tab",
                    )
                } else {
                    tr(
                        is_vi,
                        "Bôi đen đoạn văn bản ở bất kỳ ứng dụng nào rồi nhấn phím tắt để sửa dấu, dịch hoặc viết lại",
                        "Select text in any app and press the hotkey to restore accents, translate, or rewrite",
                    )
                },
                ai.enabled && app.platform().ai_hotkey.enabled,
                Message::SetAiEnabled,
            ),
            row![
                text(tr(is_vi, "Phím tắt đang dùng:", "Active shortcut:"))
                    .size(11.5)
                    .color(p.text_muted),
                status_pill(p, PillTone::Neutral, hotkey_label),
                space::horizontal(),
                text(tr(
                    is_vi,
                    "Ghi lại phím tắt trong tab Bộ gõ",
                    "Customize shortcut in the Engine tab",
                ))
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
                text(tr(
                    is_vi,
                    "Nhóm 1 — Dùng tài khoản sẵn có (Miễn phí, không cần API Key)",
                    "Tier 1 — Existing accounts (Free, no API Key needed)",
                ))
                .size(12.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                button(text(tr(is_vi, "Quét lại CLI", "Rescan CLI")).size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::RefreshCliStatus)
                    .style(secondary_button_style(p, 7.0)),
            ]
            .align_y(Alignment::Center),
            row![
                provider_card(
                    p,
                    "Gemini Web",
                    tr(
                        is_vi,
                        "Mở trình duyệt mặc định · 0 MB WebView",
                        "Opens default browser · 0 MB WebView",
                    ),
                    tr(is_vi, "Sẵn sàng", "Ready"),
                    true,
                    prov == "gemini_web",
                    "gemini_web",
                ),
                provider_card(
                    p,
                    "ChatGPT Web",
                    tr(
                        is_vi,
                        "Mở trình duyệt mặc định · 0 MB WebView",
                        "Opens default browser · 0 MB WebView",
                    ),
                    tr(is_vi, "Sẵn sàng", "Ready"),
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
                    tr(
                        is_vi,
                        "Chạy ngầm 100% Native · Hạ quyền an toàn",
                        "100% Native background · Unelevated safely",
                    ),
                    if app.cli_status.gemini_cli_installed {
                        tr(is_vi, "Đã cài", "Installed")
                    } else {
                        tr(is_vi, "Chưa cài", "Not found")
                    },
                    app.cli_status.gemini_cli_installed,
                    prov == "gemini_cli",
                    "gemini_cli",
                ),
                provider_card(
                    p,
                    "Codex CLI",
                    tr(
                        is_vi,
                        "Chạy ngầm bằng tài khoản ChatGPT Plus/Pro",
                        "Background CLI via ChatGPT Plus/Pro account",
                    ),
                    if app.cli_status.codex_cli_installed {
                        tr(is_vi, "Đã cài", "Installed")
                    } else {
                        tr(is_vi, "Chưa cài", "Not found")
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
            text(tr(
                is_vi,
                "Nhóm 2 — API Key (Streaming thời gian thực · Windows Vault) & Local Ollama",
                "Tier 2 — Direct API (Real-time SSE Streaming · Windows Vault) & Local Ollama",
            ))
            .size(12.5)
            .font(semibold_font())
            .color(p.text_primary),
            row![
                provider_card(
                    p,
                    "Gemini API",
                    tr(
                        is_vi,
                        "Google AI Studio · Streaming cực nhanh",
                        "Google AI Studio · Ultra-fast streaming",
                    ),
                    if prov == "gemini" && ai.has_api_key {
                        tr(is_vi, "Đã lưu Key", "Key saved")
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
                        tr(is_vi, "Đã lưu Key", "Key saved")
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
                    tr(
                        is_vi,
                        "Chạy offline 100% · Tự quét model cục bộ",
                        "100% offline · Auto-discovers local models",
                    ),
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
            text(format!(
                "{}: {}",
                tr(is_vi, "Cấu hình chi tiết", "Provider configuration"),
                provider_display_name(prov, is_vi)
            ))
            .size(13.0)
            .font(semibold_font())
            .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                PillTone::Neutral,
                tr(
                    is_vi,
                    "Tự nhớ cấu hình riêng từng Provider",
                    "Per-provider settings remembered",
                ),
            ),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    if is_web {
        cfg_col = cfg_col.push(banner(
            p,
            PillTone::Accent,
            text(tr(
                is_vi,
                "Chế độ Native Zero-WebView: Khi nhấn thao tác trong AI Command Bar, MinKey tự sao chép prompt chuẩn và mở trình duyệt mặc định (hạ quyền Standard User an toàn). Sau khi sao chép câu trả lời từ AI, chỉ cần nhấn Enter trên AI Bar để dán thay thế ngay.",
                "Native Zero-WebView mode: When triggering an action in AI Command Bar, MinKey copies the prompt and opens your default browser (safely unelevated as Standard User). After copying the AI response, press Enter on the AI Bar to replace immediately.",
            ))
            .size(11.5)
            .color(p.text_primary),
        ));
        if prov == "chatgpt_web" {
            cfg_col = cfg_col.push(switch_row(
                p,
                tr(
                    is_vi,
                    "Tự điền prompt qua tham số URL (?q=)",
                    "Auto-prefill prompt via URL query (?q=)",
                ),
                tr(
                    is_vi,
                    "Tắt mặc định để bảo vệ quyền riêng tư (tránh lưu nội dung vào lịch sử trình duyệt & log mạng)",
                    "Off by default for privacy (avoids saving text in browser history & proxy logs)",
                ),
                ai.chatgpt_web_url_prefill,
                Message::SetChatGptWebUrlPrefill,
            ));
        }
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
                        format!(
                            "{} ({})",
                            tr(is_vi, "Đã phát hiện CLI", "CLI detected"),
                            path_str.unwrap_or("PATH")
                        )
                    } else {
                        tr(
                            is_vi,
                            "Chưa tìm thấy CLI trên máy",
                            "CLI not found on this machine",
                        )
                        .to_string()
                    },
                ),
                space::horizontal(),
                button(
                    text(tr(
                        is_vi,
                        "Mở Terminal đăng nhập OAuth",
                        "Open Terminal for OAuth Login",
                    ))
                    .size(11.5),
                )
                .padding(Padding::from([6, 11]))
                .on_press(Message::LaunchCliLogin(prov.to_string()))
                .style(secondary_button_style(p, 8.0)),
            ]
            .align_y(Alignment::Center),
        );
        cfg_col = cfg_col.push(
            row![
                text(tr(
                    is_vi,
                    "Model CLI (để `default` dùng mặc định):",
                    "CLI Model (use `default` for auto):",
                ))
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
                    text(tr(is_vi, "Tên Model", "Model Name"))
                        .size(11.5)
                        .color(p.text_secondary),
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
                        tr(
                            is_vi,
                            "Địa chỉ Ollama (localhost hoặc HTTPS proxy)",
                            "Ollama URL (localhost or HTTPS proxy)",
                        )
                    } else {
                        tr(
                            is_vi,
                            "Endpoint URL (HTTPS — để trống dùng mặc định)",
                            "Endpoint URL (HTTPS — blank for official default)",
                        )
                    })
                    .size(11.5)
                    .color(p.text_secondary),
                    text_input(
                        if prov == "ollama" {
                            "http://localhost:11434"
                        } else {
                            tr(
                                is_vi,
                                "Để trống dùng mặc định chính chủ",
                                "Leave blank for official default",
                            )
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
                        tr(is_vi, "Đang quét /api/tags...", "Scanning /api/tags...")
                    } else {
                        tr(is_vi, "Quét model Ollama cục bộ", "Scan local Ollama models")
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
            tr(
                is_vi,
                "•••••••••••••••• (Đã lưu bảo mật trong Windows Vault)",
                "•••••••••••••••• (Stored securely in Windows Vault)",
            )
        } else if prov == "ollama" {
            tr(
                is_vi,
                "Tuỳ chọn: Bearer Token nếu dùng Ollama qua HTTPS proxy...",
                "Optional: Bearer Token for HTTPS Ollama proxy...",
            )
        } else {
            tr(
                is_vi,
                "Nhập API Key để lưu mã hoá vào Windows Credential Manager...",
                "Enter API Key to save encrypted in Windows Credential Manager...",
            )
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
            button(
                text(tr(is_vi, "Lưu Vault", "Save to Vault"))
                    .size(12.0)
                    .font(semibold_font()),
            )
            .padding(Padding::from([7, 12]))
            .on_press(Message::SaveAiApiKey)
            .style(primary_button_style(p, 8.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if ai.has_api_key {
            key_row = key_row.push(
                button(text(tr(is_vi, "Xoá Key", "Delete Key")).size(12.0))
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
                        tr(is_vi, "Đang kiểm tra kết nối...", "Testing connection...")
                    } else {
                        tr(is_vi, "Kiểm tra kết nối AI", "Test AI Connection")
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
            text(tr(
                is_vi,
                "Preset câu lệnh AI tuỳ chỉnh (hiển thị nhanh trong AI Command Bar)",
                "Custom AI prompt presets (shown as quick pills in AI Command Bar)",
            ))
            .size(12.5)
            .font(semibold_font())
            .color(p.text_primary),
            presets_list,
            row![
                text_input(
                    tr(
                        is_vi,
                        "Tên Preset (vd: Viết email)",
                        "Preset name (e.g. Draft email)",
                    ),
                    &app.ai_preset_name_input,
                )
                .on_input(Message::AiPresetNameChanged)
                .size(12.0)
                .padding(Padding::from([6, 9]))
                .width(Length::FillPortion(30))
                .style(text_input_style(p, 8.0)),
                text_input(
                    tr(is_vi, "Hướng dẫn cho AI...", "Instruction for AI..."),
                    &app.ai_preset_instr_input,
                )
                .on_input(Message::AiPresetInstrChanged)
                .on_submit(Message::AddAiPreset)
                .size(12.0)
                .padding(Padding::from([6, 9]))
                .width(Length::FillPortion(58))
                .style(text_input_style(p, 8.0)),
                button(
                    text(tr(is_vi, "Thêm", "Add"))
                        .size(12.0)
                        .font(semibold_font()),
                )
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
            text(tr(
                is_vi,
                "4 Phím tắt nhanh mặc định trong AI Command Bar",
                "4 Default quick actions in AI Command Bar",
            ))
            .size(12.5)
            .font(semibold_font())
            .color(p.text_secondary),
            row![
                action_pill(
                    p,
                    "1",
                    tr(is_vi, "Sửa dấu & Chính tả", "Restore Accents & Fix"),
                ),
                action_pill(p, "2", tr(is_vi, "Dịch Việt ↔ Anh", "Translate VI ↔ EN")),
                action_pill(
                    p,
                    "3",
                    tr(is_vi, "Văn phong Chuyên nghiệp", "Professional Tone"),
                ),
                action_pill(p, "4", tr(is_vi, "Viết gọn súc tích", "Make Concise")),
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
