use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, slider, space, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minkey_core::InputMethod;
use minstudio_ui::theme::{ghost_btn_style, glass_elevated_style, glass_slider_style};
use minstudio_ui::{BackdropBlurMode, GlassSettings, StudioTheme};

use crate::app::{
    COMMAND_PALETTE_INPUT_ID, Message, MinKeyApp, NavTab, SystemSubTab, ToastTone,
};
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
    let all_commands: Vec<(&'static str, &'static str, Message)> = if is_vi {
        vec![
            (
                "Chuyển nhanh Tiếng Việt / Tiếng Anh",
                "VI / EN",
                Message::ToggleVietnamese,
            ),
            (
                "Đổi ngôn ngữ giao diện (Tiếng Việt / English)",
                "Ngôn ngữ",
                Message::ToggleUiLanguage,
            ),
            (
                "Chuyển mã nhanh Clipboard (tự nhận diện bảng mã)",
                "Clipboard",
                Message::QuickConvertClipboardNow,
            ),
            (
                "Chuyển nhanh chế độ hiệu năng (Auto / Lite / Quality)",
                "Hiệu năng",
                Message::CyclePerformanceMode,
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
                "Chuyển giao diện 5 chế độ Kính / Sáng / Tối",
                "Giao diện",
                Message::ToggleTheme,
            ),
            (
                "Mở Cài đặt Kính mờ & Độ xuyên thấu",
                "Kính mờ",
                Message::ToggleGlassPanel,
            ),
            (
                "Chọn kiểu gõ Telex",
                "Bộ gõ",
                Message::SetInputMethod(InputMethod::Telex),
            ),
            (
                "Chọn kiểu gõ Simple Telex",
                "Bộ gõ",
                Message::SetInputMethod(InputMethod::SimpleTelex),
            ),
            (
                "Chọn kiểu gõ VNI",
                "Bộ gõ",
                Message::SetInputMethod(InputMethod::Vni),
            ),
            ("Mở AI Command Bar", "AI", Message::OpenAiBar),
            (
                "Làm mới Keyboard Hook (Khắc phục kẹt phím)",
                "Hệ thống",
                Message::ReinstallHook,
            ),
            (
                "Mở tab Tập trung (Điều khiển)",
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
            ("Thoát hẳn MinKey", "Hệ thống", Message::QuitApp),
        ]
    } else {
        vec![
            (
                "Toggle Vietnamese / English Input",
                "VI / EN",
                Message::ToggleVietnamese,
            ),
            (
                "Switch UI Language (Vietnamese / English)",
                "Language",
                Message::ToggleUiLanguage,
            ),
            (
                "Quick Convert Clipboard Charset (Auto-detect)",
                "Clipboard",
                Message::QuickConvertClipboardNow,
            ),
            (
                "Cycle Performance Mode (Auto / Lite / Quality)",
                "Perf",
                Message::CyclePerformanceMode,
            ),
            (
                "Enable Ultra-Lite Mode (tiny-skia — 0 MB VRAM)",
                "Perf",
                Message::SetPerformanceMode("lite".to_string()),
            ),
            (
                "Enable Full Quality GPU Mode (wgpu)",
                "Perf",
                Message::SetPerformanceMode("quality".to_string()),
            ),
            (
                "Cycle 5 VisionOS Glass / Light / Dark Theme Modes",
                "Theme",
                Message::ToggleTheme,
            ),
            (
                "Open Glass Clarity & Menu Frost Settings",
                "Glass",
                Message::ToggleGlassPanel,
            ),
            (
                "Switch Input Method to Telex",
                "Engine",
                Message::SetInputMethod(InputMethod::Telex),
            ),
            (
                "Switch Input Method to Simple Telex",
                "Engine",
                Message::SetInputMethod(InputMethod::SimpleTelex),
            ),
            (
                "Switch Input Method to VNI",
                "Engine",
                Message::SetInputMethod(InputMethod::Vni),
            ),
            ("Open Inline AI Command Bar", "AI", Message::OpenAiBar),
            (
                "Reinstall Keyboard Hook (Recover Stuck Keys)",
                "System",
                Message::ReinstallHook,
            ),
            (
                "Go to Focus Control Dashboard",
                "Navigate",
                Message::SelectTab(NavTab::Control),
            ),
            (
                "Go to IME Engine Settings",
                "Navigate",
                Message::SelectTab(NavTab::Engine),
            ),
            (
                "Go to Smart Per-App Rules",
                "Navigate",
                Message::SelectTab(NavTab::Apps),
            ),
            (
                "Go to Dynamic Snippets & Macros",
                "Navigate",
                Message::SelectTab(NavTab::Snippets),
            ),
            (
                "Go to AI Inline Assistant",
                "Navigate",
                Message::SelectTab(NavTab::Ai),
            ),
            (
                "Go to Charset Converter & Profiles",
                "Navigate",
                Message::SelectSystemSubTab(SystemSubTab::ConvertProfiles),
            ),
            (
                "Check for MinKey Updates",
                "Update",
                Message::CheckUpdatesNow(true),
            ),
            ("Quit MinKey Completely", "System", Message::QuitApp),
        ]
    };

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
    let t = p.to_studio_theme();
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
                    iced::Font::with_name("Segoe UI")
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
                text(if is_vi {
                    "Không tìm thấy lệnh phù hợp."
                } else {
                    "No matching commands found."
                })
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
                    if is_vi {
                        "Gõ lệnh nhanh (↑↓ chọn, Enter chạy, Esc đóng)..."
                    } else {
                        "Type a command (↑↓ navigate, Enter run, Esc close)..."
                    },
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
    .padding(16)
    .style(move |th| {
        if p.is_lite {
            container::Style {
                background: Some(Background::Color(p.bg_overlay)),
                text_color: Some(p.text_primary),
                border: Border {
                    color: p.border_strong,
                    width: 1.0,
                    radius: 18.0.into(),
                },
                shadow: p.popover_shadow(),
                snap: true,
            }
        } else {
            glass_elevated_style(t)(th)
        }
    });

    backdrop_wrap(p, modal_card.into(), true)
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
        let status_label = prog.message.clone().unwrap_or_else(|| {
            if let Some(total) = prog.total_bytes {
                let dl_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                let tot_mb = total as f64 / (1024.0 * 1024.0);
                format!("Đang tải: {dl_mb:.1} / {tot_mb:.1} MB ({pct:.0}%)")
            } else {
                let dl_mb = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                if dl_mb > 0.05 {
                    format!("Đang tải: {dl_mb:.1} MB...")
                } else {
                    "Đang xử lý gói cập nhật...".to_string()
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
                button(text("Tải thủ công trên GitHub").size(11.0).font(semibold_font()))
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
            bottom: 82.0,
            left: 24.0,
        })
        .into()
}

/* ============================================================================
   VisionOS Floating Glass Clarity & Expanded Menu Frost Popover
   ============================================================================ */

#[allow(dead_code)]
pub fn glass_settings_popover<'a>(
    app: &'a MinKeyApp,
    t: StudioTheme,
    p: PaletteTokens,
) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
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

    let card = opaque(
        mouse_area(
            container(
                column![
                    row![
                        text(if is_vi {
                            "Cài đặt Kính mờ & Độ xuyên thấu"
                        } else {
                            "Glass Clarity & Menu Frost Settings"
                        })
                        .size(14.5)
                        .font(bold_font())
                        .color(t.text_primary),
                        space::horizontal(),
                        status_pill(p, PillTone::Accent, app.backdrop_status.label()),
                        button(text("✕").size(11.0))
                            .padding(Padding::from([4, 9]))
                            .style(ghost_btn_style(t, false, 999.0))
                            .on_press(Message::CloseOverlays),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    row![
                        button(
                            text(if is_vi { "Siêu trong" } else { "Ultra Clear" })
                                .size(11.5)
                                .font(semibold_font())
                        )
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, is_clear, 999.0))
                        .on_press(Message::SetGlassPreset(clear_preset)),
                        button(
                            text(if is_vi { "Cân bằng" } else { "Balanced" })
                                .size(11.5)
                                .font(semibold_font())
                        )
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, is_balanced, 999.0))
                        .on_press(Message::SetGlassPreset(balanced_preset)),
                        button(
                            text(if is_vi { "Mờ sâu" } else { "Deep Frost" })
                                .size(11.5)
                                .font(semibold_font())
                        )
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(t, is_frosted, 999.0))
                        .on_press(Message::SetGlassPreset(frosted_preset)),
                    ]
                    .spacing(8),
                    row![
                        button(
                            text(if is_vi {
                                BackdropBlurMode::Win11Acrylic.label_vi()
                            } else {
                                BackdropBlurMode::Win11Acrylic.label_en()
                            })
                            .size(11.5)
                        )
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(
                            t,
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
                        )
                        .padding(Padding::from([6, 12]))
                        .style(ghost_btn_style(
                            t,
                            app.glass.blur_mode == BackdropBlurMode::ClearGlass,
                            999.0,
                        ))
                        .on_press(Message::SetBlurMode(BackdropBlurMode::ClearGlass)),
                    ]
                    .spacing(8),
                    column![
                        row![
                            text(if is_vi {
                                "Độ mờ nền (thấp = nhìn rõ desktop & app sau)"
                            } else {
                                "Backdrop Frost (lower = clearer desktop & apps behind)"
                            })
                            .size(11.5)
                            .color(t.text_primary),
                            space::horizontal(),
                            text(format!("{frost_pct}%"))
                                .size(11.5)
                                .font(semibold_font())
                                .color(t.accent_text),
                        ],
                        slider(
                            0.0..=1.0,
                            app.glass.backdrop_frost,
                            Message::SetBackdropFrost,
                        )
                        .step(0.01_f32)
                        .style(glass_slider_style(t)),
                    ]
                    .spacing(5),
                    column![
                        row![
                            text(if is_vi {
                                "Độ đục Menu mở rộng (cao = chữ sắc nét)"
                            } else {
                                "Expanded Dock Frost (higher = crisper menu legibility)"
                            })
                            .size(11.5)
                            .color(t.text_primary),
                            space::horizontal(),
                            text(format!("{menu_pct}%"))
                                .size(11.5)
                                .font(semibold_font())
                                .color(t.accent_text),
                        ],
                        slider(
                            0.65..=0.98,
                            app.glass.menu_expanded_frost,
                            Message::SetMenuExpandedFrost,
                        )
                        .step(0.01_f32)
                        .style(glass_slider_style(t)),
                    ]
                    .spacing(5),
                ]
                .spacing(11),
            )
            .width(Length::Fixed(500.0))
            .padding(18)
            .style(glass_elevated_style(t)),
        )
        .on_press(Message::NoOp),
    );

    opaque(
        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 16.0,
                    bottom: 84.0,
                    left: 16.0,
                }),
        )
        .on_press(Message::CloseOverlays),
    )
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
