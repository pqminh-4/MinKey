use iced::widget::{
    button, column, container, pick_list, row, scrollable, space, text, text_editor, text_input,
    toggler,
};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minkey_platform_win::BackdropStatus;

use crate::app::{CaseOpt, CharsetOpt, Message, MinKeyApp, SystemSubTab};
use crate::diagnostics;
use crate::i18n::{backdrop_status_label, hotkey_display_localized, input_method_name, tr};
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
    let is_vi = app.ui_is_vi();
    let sub_items = SystemSubTab::items(is_vi);
    let sub_bar = segmented_bar(
        p,
        &sub_items,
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
    let is_vi = app.ui_is_vi();
    let hw = &app.hw_profile;
    let ram_label = if hw.total_ram_mb == 0 {
        "— GB RAM".to_string()
    } else {
        let gb = (hw.total_ram_mb as f64 / 1024.0).round() as u64;
        format!("{gb} GB RAM")
    };
    let os_name = if hw.os_build == 0 {
        tr(
            is_vi,
            "Windows (chưa xác định bản dựng)",
            "Windows (unknown build)",
        )
        .to_string()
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
    let backdrop_tone = match app.backdrop_status {
        BackdropStatus::AcrylicActive | BackdropStatus::MicaFallback => PillTone::Ok,
        BackdropStatus::Disabled => PillTone::Neutral,
        BackdropStatus::OpaqueFallback => PillTone::Warn,
    };

    // 1. Performance Mode 3-tier Bento Card
    let perf = app.store.performance_mode.as_str();
    let mut hw_header = row![
        text(format!(
            "{os_name} · {ram_label} · {} {}",
            hw.logical_cpus,
            tr(is_vi, "luồng CPU", "CPU threads")
        ))
        .size(12.0)
        .font(semibold_font())
        .color(p.text_primary),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if hw.is_remote_desktop {
        hw_header = hw_header.push(status_pill(p, PillTone::Warn, "Remote Desktop"));
    }
    hw_header = hw_header.push(space::horizontal()).push(status_pill(
        p,
        backdrop_tone,
        backdrop_status_label(app.backdrop_status, is_vi),
    ));

    let hw_footer = row![
        text(hw.recommendation_reason_localized(is_vi))
            .size(11.5)
            .color(p.text_secondary)
            .width(Length::Fill),
        text(active_renderer)
            .size(11.0)
            .font(mono_font())
            .color(p.accent_text),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut perf_col = column![
        row![
            text(tr(
                is_vi,
                "Chế độ hiệu năng (Tối ưu cho máy cấu hình yếu)",
                "Performance mode (Optimized for low-spec PCs)",
            ))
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
                if app.renderer_restart_needed() {
                    if app.is_lite() {
                        tr(is_vi, "Chờ khởi động lại → Siêu nhẹ", "Restart pending → Lite")
                            .to_string()
                    } else {
                        tr(
                            is_vi,
                            "Chờ khởi động lại → Đẹp đầy đủ",
                            "Restart pending → Quality GPU",
                        )
                        .to_string()
                    }
                } else {
                    format!(
                        "{}: {}",
                        tr(is_vi, "Đang áp dụng", "Active"),
                        if app.is_lite() {
                            tr(is_vi, "Siêu nhẹ", "Lite CPU")
                        } else {
                            tr(is_vi, "Đẹp đầy đủ", "Quality GPU")
                        }
                    )
                },
            ),
        ]
        .align_y(Alignment::Center),
        row![
            perf_tier_card(
                p,
                tr(is_vi, "Tự động", "Auto"),
                tr(
                    is_vi,
                    "Đo phần cứng (RAM, CPU, Windows) để tự chọn mức tối ưu",
                    "Detects RAM, CPU & Windows build to pick the best tier",
                ),
                perf == "auto",
                "auto",
            ),
            perf_tier_card(
                p,
                tr(is_vi, "Đẹp đầy đủ (GPU)", "Full Quality (GPU)"),
                tr(
                    is_vi,
                    "wgpu GPU + Win11 DirectComposition Glass & đổ bóng mềm",
                    "wgpu GPU + Win11 DirectComposition Glass & soft elevation",
                ),
                perf == "quality",
                "quality",
            ),
            perf_tier_card(
                p,
                tr(is_vi, "Siêu nhẹ (Lite CPU)", "Ultra-Light (Lite CPU)"),
                tr(
                    is_vi,
                    "tiny-skia 0 MB VRAM, nền đặc sắc nét cho máy RAM thấp",
                    "tiny-skia 0 MB VRAM, crisp opaque surfaces for low-RAM PCs",
                ),
                perf == "lite",
                "lite",
            ),
        ]
        .spacing(8),
        container(
            column![hw_header, hw_footer].spacing(4),
        )
        .width(Length::Fill)
        .padding(Padding::from([10, 12]))
        .style(recessed_container_style(p, 10.0)),
    ]
    .spacing(10);

    if app.renderer_restart_needed() {
        perf_col = perf_col.push(banner(
            p,
            PillTone::Warn,
            row![
                text(tr(
                    is_vi,
                    "Cần khởi động lại nhanh MinKey để chuyển hẳn giữa wgpu GPU và tiny-skia CPU (0 MB VRAM).",
                    "Quick restart required to switch fully between wgpu GPU and tiny-skia CPU (0 MB VRAM).",
                ))
                .size(11.5)
                .color(p.warn)
                .width(Length::Fill),
                button(
                    text(tr(is_vi, "Khởi động lại ngay", "Restart Now"))
                        .size(11.5)
                        .font(semibold_font()),
                )
                .padding(Padding::from([5, 11]))
                .on_press(Message::RelaunchForRenderer)
                .style(primary_button_style(p, 7.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ));
    }

    // 2. Theme Mode (Dark / Light / System Windows 11), Language Switcher (VI / EN) & 5 Accent Swatches
    let theme_mode = app.store.ui_theme.as_str();
    let win_theme_sub = if app.windows_uses_light {
        tr(
            is_vi,
            "Tự đổi theo Windows (hiện tại: Sáng)",
            "Follows Windows (currently: Light)",
        )
    } else {
        tr(
            is_vi,
            "Tự đổi theo Windows (hiện tại: Tối)",
            "Follows Windows (currently: Dark)",
        )
    };
    let lang_items = [("vi", "Tiếng Việt"), ("en", "English")];
    let current_lang = if is_vi { "vi" } else { "en" };
    let lang_bar = segmented_bar(
        p,
        &lang_items,
        current_lang,
        |code| Message::SetLanguage(code.to_string()),
        false,
    );

    let theme_card = bento_card(
        p,
        column![
            row![
                text(tr(
                    is_vi,
                    "Giao diện, Ngôn ngữ & Bảng màu chủ đạo",
                    "Appearance, Language & Accent Palette",
                ))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                text(tr(is_vi, "Ngôn ngữ:", "Language:"))
                    .size(11.5)
                    .color(p.text_secondary),
                lang_bar,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                theme_mode_card(
                    p,
                    IconKind::Moon,
                    tr(is_vi, "Tối · Graphite", "Dark · Graphite"),
                    tr(
                        is_vi,
                        "Bề mặt than chì trung tính, tập trung ban đêm",
                        "Neutral dark charcoal surfaces for low-light focus",
                    ),
                    theme_mode == "dark",
                    "dark",
                ),
                theme_mode_card(
                    p,
                    IconKind::Sun,
                    tr(is_vi, "Sáng · Porcelain", "Light · Porcelain"),
                    tr(
                        is_vi,
                        "Nền sứ ấm thanh sạch, tương phản cao ban ngày",
                        "Warm porcelain surfaces with crisp daytime contrast",
                    ),
                    theme_mode == "light",
                    "light",
                ),
                theme_mode_card(
                    p,
                    IconKind::Monitor,
                    tr(is_vi, "Theo Windows", "System"),
                    win_theme_sub,
                    theme_mode == "system",
                    "system",
                ),
            ]
            .spacing(8),
            text(tr(
                is_vi,
                "Màu nhấn (đồng bộ tức thì cả Bảng điều khiển, AI Bar & Floating Caret HUD)",
                "Accent color (syncs instantly across Dashboard, AI Bar & Floating Caret HUD)",
            ))
            .size(11.5)
            .color(p.text_secondary),
            accent_swatches_row(app, p),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    column![bento_card(p, perf_col).width(Length::Fill), theme_card]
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
    let is_vi = app.ui_is_vi();
    let qc_label = hotkey_display_localized(&app.platform().quick_convert_hotkey, is_vi);
    let charset_opts = CharsetOpt::all(is_vi);
    let case_opts = CaseOpt::all(is_vi);

    // 1. Multi-line Charset & Case Converter Card (`BUG-05`, `FEAT-03`, `FEAT-13`)
    let mut conv_col = column![
        row![
            text(tr(
                is_vi,
                "Chuyển mã Tiếng Việt & Kiểu chữ",
                "Vietnamese Charset & Case Converter",
            ))
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            status_pill(
                p,
                PillTone::Neutral,
                format!("{}: {qc_label}", tr(is_vi, "Phím tắt", "Hotkey")),
            ),
            space::horizontal(),
            button(
                text(tr(is_vi, "Dán & Chuyển nhanh", "Paste & Convert"))
                    .size(11.5)
                    .font(semibold_font()),
            )
            .padding(Padding::from([5, 10]))
            .on_press(Message::ConvPasteAndRun)
            .style(primary_button_style(p, 7.0)),
            button(text(tr(is_vi, "Sao chép kết quả", "Copy Result")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvCopyOutput)
                .style(secondary_button_style(p, 7.0)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            pick_list(
                charset_opts,
                Some(CharsetOpt::new(app.conv_source.value, is_vi)),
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
                charset_opts,
                Some(CharsetOpt::new(app.conv_target.value, is_vi)),
                Message::ConvTargetChanged,
            )
            .text_size(12.0)
            .padding(Padding::from([6, 9]))
            .width(Length::Fill)
            .style(pick_list_style(p))
            .menu_style(pick_list_menu_style(p)),
            pick_list(
                case_opts,
                Some(CaseOpt::new(app.conv_case.value, is_vi)),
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
                .label(tr(
                    is_vi,
                    "Loại bỏ dấu tiếng Việt",
                    "Strip Vietnamese diacritics",
                ))
                .size(17.0)
                .text_size(11.5)
                .on_toggle(Message::ConvStripChanged)
                .style(toggler_style(p)),
            toggler(app.store.preserve_rtf_clipboard)
                .label(tr(
                    is_vi,
                    "Giữ định dạng RTF (Clipboard)",
                    "Preserve RTF formatting",
                ))
                .size(17.0)
                .text_size(11.5)
                .on_toggle(Message::SetPreserveRtfClipboard)
                .style(toggler_style(p)),
            space::horizontal(),
            button(text(tr(is_vi, "Tự nhận diện mã", "Auto-Detect")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvAutoDetect)
                .style(secondary_button_style(p, 7.0)),
            button(text(tr(is_vi, "Xoá", "Clear")).size(11.5))
                .padding(Padding::from([5, 10]))
                .on_press(Message::ConvClear)
                .style(secondary_button_style(p, 7.0)),
            button(
                text(tr(is_vi, "Chuyển mã", "Convert"))
                    .size(11.5)
                    .font(semibold_font()),
            )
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
                text(tr(
                    is_vi,
                    "Văn bản gốc (nhiều dòng)",
                    "Source text (multi-line)",
                ))
                .size(11.0)
                .color(p.text_muted),
                text_editor(&app.conv_input_content)
                    .placeholder(tr(
                        is_vi,
                        "Dán hoặc nhập văn bản cần chuyển mã (Unicode, VNI, TCVN3, CP1258)...",
                        "Paste or type text to convert (Unicode, VNI, TCVN3, CP1258)...",
                    ))
                    .on_action(Message::ConvInputAction)
                    .height(Length::Fixed(110.0))
                    .size(12.5)
                    .padding(Padding::from([8, 10]))
                    .style(text_editor_style(p, 8.0)),
            ]
            .spacing(4)
            .width(Length::Fill),
            column![
                text(tr(
                    is_vi,
                    "Kết quả (có thể bôi đen sao chép)",
                    "Output (selectable to copy)",
                ))
                .size(11.0)
                .color(p.text_muted),
                text_editor(&app.conv_output_content)
                    .placeholder(tr(
                        is_vi,
                        "Kết quả chuyển mã sẽ hiển thị tại đây...",
                        "Converted result will appear here...",
                    ))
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

    // 2. Profile Manager & Backup Card (friendly labels + 2-step delete confirm — `BUG-20`)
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
                        status_pill(p, PillTone::Accent, tr(is_vi, "Đang dùng", "Active"))
                    } else {
                        status_pill(p, PillTone::Neutral, tr(is_vi, "Sẵn sàng", "Ready"))
                    },
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(format!(
                    "{} · {} {} · {} {}",
                    input_method_name(prof.engine.input_method, is_vi),
                    prof.snippets.len(),
                    tr(is_vi, "gõ tắt", "snippets"),
                    prof.platform.per_app_rules.len(),
                    tr(is_vi, "quy tắc app", "app rules"),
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
                button(
                    text(tr(is_vi, "Kích hoạt", "Activate"))
                        .size(11.5)
                        .font(semibold_font()),
                )
                .padding(Padding::from([5, 10]))
                .on_press(Message::SwitchProfile(id_switch))
                .style(secondary_button_style(p, 7.0)),
            );
        }
        if app.store.profiles.len() > 1 {
            if is_confirming {
                row_p = row_p
                    .push(
                        button(text(tr(is_vi, "Huỷ", "Cancel")).size(11.0))
                            .padding(Padding::from([5, 8]))
                            .on_press(Message::CancelDeleteProfile)
                            .style(secondary_button_style(p, 7.0)),
                    )
                    .push(
                        button(
                            text(tr(is_vi, "Xác nhận xoá", "Confirm delete"))
                                .size(11.0)
                                .font(semibold_font()),
                        )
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
                text(tr(
                    is_vi,
                    "Quản lý Hồ sơ & Sao lưu (.minkey.json)",
                    "Profiles & Backup (.minkey.json)",
                ))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                button(text(tr(is_vi, "Nhập sao lưu", "Import Backup")).size(11.5))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::ImportProfileRequested)
                    .style(secondary_button_style(p, 7.0)),
                button(text(tr(is_vi, "Xuất sao lưu", "Export Backup")).size(11.5))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::ExportProfileRequested)
                    .style(secondary_button_style(p, 7.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            prof_list,
            row![
                text_input(
                    tr(
                        is_vi,
                        "Tên hồ sơ mới (vd: Văn phòng, Game thủ)...",
                        "New profile name (e.g. Office, Gaming)...",
                    ),
                    &app.new_profile_name,
                )
                .on_input(Message::NewProfileNameChanged)
                .on_submit(Message::CreateProfile)
                .size(12.0)
                .padding(Padding::from([7, 10]))
                .width(Length::Fill)
                .style(text_input_style(p, 8.0)),
                button(
                    text(tr(is_vi, "Tạo hồ sơ", "Create Profile"))
                        .size(12.0)
                        .font(semibold_font()),
                )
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
    let is_vi = app.ui_is_vi();
    let desired_elevate = app.effective_auto_elevate();
    let needs_sync = app
        .autostart
        .needs_sync(desired_elevate, app.store.start_minimized_to_tray);

    // 1. Windows Startup & Admin Privilege Card (`BUG-04`)
    let method_label = if !app.autostart.enabled {
        tr(is_vi, "Chưa kích hoạt", "Not enabled")
    } else if app.autostart.elevated_task {
        "Task Scheduler (Admin)"
    } else {
        "Registry HKCU\\Run"
    };
    let portable_restricted = !minkey_platform_win::can_use_elevated_auto_start();

    let mut win_col = column![
        row![
            icon(IconKind::Shield, 15.0, if app.is_admin { p.ok } else { p.warn }),
            text(tr(
                is_vi,
                "Quyền Administrator & Khởi động cùng Windows",
                "Administrator Privileges & Windows Startup",
            ))
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            status_pill(
                p,
                if app.is_admin { PillTone::Ok } else { PillTone::Warn },
                if app.is_admin {
                    tr(is_vi, "Đang chạy quyền Admin", "Running as Admin")
                } else {
                    tr(is_vi, "Chế độ chuẩn (Standard)", "Standard User")
                },
            ),
            space::horizontal(),
            if !app.is_admin {
                Element::from(
                    button(
                        text(tr(is_vi, "Khởi chạy quyền Admin", "Relaunch as Admin"))
                            .size(11.5)
                            .font(semibold_font()),
                    )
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
            status_pill(
                p,
                PillTone::Neutral,
                format!("{}: {method_label}", tr(is_vi, "Cơ chế", "Mechanism")),
            ),
            if app.autostart_busy {
                status_pill(
                    p,
                    PillTone::Accent,
                    tr(is_vi, "Đang đồng bộ Windows...", "Syncing with Windows..."),
                )
            } else if app.autostart.elevated_task_access_denied {
                status_pill(
                    p,
                    PillTone::Warn,
                    tr(
                        is_vi,
                        "Cần quyền Admin để đọc tác vụ nâng cao",
                        "Admin required to inspect elevated task",
                    ),
                )
            } else if portable_restricted {
                status_pill(
                    p,
                    PillTone::Warn,
                    tr(
                        is_vi,
                        "Portable: chỉ hỗ trợ quyền Standard",
                        "Portable: Standard User startup only",
                    ),
                )
            } else {
                status_pill(
                    p,
                    PillTone::Ok,
                    tr(
                        is_vi,
                        "Program Files (được bảo vệ bởi Admin)",
                        "Program Files (Admin-protected)",
                    ),
                )
            },
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        switch_row(
            p,
            tr(is_vi, "Khởi động cùng Windows", "Launch at Windows login"),
            tr(
                is_vi,
                "Tự động bật bộ gõ ngay khi đăng nhập vào máy tính",
                "Automatically start MinKey when signing into Windows",
            ),
            app.autostart.enabled,
            Message::ToggleAutoStart,
        ),
        switch_row(
            p,
            tr(
                is_vi,
                "Ẩn xuống khay hệ thống khi mở máy (--minimized)",
                "Start minimized to System Tray (--minimized)",
            ),
            tr(
                is_vi,
                "Chạy nền siêu nhẹ ở System Tray, không hiện cửa sổ gây phiền",
                "Runs silently in the System Tray without popping up the window",
            ),
            app.store.start_minimized_to_tray,
            Message::SetStartMinimized,
        ),
        switch_row(
            p,
            tr(
                is_vi,
                "Tự động nâng quyền Administrator (Task Scheduler)",
                "Auto-elevate as Administrator (Task Scheduler)",
            ),
            tr(
                is_vi,
                "Cho phép gõ tiếng Việt ngay trong Task Manager, Terminal & Game quyền Admin không cần hỏi UAC",
                "Enables Vietnamese typing in elevated Task Manager, Terminal & Games without UAC prompts",
            ),
            app.store.auto_elevate_admin,
            Message::SetAutoElevate,
        ),
    ]
    .spacing(8);

    if app.is_portable {
        win_col = win_col.push(switch_row(
            p,
            tr(
                is_vi,
                "Lưu cấu hình Portable ngay cạnh tệp .exe",
                "Store Portable config beside the .exe",
            ),
            tr(
                is_vi,
                "Tạo minkey_profiles.json trong cùng thư mục để mang MinKey theo USB giữa nhiều máy tính",
                "Creates minkey_profiles.json next to the binary for USB portability",
            ),
            app.portable_local_config,
            Message::TogglePortableLocalConfig,
        ));
    }

    if needs_sync {
        win_col = win_col.push(banner(
            p,
            PillTone::Warn,
            row![
                text(tr(
                    is_vi,
                    "Tác vụ khởi động trong Windows chưa khớp cài đặt hiện tại.",
                    "Windows startup task is out of sync with current settings.",
                ))
                .size(11.5)
                .color(p.warn)
                .width(Length::Fill),
                button(
                    text(tr(is_vi, "Đồng bộ ngay", "Sync Now"))
                        .size(11.5)
                        .font(semibold_font()),
                )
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
            text(tr(
                is_vi,
                "Cập nhật tự động (Xác thực chữ ký Ed25519)",
                "Automatic Updates (Ed25519 Signed)",
            ))
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                PillTone::Neutral,
                if app.is_portable {
                    tr(is_vi, "Bản Portable", "Portable Build")
                } else {
                    tr(is_vi, "Bản cài đặt (Installer)", "Installed Build")
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        switch_row(
            p,
            tr(
                is_vi,
                "Tự động kiểm tra bản cập nhật trên GitHub Releases",
                "Automatically check GitHub Releases for updates",
            ),
            tr(
                is_vi,
                "Kiểm tra ngầm an toàn, mọi gói tải về đều xác thực đồng thời chữ ký Ed25519, phiên bản và tên tệp",
                "Checks silently in the background; every download verifies Ed25519 signature, version & filename",
            ),
            app.store.auto_check_updates,
            Message::SetAutoCheckUpdates,
        ),
        row![
            button(
                text(if app.checking_update {
                    tr(is_vi, "Đang kiểm tra...", "Checking...")
                } else {
                    tr(is_vi, "Kiểm tra cập nhật ngay", "Check for Updates")
                })
                .size(12.0)
                .font(semibold_font()),
            )
            .padding(Padding::from([6, 12]))
            .on_press_maybe((!app.checking_update).then_some(Message::CheckUpdatesNow(true)))
            .style(primary_button_style(p, 8.0)),
            if let Some(upd) = &app.available_update {
                Element::from(
                    button(
                        text(format!(
                            "{} v{}",
                            tr(is_vi, "Cài đặt", "Install"),
                            upd.latest_version
                        ))
                        .size(12.0),
                    )
                    .padding(Padding::from([6, 12]))
                    .on_press(Message::OpenUpdateModal)
                    .style(secondary_button_style(p, 8.0)),
                )
            } else {
                Element::from(space::horizontal().width(Length::Fixed(1.0)))
            },
            space::horizontal(),
            text(app.update_status_msg.as_deref().unwrap_or(tr(
                is_vi,
                "Chưa kiểm tra thủ công trong phiên này",
                "Not checked manually this session",
            )))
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
                text(tr(
                    is_vi,
                    "Thống kê gõ phím & Nhật ký Chẩn đoán",
                    "Typing Statistics & Diagnostic Logs",
                ))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                button(text(tr(is_vi, "Đặt lại thống kê", "Reset Stats")).size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::ResetTypingStats)
                    .style(secondary_button_style(p, 7.0)),
                button(text(tr(is_vi, "Làm mới log", "Refresh Log")).size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::RefreshDiagnosticLogs)
                    .style(secondary_button_style(p, 7.0)),
                button(text(tr(is_vi, "Xoá log", "Clear Log")).size(11.0))
                    .padding(Padding::from([4, 9]))
                    .on_press(Message::ClearDiagnosticLogs)
                    .style(secondary_button_style(p, 7.0)),
                button(
                    text(tr(is_vi, "Xuất báo cáo", "Export Report"))
                        .size(11.0)
                        .font(semibold_font()),
                )
                .padding(Padding::from([4, 10]))
                .on_press(Message::ExportDiagnosticReport)
                .style(primary_button_style(p, 7.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                stat_tile(
                    p,
                    tr(is_vi, "Từ Tiếng Việt", "Vietnamese Words"),
                    stats.vietnamese_words.to_string(),
                ),
                stat_tile(p, "Smart EN Restore", stats.english_restores.to_string()),
                stat_tile(
                    p,
                    tr(is_vi, "Gõ tắt đã bung", "Snippets Expanded"),
                    stats.snippet_expansions.to_string(),
                ),
                stat_tile(
                    p,
                    tr(is_vi, "Ký tự tiết kiệm", "Keystrokes Saved"),
                    stats.chars_saved.to_string(),
                ),
            ]
            .spacing(8),
            text(format!(
                "{}: {}",
                tr(is_vi, "Tệp nhật ký", "Log file"),
                diagnostics::log_file_path().display()
            ))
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
                    "MinKey v{} — Crafted Studio (100% Native Rust)",
                    env!("CARGO_PKG_VERSION")
                ))
                .size(13.5)
                .font(bold_font())
                .color(p.text_primary),
                text(tr(
                    is_vi,
                    "Phát triển bởi Quốc Minh · Không dùng WebView · Xác thực chữ ký Ed25519",
                    "Crafted by Quốc Minh · Zero WebView · Ed25519 Signed OTA",
                ))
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
                    text(tr(is_vi, "Thoát hẳn", "Quit")).size(11.5),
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
    .height(Length::Fixed(80.0))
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
    let mut r = row![].spacing(8).width(Length::Fill);

    for acc in AccentId::ALL {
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

        let btn = button(
            row![
                dot,
                text(acc.label())
                    .size(12.0)
                    .font(if selected {
                        semibold_font()
                    } else {
                        iced::Font::with_name("Inter")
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
        });
        r = r.push(btn);
    }

    r.into()
}
