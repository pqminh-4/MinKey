use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, space, text, text_editor,
    text_input, toggler,
};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minstudio_ui::theme::{ghost_btn_style, glass_slider_style};
use minstudio_ui::{BackdropBlurMode, GlassSettings, ThemeMode};

use crate::app::{CaseOpt, CharsetOpt, Message, MinKeyApp, SystemSubTab, input_method_vn_name};
use crate::config_store::theme_mode_to_id;
use crate::diagnostics;
use crate::icons::{IconKind, icon};
use crate::theme::{
    AccentId, PaletteTokens, danger_button_style, pick_list_menu_style, pick_list_style,
    primary_button_style, recessed_container_style, scrollable_style, secondary_button_style,
    text_editor_style, text_input_style, toggler_style,
};
use crate::updater::GITHUB_RELEASES_URL;
use crate::widgets::bento::{
    PillTone, banner, bento_card, bold_font, mono_font, segmented_bar, semibold_font, status_pill,
    switch_row,
};
use crate::widgets::liquid_orb::brand_emblem;

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let sub_items = SystemSubTab::items_for(app.ui_is_vi());
    let sub_bar = segmented_bar(
        p,
        sub_items,
        app.system_sub_tab,
        Message::SelectSystemSubTab,
        true,
    );

    let body: Element<'a, Message> = match app.system_sub_tab {
        SystemSubTab::PerformanceTheme => view_perf_theme(app, p),
        SystemSubTab::ConvertProfiles => view_convert_profiles(app, p),
        SystemSubTab::WindowsUpdates => view_windows_updates(app, p),
    };

    column![
        sub_bar,
        scrollable(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(scrollable_style(p)),
    ]
    .spacing(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_perf_theme<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let hw = &app.hw_profile;
    let ram_label = if hw.total_ram_mb == 0 {
        "— GB RAM".to_string()
    } else {
        let gb = (hw.total_ram_mb as f64 / 1024.0).round() as u64;
        format!("{gb} GB RAM")
    };
    let os_name = if hw.os_build == 0 {
        "Windows (chưa xác định bản dựng)".to_string()
    } else if hw.is_windows_11 {
        format!("Windows 11 (Build {})", hw.os_build)
    } else {
        format!("Windows 10 (Build {})", hw.os_build)
    };
    let active_renderer = if app.launch_renderer_is_lite {
        "tiny-skia CPU (0 MB VRAM)"
    } else {
        "wgpu GPU (DX12 / DX11)"
    };

    // 1. Performance Mode 3-tier Bento Card
    let perf = app.store.performance_mode.as_str();
    let mut hw_header = row![
        text(format!("{os_name} · {ram_label} · {} luồng CPU", hw.logical_cpus))
            .size(12.0)
            .font(semibold_font())
            .color(p.text_primary),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if hw.is_remote_desktop {
        hw_header = hw_header.push(status_pill(p, PillTone::Warn, "Remote Desktop"));
    }
    if app.gpu_fallback_active {
        hw_header = hw_header.push(status_pill(p, PillTone::Warn, "Dự phòng CPU"));
    }
    hw_header = hw_header.push(space::horizontal()).push(
        text(format!("Renderer: {active_renderer}"))
            .size(11.5)
            .font(mono_font())
            .color(p.accent_text),
    );

    let mut perf_col = column![
        row![
            text("Chế độ hiệu năng (Tối ưu cho máy cấu hình yếu)")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                if app.renderer_restart_needed() {
                    PillTone::Warn
                } else if app.is_lite() {
                    PillTone::Ok
                } else {
                    PillTone::Accent
                },
                if app.gpu_fallback_active && !app.is_lite() {
                    "Đang dự phòng CPU (GPU fallback)".to_string()
                } else if app.renderer_restart_needed() {
                    if app.is_lite() {
                        "Chờ khởi động lại → Siêu nhẹ".to_string()
                    } else {
                        "Chờ khởi động lại → Đẹp đầy đủ".to_string()
                    }
                } else {
                    format!(
                        "Đang áp dụng: {}",
                        if app.is_lite() { "Siêu nhẹ" } else { "Đẹp đầy đủ" }
                    )
                },
            ),
        ]
        .align_y(Alignment::Center),
        row![
            perf_tier_card(
                p,
                "Tự động",
                "Đo phần cứng (RAM, CPU, Windows) để tự chọn mức tối ưu",
                perf == "auto",
                "auto",
            ),
            perf_tier_card(
                p,
                "Đẹp đầy đủ (GPU)",
                "wgpu tăng tốc phần cứng, đổ bóng mềm & khử răng cưa sắc nét",
                perf == "quality",
                "quality",
            ),
            perf_tier_card(
                p,
                "Siêu nhẹ (Lite CPU)",
                "tiny-skia 0 MB VRAM, tắt đổ bóng & hiệu ứng cho máy RAM thấp",
                perf == "lite",
                "lite",
            ),
        ]
        .spacing(8),
        container(
            column![
                hw_header,
                text(hw.recommendation_reason.as_str())
                    .size(11.5)
                    .color(p.text_secondary),
            ]
            .spacing(3),
        )
        .width(Length::Fill)
        .padding(Padding::from([10, 12]))
        .style(recessed_container_style(p, 10.0)),
    ]
    .spacing(10);

    if app.renderer_restart_needed() {
        let (banner_msg, btn_label) = if app.gpu_fallback_active && !app.is_lite() {
            (
                "MinKey đang chạy dự phòng tiny-skia CPU (0 MB VRAM) do lần khởi tạo GPU trước bị gián đoạn. Bấm nút bên phải để xóa cờ dự phòng và thử bật lại tăng tốc GPU.",
                "Thử bật lại GPU & Khởi động lại",
            )
        } else {
            (
                "Cần khởi động lại nhanh MinKey để chuyển hẳn giữa wgpu GPU và tiny-skia CPU (0 MB VRAM).",
                "Khởi động lại ngay",
            )
        };
        perf_col = perf_col.push(banner(
            p,
            PillTone::Warn,
            row![
                text(banner_msg)
                    .size(11.5)
                    .color(p.warn)
                    .width(Length::Fill),
                button(text(btn_label).size(11.5).font(semibold_font()))
                    .padding(Padding::from([5, 11]))
                    .on_press(Message::RelaunchForRenderer)
                    .style(primary_button_style(p, 7.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ));
    }

    // 2. Theme Mode (5 MinDesign v3.2 Modes + Auto Windows) & Royal Iris + Shared Moods
    let is_vi = app.ui_is_vi();
    let studio = p.to_studio_theme();
    let stored_theme = app.store.ui_theme.as_str();
    let is_system_theme = stored_theme == "system";
    let win_theme_sub = if is_vi {
        if app.windows_uses_light {
            "Tự theo Windows (hiện: Vision Light)"
        } else {
            "Tự theo Windows (hiện: Vision Dark)"
        }
    } else if app.windows_uses_light {
        "Follow Windows (current: Vision Light)"
    } else {
        "Follow Windows (current: Vision Dark)"
    };
    let backdrop_tone = if app.backdrop_status.is_translucent_active() {
        PillTone::Ok
    } else if matches!(app.backdrop_status, minstudio_ui::BackdropStatus::OpaqueFallback) {
        PillTone::Warn
    } else {
        PillTone::Neutral
    };
    let preset_badge_label = if is_vi {
        app.layout_preset.label_vi()
    } else {
        app.layout_preset.label_en()
    };

    let theme_card = bento_card(
        p,
        column![
            row![
                text(if is_vi {
                    "Giao diện 5 chế độ vật liệu kính & Màu chủ đạo"
                } else {
                    "5 VisionOS Glass Modes & Signature Moods"
                })
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                status_pill(p, PillTone::Accent, preset_badge_label),
                status_pill(p, backdrop_tone, app.backdrop_status.label()),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                theme_mode_card(
                    p,
                    IconKind::Sparkles,
                    "Vision Glass (Tối)",
                    "Kính mờ xuyên thấu DWM Acrylic mặc định",
                    !is_system_theme && stored_theme == theme_mode_to_id(ThemeMode::VisionGlass),
                    theme_mode_to_id(ThemeMode::VisionGlass),
                ),
                theme_mode_card(
                    p,
                    IconKind::Sun,
                    "Vision Glass (Sáng)",
                    "Kính mờ sương trắng xuyên thấu ban ngày",
                    !is_system_theme
                        && stored_theme == theme_mode_to_id(ThemeMode::VisionGlassLight),
                    theme_mode_to_id(ThemeMode::VisionGlassLight),
                ),
                theme_mode_card(
                    p,
                    IconKind::Monitor,
                    "Theo Windows",
                    win_theme_sub,
                    is_system_theme,
                    "system",
                ),
            ]
            .spacing(8),
            row![
                theme_mode_card(
                    p,
                    IconKind::Moon,
                    "Obsidian Aurora",
                    "Cực quang tối đặc, chiều sâu tương phản cao",
                    !is_system_theme
                        && stored_theme == theme_mode_to_id(ThemeMode::ObsidianAurora),
                    theme_mode_to_id(ThemeMode::ObsidianAurora),
                ),
                theme_mode_card(
                    p,
                    IconKind::Sun,
                    "Luminous Pearl",
                    "Ngọc trai sáng đặc thanh lịch ban ngày",
                    !is_system_theme && stored_theme == theme_mode_to_id(ThemeMode::LuminousPearl),
                    theme_mode_to_id(ThemeMode::LuminousPearl),
                ),
                theme_mode_card(
                    p,
                    IconKind::Feather,
                    "Optical Lite",
                    "Sắc nét không shader, siêu tiết kiệm pin",
                    !is_system_theme && stored_theme == theme_mode_to_id(ThemeMode::OpticalLite),
                    theme_mode_to_id(ThemeMode::OpticalLite),
                ),
            ]
            .spacing(8),
            text("Màu nhấn Signature (Royal Iris #6366F1 → #22D3EE) & Shared Moods (đồng bộ Dashboard, AI Bar & Caret HUD)")
                .size(11.5)
                .color(p.text_secondary),
            accent_swatches_row(app, p),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 3. Cài đặt Kính mờ (Glass Clarity & Menu Frost — MinDesign v3.1)
    let frost_pct = (app.glass.backdrop_frost * 100.0).round() as u32;
    let menu_pct = (app.glass.menu_expanded_frost * 100.0).round() as u32;
    let clear_preset = GlassSettings::clear();
    let balanced_preset = GlassSettings::balanced();
    let frosted_preset = GlassSettings::frosted();

    let is_clear = (app.glass.backdrop_frost - clear_preset.backdrop_frost).abs() < 0.03
        && app.glass.blur_mode == clear_preset.blur_mode;
    let is_balanced = (app.glass.backdrop_frost - balanced_preset.backdrop_frost).abs() < 0.03
        && app.glass.blur_mode == balanced_preset.blur_mode;
    let is_frosted = (app.glass.backdrop_frost - frosted_preset.backdrop_frost).abs() < 0.03
        && app.glass.blur_mode == frosted_preset.blur_mode;

    let mut glass_col = column![
        row![
            icon(IconKind::Sliders, 15.0, p.accent_text),
            text(if is_vi {
                "Cài đặt Kính mờ (Glass Clarity & Menu Frost)"
            } else {
                "Glass Clarity & Expanded Dock Frost"
            })
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            space::horizontal(),
            status_pill(p, backdrop_tone, app.backdrop_status.label()),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            button(
                text(if is_vi { "Siêu trong" } else { "Ultra Clear" })
                    .size(12.0)
                    .font(semibold_font())
            )
            .padding(Padding::from([6, 14]))
            .style(ghost_btn_style(studio, is_clear, 999.0))
            .on_press(Message::SetGlassPreset(clear_preset)),
            button(
                text(if is_vi { "Cân bằng" } else { "Balanced" })
                    .size(12.0)
                    .font(semibold_font())
            )
            .padding(Padding::from([6, 14]))
            .style(ghost_btn_style(studio, is_balanced, 999.0))
            .on_press(Message::SetGlassPreset(balanced_preset)),
            button(
                text(if is_vi { "Mờ sâu" } else { "Deep Frost" })
                    .size(12.0)
                    .font(semibold_font())
            )
            .padding(Padding::from([6, 14]))
            .style(ghost_btn_style(studio, is_frosted, 999.0))
            .on_press(Message::SetGlassPreset(frosted_preset)),
            space::horizontal(),
            button(
                text(if is_vi {
                    BackdropBlurMode::Win11Acrylic.label_vi()
                } else {
                    BackdropBlurMode::Win11Acrylic.label_en()
                })
                .size(11.5)
                .font(semibold_font())
            )
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(
                studio,
                app.glass.blur_mode == BackdropBlurMode::Win11Acrylic,
                999.0,
            ))
            .on_press(Message::SetBlurMode(BackdropBlurMode::Win11Acrylic)),
            button(
                text(if is_vi {
                    BackdropBlurMode::ClearGlass.label_vi()
                } else {
                    BackdropBlurMode::ClearGlass.label_en()
                })
                .size(11.5)
                .font(semibold_font())
            )
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(
                studio,
                app.glass.blur_mode == BackdropBlurMode::ClearGlass,
                999.0,
            ))
            .on_press(Message::SetBlurMode(BackdropBlurMode::ClearGlass)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(
            column![
                row![
                    column![
                        text("Độ mờ nền (Backdrop Frost)")
                            .size(12.0)
                            .font(semibold_font())
                            .color(p.text_primary),
                        text("Thấp = xuyên thấu rõ hình nền & cửa sổ phía sau · Cao = mờ sâu êm mắt")
                            .size(11.0)
                            .color(p.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    text(format!("{frost_pct}%"))
                        .size(12.5)
                        .font(mono_font())
                        .color(p.accent_text),
                ]
                .align_y(Alignment::Center),
                slider(0.0..=1.0, app.glass.backdrop_frost, Message::SetBackdropFrost)
                    .step(0.01_f32)
                    .style(glass_slider_style(studio)),
                row![
                    column![
                        text("Độ đục Menu mở rộng (Expanded Menu Frost)")
                            .size(12.0)
                            .font(semibold_font())
                            .color(p.text_primary),
                        text("Tự tăng độ đục khi di chuột mở rộng Left Floating Dock để chữ Tiếng Việt luôn sắc nét")
                            .size(11.0)
                            .color(p.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    text(format!("{menu_pct}%"))
                        .size(12.5)
                        .font(mono_font())
                        .color(p.accent_text),
                ]
                .align_y(Alignment::Center),
                slider(
                    0.65..=0.98,
                    app.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(studio)),
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .padding(Padding::from([12, 14]))
        .style(recessed_container_style(p, 12.0)),
    ]
    .spacing(10);

    if app.render_lite() {
        glass_col = glass_col.push(
            text("Đang chạy chế độ Siêu nhẹ (tiny-skia CPU · 0 MB VRAM) — cửa sổ dùng nền đặc an toàn không tốn GPU.")
                .size(11.0)
                .color(p.text_muted),
        );
    } else if !app.effective_theme_mode().is_translucent() {
        glass_col = glass_col.push(
            text("Mẹo: chọn Vision Glass (Tối) hoặc Vision Glass (Sáng) để kích hoạt kính xuyên thấu Windows 11 DWM Acrylic / 0-Blur.")
                .size(11.0)
                .color(p.text_muted),
        );
    }

    let glass_card = bento_card(p, glass_col).width(Length::Fill);

    column![
        bento_card(p, perf_col).width(Length::Fill),
        theme_card,
        glass_card,
    ]
    .spacing(12)
    .padding(Padding {
        top: 0.0,
        right: 4.0,
        bottom: 8.0,
        left: 0.0,
    })
    .into()
}

fn view_convert_profiles<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let qc_label = app.platform().quick_convert_hotkey.display_label();

    // 1. Multi-line Charset & Case Converter Card (`BUG-05`, `FEAT-03`, `FEAT-13`)
    let mut conv_col = column![
        row![
            text("Chuyển mã Tiếng Việt & Kiểu chữ")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            status_pill(p, PillTone::Neutral, format!("Phím tắt: {qc_label}")),
            space::horizontal(),
            button(text("Dán & Chuyển nhanh").size(11.5).font(semibold_font()))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvPasteAndRun)
                .style(primary_button_style(p, 7.0)),
            button(text("Sao chép kết quả").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvCopyOutput)
                .style(secondary_button_style(p, 7.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            pick_list(
                &CharsetOpt::ALL[..],
                Some(app.conv_source),
                Message::ConvSourceChanged,
            )
            .text_size(12.0)
            .padding(Padding::from([6, 9]))
            .width(Length::Fill)
            .style(pick_list_style(p))
            .menu_style(pick_list_menu_style(p)),
            button(text("⇄").size(13.0).font(bold_font()))
                .padding(Padding::from([6, 10]))
                .on_press(Message::ConvSwapCharsets)
                .style(secondary_button_style(p, 7.0)),
            pick_list(
                &CharsetOpt::ALL[..],
                Some(app.conv_target),
                Message::ConvTargetChanged,
            )
            .text_size(12.0)
            .padding(Padding::from([6, 9]))
            .width(Length::Fill)
            .style(pick_list_style(p))
            .menu_style(pick_list_menu_style(p)),
            pick_list(
                &CaseOpt::ALL[..],
                Some(app.conv_case),
                Message::ConvCaseChanged,
            )
            .text_size(12.0)
            .padding(Padding::from([6, 9]))
            .width(Length::Fill)
            .style(pick_list_style(p))
            .menu_style(pick_list_menu_style(p)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            toggler(app.conv_strip_diacritics)
                .label("Loại bỏ toàn bộ dấu tiếng Việt")
                .size(17.0)
                .text_size(11.5)
                .on_toggle(Message::ConvStripChanged)
                .style(toggler_style(p)),
            space::horizontal(),
            button(text("Tự nhận diện mã").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvAutoDetect)
                .style(secondary_button_style(p, 7.0)),
            button(text("Xoá").size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvClear)
                .style(secondary_button_style(p, 7.0)),
            button(text("Chuyển mã").size(11.5).font(semibold_font()))
                .padding(Padding::from([5, 12]))
                .on_press(Message::ConvRun)
                .style(primary_button_style(p, 7.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if let Some(hint) = &app.conv_detected_hint {
        conv_col = conv_col.push(status_pill(p, PillTone::Ok, hint.as_str()));
    }

    conv_col = conv_col.push(
        row![
            column![
                text("Văn bản gốc (nhiều dòng)").size(11.0).color(p.text_muted),
                text_editor(&app.conv_input_content)
                    .placeholder("Dán hoặc nhập văn bản cần chuyển mã (Unicode, VNI, TCVN3, CP1258)...")
                    .on_action(Message::ConvInputAction)
                    .height(Length::Fixed(110.0))
                    .size(12.5)
                    .padding(Padding::from([8, 10]))
                    .style(text_editor_style(p, 8.0)),
            ]
            .spacing(4)
            .width(Length::Fill),
            column![
                text("Kết quả (có thể bôi đen sao chép)")
                    .size(11.0)
                    .color(p.text_muted),
                text_editor(&app.conv_output_content)
                    .placeholder("Kết quả chuyển mã sẽ hiển thị tại đây...")
                    .on_action(Message::ConvOutputAction)
                    .height(Length::Fixed(110.0))
                    .size(12.5)
                    .padding(Padding::from([8, 10]))
                    .style(text_editor_style(p, 8.0)),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(10),
    );

    let conv_card = bento_card(p, conv_col).width(Length::Fill);

    // 2. Profile Manager & Backup Card (friendly Vietnamese labels + 2-step delete confirm — `BUG-20`)
    let mut prof_list = column![].spacing(6).width(Length::Fill);
    for prof in &app.store.profiles {
        let is_active = prof.id == app.store.active_profile_id;
        let is_confirming = app.profile_confirm_delete.as_deref() == Some(prof.id.as_str());
        let id_switch = prof.id.clone();
        let id_req = prof.id.clone();
        let id_del = prof.id.clone();

        let mut row_p = row![
            column![
                row![
                    text(prof.name.as_str())
                        .size(12.5)
                        .font(semibold_font())
                        .color(p.text_primary),
                    if is_active {
                        status_pill(p, PillTone::Accent, "Đang dùng")
                    } else {
                        status_pill(p, PillTone::Neutral, "Sẵn sàng")
                    },
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(format!(
                    "{} · {} gõ tắt · {} quy tắc app",
                    input_method_vn_name(prof.engine.input_method),
                    prof.snippets.len(),
                    prof.platform.per_app_rules.len()
                ))
                .size(11.0)
                .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if !is_active {
            row_p = row_p.push(
                button(text("Kích hoạt").size(11.5).font(semibold_font()))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::SwitchProfile(id_switch))
                    .style(secondary_button_style(p, 7.0)),
            );
        }
        if app.store.profiles.len() > 1 {
            if is_confirming {
                row_p = row_p
                    .push(
                        button(text("Huỷ").size(11.0))
                            .padding(Padding::from([5, 8]))
                            .on_press(Message::CancelDeleteProfile)
                            .style(secondary_button_style(p, 7.0)),
                    )
                    .push(
                        button(text("Xác nhận xoá").size(11.0).font(semibold_font()))
                            .padding(Padding::from([5, 9]))
                            .on_press(Message::DeleteProfile(id_del))
                            .style(danger_button_style(p, 7.0)),
                    );
            } else {
                row_p = row_p.push(
                    button(icon(IconKind::Trash, 13.0, p.err))
                        .padding(Padding::from([5, 7]))
                        .on_press(Message::RequestDeleteProfile(id_req))
                        .style(danger_button_style(p, 7.0)),
                );
            }
        }

        prof_list = prof_list.push(
            container(row_p)
                .width(Length::Fill)
                .padding(Padding::from([8, 12]))
                .style(recessed_container_style(p, 10.0)),
        );
    }

    let profile_card = bento_card(
        p,
        column![
            row![
                text("Quản lý Hồ sơ & Sao lưu (.minkey.json)")
                    .size(13.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                button(text("Nhập sao lưu").size(11.5))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::ImportProfileRequested)
                    .style(secondary_button_style(p, 7.0)),
                button(text("Xuất sao lưu").size(11.5))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::ExportProfileRequested)
                    .style(secondary_button_style(p, 7.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            prof_list,
            row![
                text_input("Tên hồ sơ mới (vd: Văn phòng, Game thủ)...", &app.new_profile_name)
                    .on_input(Message::NewProfileNameChanged)
                    .on_submit(Message::CreateProfile)
                    .size(12.0)
                    .padding(Padding::from([7, 10]))
                    .width(Length::Fill)
                    .style(text_input_style(p, 8.0)),
                button(text("Tạo hồ sơ").size(12.0).font(semibold_font()))
                    .padding(Padding::from([7, 12]))
                    .on_press(Message::CreateProfile)
                    .style(primary_button_style(p, 8.0)),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    column![conv_card, profile_card]
        .spacing(12)
        .padding(Padding {
            top: 0.0,
            right: 4.0,
            bottom: 8.0,
            left: 0.0,
        })
        .into()
}

fn view_windows_updates<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let desired_elevate = app.effective_auto_elevate();
    let needs_sync = app
        .autostart
        .needs_sync(desired_elevate, app.store.start_minimized_to_tray);

    // 1. Windows Startup & Admin Privilege Card (`BUG-04`)
    let method_label = if !app.autostart.enabled {
        "Chưa kích hoạt"
    } else if app.autostart.elevated_task {
        "Task Scheduler (Admin)"
    } else {
        "Registry HKCU\\Run"
    };
    let portable_restricted = !minkey_platform_win::can_use_elevated_auto_start();

    let mut win_col = column![
        row![
            icon(IconKind::Shield, 15.0, if app.is_admin { p.ok } else { p.warn }),
            text("Quyền Administrator & Khởi động cùng Windows")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            status_pill(
                p,
                if app.is_admin { PillTone::Ok } else { PillTone::Warn },
                if app.is_admin {
                    "Đang chạy quyền Admin"
                } else {
                    "Chế độ chuẩn (Standard)"
                },
            ),
            space::horizontal(),
            if !app.is_admin {
                Element::from(
                    button(text("Khởi chạy quyền Admin").size(11.5).font(semibold_font()))
                        .padding(Padding::from([5, 11]))
                        .on_press(Message::RelaunchAsAdmin)
                        .style(primary_button_style(p, 7.0)),
                )
            } else {
                Element::from(space::horizontal().width(Length::Fixed(1.0)))
            },
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            status_pill(p, PillTone::Neutral, format!("Cơ chế: {method_label}")),
            if app.autostart_busy {
                status_pill(p, PillTone::Accent, "Đang đồng bộ Windows...")
            } else if app.autostart.elevated_task_access_denied {
                status_pill(p, PillTone::Warn, "Cần quyền Admin để đọc tác vụ nâng cao")
            } else if portable_restricted {
                status_pill(p, PillTone::Warn, "Portable: chỉ hỗ trợ quyền Standard")
            } else {
                status_pill(p, PillTone::Ok, "Program Files (được bảo vệ bởi Admin)")
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        switch_row(
            p,
            "Khởi động cùng Windows",
            "Tự động bật bộ gõ ngay khi đăng nhập vào máy tính",
            app.autostart.enabled,
            Message::ToggleAutoStart,
        ),
        switch_row(
            p,
            "Ẩn xuống khay hệ thống khi mở máy (--minimized)",
            "Chạy nền siêu nhẹ ở System Tray, không hiện cửa sổ gây phiền",
            app.store.start_minimized_to_tray,
            Message::SetStartMinimized,
        ),
        switch_row(
            p,
            "Tự động nâng quyền Administrator (Task Scheduler)",
            "Cho phép gõ tiếng Việt ngay trong Task Manager, Terminal & Game quyền Admin không cần hỏi UAC",
            app.store.auto_elevate_admin,
            Message::SetAutoElevate,
        ),
    ]
    .spacing(8);

    if app.is_portable {
        win_col = win_col.push(switch_row(
            p,
            "Lưu cấu hình Portable ngay cạnh tệp .exe",
            "Tạo minkey_profiles.json trong cùng thư mục để mang MinKey theo USB giữa nhiều máy tính",
            app.portable_local_config,
            Message::TogglePortableLocalConfig,
        ));
    }

    if needs_sync {
        win_col = win_col.push(banner(
            p,
            PillTone::Warn,
            row![
                text("Tác vụ khởi động trong Windows chưa khớp cài đặt hiện tại.")
                    .size(11.5)
                    .color(p.warn)
                    .width(Length::Fill),
                button(text("Đồng bộ ngay").size(11.5).font(semibold_font()))
                    .padding(Padding::from([5, 10]))
                    .on_press_maybe((!app.autostart_busy).then_some(Message::SyncAutoStartNow))
                    .style(primary_button_style(p, 7.0)),
            ]
            .align_y(Alignment::Center),
        ));
    }

    // 2. Updates & Security Card
    let upd_col = column![
        row![
            icon(IconKind::Update, 15.0, p.accent_text),
            text("Cập nhật tự động (Xác thực chữ ký Ed25519)")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                PillTone::Neutral,
                if app.is_portable {
                    "Bản Portable"
                } else {
                    "Bản cài đặt (Installer)"
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        switch_row(
            p,
            "Tự động kiểm tra bản cập nhật trên GitHub Releases",
            "Kiểm tra ngầm an toàn, mọi gói tải về đều xác thực đồng thời chữ ký Ed25519, phiên bản và tên tệp",
            app.store.auto_check_updates,
            Message::SetAutoCheckUpdates,
        ),
        row![
            button(
                text(if app.checking_update {
                    "Đang kiểm tra..."
                } else {
                    "Kiểm tra cập nhật ngay"
                })
                .size(12.0)
                .font(semibold_font()),
            )
            .padding(Padding::from([6, 12]))
            .on_press_maybe((!app.checking_update).then_some(Message::CheckUpdatesNow(true)))
            .style(primary_button_style(p, 8.0)),
            if let Some(upd) = &app.available_update {
                Element::from(
                    button(text(format!("Cài đặt v{}", upd.latest_version)).size(12.0))
                        .padding(Padding::from([6, 12]))
                        .on_press(Message::OpenUpdateModal)
                        .style(secondary_button_style(p, 8.0)),
                )
            } else {
                Element::from(space::horizontal().width(Length::Fixed(1.0)))
            },
            space::horizontal(),
            text(
                app.update_status_msg
                    .as_deref()
                    .unwrap_or("Chưa kiểm tra thủ công trong phiên này")
            )
            .size(11.5)
            .color(p.text_secondary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    // 3. Typing Stats & Diagnostic Log Viewer Card (`FEAT-11`)
    let stats = &app.store.typing_stats;
    let diag_card = bento_card(
        p,
        column![
            row![
                icon(IconKind::FileText, 15.0, p.accent_text),
                text("Thống kê gõ phím & Nhật ký Chẩn đoán")
                    .size(13.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                button(text("Đặt lại thống kê").size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::ResetTypingStats)
                    .style(secondary_button_style(p, 7.0)),
                button(text("Làm mới log").size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::RefreshDiagnosticLogs)
                    .style(secondary_button_style(p, 7.0)),
                button(text("Xoá log").size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::ClearDiagnosticLogs)
                    .style(secondary_button_style(p, 7.0)),
                button(text("Xuất báo cáo").size(11.0).font(semibold_font()))
                    .padding(Padding::from([4, 10]))
                    .on_press(Message::ExportDiagnosticReport)
                    .style(primary_button_style(p, 7.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                stat_tile(p, "Từ Tiếng Việt", stats.vietnamese_words.to_string()),
                stat_tile(p, "Smart EN Restore", stats.english_restores.to_string()),
                stat_tile(p, "Gõ tắt đã bung", stats.snippet_expansions.to_string()),
                stat_tile(p, "Ký tự tiết kiệm", stats.chars_saved.to_string()),
            ]
            .spacing(8),
            text(format!("Tệp nhật ký: {}", diagnostics::log_file_path().display()))
                .size(10.5)
                .font(mono_font())
                .color(p.text_muted),
            container(
                scrollable(
                    text(app.diagnostics_log_text.as_str())
                        .size(11.0)
                        .font(mono_font())
                        .color(p.text_secondary),
                )
                .width(Length::Fill)
                .height(Length::Fixed(110.0))
                .style(scrollable_style(p)),
            )
            .width(Length::Fill)
            .padding(Padding::from([8, 10]))
            .style(recessed_container_style(p, 9.0)),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 4. About MinKey Card
    let about_card = bento_card(
        p,
        row![
            brand_emblem(p, 38.0),
            column![
                text(format!(
                    "MinKey v{} — MinDesign v3.2 Ultra-Minimal Focus (100% Native Rust)",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(13.5)
                .font(bold_font())
                .color(p.text_primary),
                text("Phát triển bởi Quốc Minh · Không dùng WebView · Xác thực chữ ký Ed25519")
                    .size(11.5)
                    .color(p.text_secondary),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text("GitHub Releases").size(11.5))
                .padding(Padding::from([6, 11]))
                .on_press(Message::OpenExternalUrl(GITHUB_RELEASES_URL.to_string()))
                .style(secondary_button_style(p, 8.0)),
            button(
                row![
                    icon(IconKind::Power, 13.0, p.err),
                    text("Thoát hẳn").size(11.5),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([6, 11]))
            .on_press(Message::QuitApp)
            .style(danger_button_style(p, 8.0)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill);

    column![
        bento_card(p, win_col).width(Length::Fill),
        bento_card(p, upd_col).width(Length::Fill),
        diag_card,
        about_card,
    ]
    .spacing(12)
    .padding(Padding {
        top: 0.0,
        right: 4.0,
        bottom: 8.0,
        left: 0.0,
    })
    .into()
}

fn stat_tile<'a>(p: PaletteTokens, label: &'static str, value: String) -> Element<'a, Message> {
    container(
        column![
            text(value)
                .size(16.0)
                .font(bold_font())
                .color(p.accent_text),
            text(label).size(10.5).color(p.text_muted),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding(Padding::from([8, 10]))
    .style(recessed_container_style(p, 9.0))
    .into()
}

fn perf_tier_card<'a>(
    p: PaletteTokens,
    title: &'static str,
    subtitle: &'static str,
    selected: bool,
    mode: &'static str,
) -> Element<'a, Message> {
    button(
        column![
            text(title)
                .size(12.5)
                .font(semibold_font())
                .color(if selected {
                    p.accent_text
                } else {
                    p.text_primary
                }),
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
    .on_press(Message::SetPerformanceMode(mode.to_string()))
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
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn theme_mode_card<'a>(
    p: PaletteTokens,
    icon_kind: IconKind,
    title: &'static str,
    subtitle: &'a str,
    selected: bool,
    theme_id: &'static str,
) -> Element<'a, Message> {
    button(
        row![
            icon(
                icon_kind,
                18.0,
                if selected {
                    p.accent_text
                } else {
                    p.text_secondary
                },
            ),
            column![
                text(title)
                    .size(12.5)
                    .font(semibold_font())
                    .color(if selected {
                        p.accent_text
                    } else {
                        p.text_primary
                    }),
                text(subtitle)
                    .size(11.0)
                    .color(if selected {
                        p.text_secondary
                    } else {
                        p.text_muted
                    }),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 12]))
    .on_press(Message::SetTheme(theme_id.to_string()))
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
                radius: 10.0.into(),
            },
            ..button::Style::default()
        }
    })
    .into()
}

fn accent_swatches_row<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let active = app.accent_id();
    let make_btn = |acc: AccentId| -> Element<'a, Message> {
        let swatch_pal = PaletteTokens::build(p.is_dark, acc, p.is_lite);
        let selected = acc == active;
        let dot_color = swatch_pal.accent;

        let dot = container(if selected {
            Element::from(icon(IconKind::Check, 11.0, swatch_pal.text_on_accent))
        } else {
            Element::from(space::horizontal())
        })
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(dot_color)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

        button(
            row![
                dot,
                text(acc.label())
                    .size(12.0)
                    .font(if selected {
                        semibold_font()
                    } else {
                        iced::Font::with_name("Segoe UI")
                    })
                    .color(if selected {
                        swatch_pal.accent_text
                    } else {
                        p.text_primary
                    }),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(Padding::from([8, 10]))
        .on_press(Message::SetAccent(acc))
        .style(move |_, status| {
            let bg = if selected {
                swatch_pal.accent_soft
            } else if matches!(status, button::Status::Hovered) {
                p.bg_bento_hover
            } else {
                p.bg_recessed
            };
            let border_c = if selected {
                swatch_pal.accent_border
            } else {
                p.border_subtle
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.text_primary,
                border: Border {
                    color: border_c,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
    };

    column![
        row![
            make_btn(AccentId::ALL[0]),
            make_btn(AccentId::ALL[1]),
            make_btn(AccentId::ALL[2]),
        ]
        .spacing(8)
        .width(Length::Fill),
        row![
            make_btn(AccentId::ALL[3]),
            make_btn(AccentId::ALL[4]),
            make_btn(AccentId::ALL[5]),
        ]
        .spacing(8)
        .width(Length::Fill),
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}
