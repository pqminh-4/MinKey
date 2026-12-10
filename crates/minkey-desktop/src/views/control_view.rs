use iced::widget::{button, column, container, pick_list, row, space, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use minkey_core::{InputMethod, Tone, ToneStyle};

use crate::app::{CharsetOpt, Message, MinKeyApp};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, ghost_button_style, pick_list_menu_style, pick_list_style,
    recessed_container_style, secondary_button_style, text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, bold_font, mono_font, quick_toggle_tile, segmented_bar,
    semibold_font, status_pill,
};
use crate::widgets::keycap_switch::tactile_keycap_vi;

const METHOD_SEGMENTS: [(InputMethod, &str); 5] = [
    (InputMethod::Telex, "Telex"),
    (InputMethod::SimpleTelex, "Simple"),
    (InputMethod::Vni, "VNI"),
    (InputMethod::Viqr, "VIQR"),
    (InputMethod::Custom, "Tuỳ chỉnh"),
];

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let eng = app.engine();
    let plat = app.platform();
    let vi = eng.vietnamese_enabled;

    let mut root = column![].spacing(12).width(Length::Fill).height(Length::Fill);

    // Optional Active Bypass Warning Banner
    if let Some(reason) = &app.bypass_reason {
        root = root.push(banner(
            p,
            PillTone::Warn,
            row![
                text(format!("Đang tạm ngưng bộ gõ: {reason}"))
                    .size(12.0)
                    .font(semibold_font())
                    .color(p.warn),
                space::horizontal(),
                text("Gõ vẫn hoạt động trong ô thử bên dưới")
                    .size(11.0)
                    .color(p.text_secondary),
            ]
            .align_y(Alignment::Center),
        ));
    }

    // -------------------------------------------------------------------------
    // ROW 1: Left Hero Bento Tile (55%) + Right 2x2 Control Center Grid (45%)
    // -------------------------------------------------------------------------
    let keycap = tactile_keycap_vi(vi, p, Message::ToggleVietnamese);

    let hotkey_hint = match (plat.ctrl_shift_toggle, plat.alt_z_toggle) {
        (true, true) => "Ctrl+Shift · Alt+Z",
        (true, false) => "Ctrl+Shift",
        (false, true) => "Alt+Z",
        (false, false) => "Chưa đặt phím tắt",
    };

    let fg_label = if app.current_app.exe_name.is_empty() {
        "Toàn hệ thống".to_string()
    } else {
        app.current_app.exe_name.clone()
    };

    let tone_btn_label = match eng.tone_style {
        ToneStyle::Modern => "Dấu mới: hoà",
        ToneStyle::Traditional => "Dấu cũ: hòa",
    };

    let charset_picker = pick_list(
        &CharsetOpt::ALL[..],
        Some(CharsetOpt(eng.charset)),
        Message::SetCharset,
    )
    .text_size(12.0)
    .padding(Padding::from([6, 10]))
    .width(Length::Fill)
    .style(pick_list_style(p))
    .menu_style(pick_list_menu_style(p));

    let tone_toggle = button(text(tone_btn_label).size(12.0).font(semibold_font()))
        .padding(Padding::from([6, 10]))
        .on_press(Message::ToggleToneStyle)
        .style(secondary_button_style(p, 8.0));

    let hero_meta = column![
        row![
            text(if vi {
                "Tiếng Việt đang bật"
            } else {
                "Chế độ Tiếng Anh"
            })
            .size(17.5)
            .font(bold_font())
            .color(p.text_primary),
            space::horizontal(),
            status_pill(
                p,
                if vi { PillTone::Accent } else { PillTone::Neutral },
                hotkey_hint,
            ),
        ]
        .align_y(Alignment::Center),
        text(format!("Nhấn phím VI/EN để chuyển nhanh · {fg_label}"))
            .size(11.5)
            .color(p.text_secondary),
        space::vertical().height(Length::Fixed(6.0)),
        row![charset_picker, tone_toggle]
            .spacing(8)
            .align_y(Alignment::Center),
    ]
    .spacing(4)
    .width(Length::Fill);

    let method_bar = segmented_bar(
        p,
        &METHOD_SEGMENTS,
        eng.input_method,
        Message::SetInputMethod,
        true,
    );

    let hero_bento = bento_card(
        p,
        column![
            row![keycap, hero_meta]
                .spacing(16)
                .align_y(Alignment::Center),
            space::vertical(),
            column![
                row![
                    text("KIỂU GÕ HOẠT ĐỘNG")
                        .size(10.0)
                        .font(semibold_font())
                        .color(p.text_muted),
                    space::horizontal(),
                    button(text("Chi tiết ›").size(11.0).color(p.accent_text))
                        .padding(Padding::from([1, 4]))
                        .on_press(Message::SelectTab(crate::app::NavTab::Engine))
                        .style(ghost_button_style(p, 5.0)),
                ]
                .align_y(Alignment::Center),
                method_bar,
            ]
            .spacing(6),
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .width(Length::FillPortion(56))
    .height(Length::Fixed(224.0));

    // Right 2x2 Quick Toggle Tiles (Apple Control Center inspired)
    let tile_smart_en = quick_toggle_tile(
        p,
        IconKind::SmartEn,
        "Smart English",
        "Tự giữ từ tiếng Anh",
        eng.smart_english_restore,
        Message::SetSmartEnglish,
    );
    let tile_per_app = quick_toggle_tile(
        p,
        IconKind::Layers,
        "Theo ứng dụng",
        "Tự nhớ VI/EN mỗi app",
        plat.smart_per_app_enabled,
        Message::SetSmartPerApp,
    );
    let tile_hud = quick_toggle_tile(
        p,
        IconKind::CaretHud,
        "Caret HUD",
        "Nhãn VI/EN gần con trỏ",
        plat.show_floating_hud,
        Message::SetShowFloatingHud,
    );
    let tile_game = quick_toggle_tile(
        p,
        IconKind::Gamepad,
        "Chế độ Game",
        "Tạm ngưng toàn màn hình",
        plat.game_fullscreen_bypass,
        Message::SetGameBypass,
    );

    let right_grid = column![
        row![tile_smart_en, tile_per_app]
            .spacing(10)
            .height(Length::Fill),
        row![tile_hud, tile_game].spacing(10).height(Length::Fill),
    ]
    .spacing(10)
    .width(Length::FillPortion(44))
    .height(Length::Fixed(224.0));

    root = root.push(row![hero_bento, right_grid].spacing(12).width(Length::Fill));

    // -------------------------------------------------------------------------
    // ROW 2: Full-width Live Typing Sandbox + 5-Slot Phonological AST + LED
    // -------------------------------------------------------------------------
    let led_dot = container(space::horizontal())
        .width(Length::Fixed(7.0))
        .height(Length::Fixed(7.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.ok)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let latency_label = if app.last_latency_us == 0 {
        "<20 µs · Native Rust".to_string()
    } else {
        format!("{} µs · Native Rust", app.last_latency_us)
    };

    let hook_refresh_btn = button(
        row![
            icon(IconKind::Refresh, 12.0, p.text_secondary),
            text("Làm mới Hook").size(11.5),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding(Padding::from([5, 10]))
    .on_press(Message::ReinstallHook)
    .style(secondary_button_style(p, 8.0));

    let sandbox_header = row![
        text("Thử gõ trực tiếp")
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
        status_pill(
            p,
            if app.live_word.is_empty() {
                PillTone::Neutral
            } else {
                PillTone::Accent
            },
            if app.live_word.is_empty() {
                "Âm tiết: chờ gõ".to_string()
            } else {
                format!("Âm tiết: {}", app.live_word)
            },
        ),
        space::horizontal(),
        container(
            row![
                led_dot,
                text(latency_label)
                    .size(11.0)
                    .font(mono_font())
                    .color(p.text_secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 9]))
        .style(recessed_container_style(p, 999.0)),
        hook_refresh_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let sandbox_input = text_input(
        "Gõ thử ngay tại đây (ví dụ: tieengs Vieejt, windows, hnay)...",
        &app.sandbox_text,
    )
    .on_input(Message::SandboxTextChanged)
    .size(14.5)
    .padding(Padding::from([10, 12]))
    .width(Length::Fill)
    .style(text_input_style(p, 10.0));

    let clear_btn = button(text("Xoá").size(12.0))
        .padding(Padding::from([9, 12]))
        .on_press(Message::SandboxClear)
        .style(secondary_button_style(p, 9.0));

    let sample_row = row![
        text("Gợi ý:").size(11.0).color(p.text_muted),
        sample_chip(p, "Tiếng Việt mượt mà"),
        sample_chip(p, "windows / coffee"),
        sample_chip(p, "hoà · khoẻ · thuỷ"),
        space::horizontal(),
        button(
            row![
                icon(IconKind::Sparkles, 12.0, p.accent_text),
                text("Thử AI Bar").size(11.5).color(p.accent_text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 9]))
        .on_press(Message::OpenAiBar)
        .style(ghost_button_style(p, 7.0)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    // 5 Phonological AST breakdown pills
    let (init_s, med_s, nuc_s, coda_s, tone_s) = match &app.live_breakdown {
        Some(b) => (
            non_empty_or_dash(&b.initial),
            non_empty_or_dash(&b.medial),
            non_empty_or_dash(&b.nucleus),
            non_empty_or_dash(&b.coda),
            tone_vn_label(b.tone),
        ),
        None => ("—", "—", "—", "—", "Ngang"),
    };

    let ast_row = row![
        ast_slot(p, "ÂM ĐẦU", init_s, false),
        ast_slot(p, "ÂM ĐỆM", med_s, false),
        ast_slot(p, "ÂM CHÍNH", nuc_s, nuc_s != "—"),
        ast_slot(p, "ÂM CUỐI", coda_s, false),
        ast_slot(p, "THANH ĐIỆU", tone_s, tone_s != "Ngang"),
    ]
    .spacing(8)
    .width(Length::Fill);

    let sandbox_bento = bento_card(
        p,
        column![
            sandbox_header,
            row![sandbox_input, clear_btn]
                .spacing(8)
                .align_y(Alignment::Center),
            sample_row,
            space::vertical(),
            ast_row,
        ]
        .spacing(10)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    root = root.push(sandbox_bento);

    root.into()
}

fn sample_chip<'a>(p: PaletteTokens, label: &'static str) -> Element<'a, Message> {
    button(text(label).size(11.0).color(p.text_secondary))
        .padding(Padding::from([3, 8]))
        .on_press(Message::SandboxInsertSample(label.to_string()))
        .style(move |_, status| {
            let bg = if matches!(status, button::Status::Hovered) {
                p.bg_elevated
            } else {
                p.bg_recessed
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: p.text_secondary,
                border: Border {
                    color: p.border_subtle,
                    width: 1.0,
                    radius: 999.0.into(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

fn ast_slot<'a>(
    p: PaletteTokens,
    label: &'static str,
    value: &'a str,
    highlight: bool,
) -> Element<'a, Message> {
    let val_color: Color = if highlight {
        p.accent_text
    } else if value == "—" {
        p.text_muted
    } else {
        p.text_primary
    };
    let border_c = if highlight {
        p.accent_border
    } else {
        p.border_subtle
    };
    let bg = if highlight { p.accent_soft } else { p.bg_recessed };

    container(
        column![
            text(label)
                .size(9.5)
                .font(semibold_font())
                .color(p.text_muted),
            text(value)
                .size(13.5)
                .font(if highlight { bold_font() } else { mono_font() })
                .color(val_color),
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([7, 8]))
    .align_x(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_c,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn non_empty_or_dash(s: &str) -> &str {
    if s.is_empty() { "—" } else { s }
}

fn tone_vn_label(tone: Tone) -> &'static str {
    match tone {
        Tone::Ngang => "Ngang",
        Tone::Sac => "Sắc (´)",
        Tone::Huyen => "Huyền (`)",
        Tone::Hoi => "Hỏi (̉)",
        Tone::Nga => "Ngã (~)",
        Tone::Nang => "Nặng (.)",
    }
}
