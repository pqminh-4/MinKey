use iced::widget::{button, column, container, pick_list, row, scrollable, space, text, text_input, toggler};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::app::{CaseOpt, CharsetOpt, Message, MinKeyApp, SystemSubTab};
use crate::icons::{IconKind, icon};
use crate::theme::{
    AccentId, PaletteTokens, danger_button_style, pick_list_menu_style, pick_list_style,
    primary_button_style, recessed_container_style, scrollable_style, secondary_button_style,
    text_input_style, toggler_style,
};
use crate::updater::GITHUB_RELEASES_URL;
use crate::widgets::bento::{
    PillTone, banner, bento_card, bold_font, mono_font, segmented_bar, semibold_font, status_pill,
    switch_row,
};
use crate::widgets::liquid_orb::brand_emblem;

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let sub_bar = segmented_bar(
        p,
        &SystemSubTab::ITEMS,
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
    let ram_gb = (hw.total_ram_mb as f64 / 1024.0).round() as u64;
    let os_name = if hw.is_windows_11 {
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
    let mut perf_col = column![
        row![
            text("Chế độ hiệu năng (Tối ưu cho máy cấu hình yếu)")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                if app.is_lite() { PillTone::Ok } else { PillTone::Accent },
                format!(
                    "Đang áp dụng: {}",
                    if app.is_lite() { "Siêu nhẹ" } else { "Đẹp đầy đủ" }
                ),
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
                row![
                    text(format!("{os_name} · {ram_gb} GB RAM · {} luồng CPU", hw.logical_cpus))
                        .size(12.0)
                        .font(semibold_font())
                        .color(p.text_primary),
                    space::horizontal(),
                    text(format!("Renderer: {active_renderer}"))
                        .size(11.5)
                        .font(mono_font())
                        .color(p.accent_text),
                ]
                .align_y(Alignment::Center),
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
        perf_col = perf_col.push(banner(
            p,
            PillTone::Warn,
            row![
                text("Cần khởi động lại nhanh MinKey để chuyển hẳn giữa wgpu GPU và tiny-skia CPU (0 MB VRAM).")
                    .size(11.5)
                    .color(p.warn)
                    .width(Length::Fill),
                button(text("Khởi động lại ngay").size(11.5).font(semibold_font()))
                    .padding(Padding::from([5, 11]))
                    .on_press(Message::RelaunchForRenderer)
                    .style(primary_button_style(p, 7.0)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ));
    }

    // 2. Theme Mode & 5 Accent Swatches
    let theme_card = bento_card(
        p,
        column![
            text("Giao diện & Bảng màu chủ đạo")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            row![
                theme_mode_card(
                    p,
                    IconKind::Moon,
                    "Tối · Liquid Glass Cobalt",
                    "Kính mờ sapphire sâu đa tầng, êm mắt và nổi bật vào ban đêm",
                    app.is_dark(),
                    "dark",
                ),
                theme_mode_card(
                    p,
                    IconKind::Sun,
                    "Sáng · Liquid Glass Glacial",
                    "Kính mờ sương băng trong trẻo, sắc nét dưới ánh sáng ban ngày",
                    !app.is_dark(),
                    "light",
                ),
            ]
            .spacing(10),
            text("Màu nhấn (đồng bộ tức thì cả Bảng điều khiển & Floating Caret HUD)")
                .size(11.5)
                .color(p.text_secondary),
            accent_swatches_row(app, p),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    column![bento_card(p, perf_col).width(Length::Fill), theme_card]
        .spacing(12)
        .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })
        .into()
}

fn view_convert_profiles<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    // 1. Charset & Case Converter Card
    let conv_card = bento_card(
        p,
        column![
            row![
                text("Chuyển mã Tiếng Việt & Kiểu chữ")
                    .size(13.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                button(text("Dán Clipboard & Chuyển").size(11.5).font(semibold_font()))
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
                pick_list(&CharsetOpt::ALL[..], Some(app.conv_source), Message::ConvSourceChanged)
                    .text_size(12.0)
                    .padding(Padding::from([6, 9]))
                    .width(Length::Fill)
                    .style(pick_list_style(p))
                    .menu_style(pick_list_menu_style(p)),
                button(text("⇄").size(13.0).font(bold_font()))
                    .padding(Padding::from([6, 10]))
                    .on_press(Message::ConvSwapCharsets)
                    .style(secondary_button_style(p, 7.0)),
                pick_list(&CharsetOpt::ALL[..], Some(app.conv_target), Message::ConvTargetChanged)
                    .text_size(12.0)
                    .padding(Padding::from([6, 9]))
                    .width(Length::Fill)
                    .style(pick_list_style(p))
                    .menu_style(pick_list_menu_style(p)),
                pick_list(&CaseOpt::ALL[..], Some(app.conv_case), Message::ConvCaseChanged)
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
                button(text("Xoá").size(11.5))
                    .padding(Padding::from([5, 10]))
                    .on_press(Message::ConvClear)
                    .style(secondary_button_style(p, 7.0)),
                button(text("Chuyển mã").size(11.5).font(semibold_font()))
                    .padding(Padding::from([5, 12]))
                    .on_press(Message::ConvRun)
                    .style(primary_button_style(p, 7.0)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                column![
                    text("Văn bản gốc").size(11.0).color(p.text_muted),
                    text_input("Dán hoặc nhập văn bản cần chuyển mã...", &app.conv_input)
                        .on_input(Message::ConvInputChanged)
                        .on_submit(Message::ConvRun)
                        .size(12.5)
                        .padding(Padding::from([8, 10]))
                        .width(Length::Fill)
                        .style(text_input_style(p, 8.0)),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Kết quả").size(11.0).color(p.text_muted),
                    container(
                        text(if app.conv_output.is_empty() {
                            "Kết quả chuyển mã sẽ hiển thị tại đây..."
                        } else {
                            app.conv_output.as_str()
                        })
                        .size(12.5)
                        .color(if app.conv_output.is_empty() {
                            p.text_muted
                        } else {
                            p.text_primary
                        }),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([8, 10]))
                    .style(recessed_container_style(p, 8.0)),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 2. Profile Manager & Backup Card
    let mut prof_list = column![].spacing(6).width(Length::Fill);
    for prof in &app.store.profiles {
        let is_active = prof.id == app.store.active_profile_id;
        let id_switch = prof.id.clone();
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
                    "{:?} · {} gõ tắt · {} quy tắc app",
                    prof.engine.input_method,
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
            row_p = row_p.push(
                button(icon(IconKind::Trash, 13.0, p.err))
                    .padding(Padding::from([5, 7]))
                    .on_press(Message::DeleteProfile(id_del))
                    .style(danger_button_style(p, 7.0)),
            );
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
        .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })
        .into()
}

fn view_windows_updates<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let needs_sync = app.autostart.needs_sync(
        app.store.auto_elevate_admin,
        app.store.start_minimized_to_tray,
    );

    // 1. Windows Startup & Admin Privilege Card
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
                    .on_press(Message::SyncAutoStartNow)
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
            "Kiểm tra ngầm an toàn, mọi gói tải về đều được xác thực chữ ký mật mã Ed25519",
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

    // 3. About MinKey Card
    let about_card = bento_card(
        p,
        row![
            brand_emblem(p, 38.0),
            column![
                text(format!("MinKey v{} — Liquid Glass Studio (100% Native Rust)", env!("CARGO_PKG_VERSION")))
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
        about_card,
    ]
    .spacing(12)
    .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })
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
                .color(if selected { p.text_secondary } else { p.text_muted }),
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
    subtitle: &'static str,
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
                .color(if selected { p.text_secondary } else { p.text_muted }),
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
    let mut r = row![].spacing(8).width(Length::Fill);

    for acc in AccentId::ALL {
        let swatch_pal = PaletteTokens::build(p.is_dark, acc, p.is_lite);
        let selected = acc == active;
        let dot_color = swatch_pal.accent;

        let dot = container(if selected {
            Element::from(icon(IconKind::Check, 11.0, Color::WHITE))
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
        });

        r = r.push(btn);
    }

    r.into()
}
