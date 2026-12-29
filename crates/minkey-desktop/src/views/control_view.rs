use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding, Shadow};
use minkey_core::{InputMethod, Tone};

use crate::app::{Message, MinKeyApp, NavTab};
use crate::i18n::{charset_short, input_method_name, tone_label, tr};
use crate::icons::IconKind;
use crate::theme::{PaletteTokens, ghost_button_style, sandbox_input_style, secondary_button_style};
use crate::widgets::bento::{
    PillTone, banner, bold_font, glass_feature_tile, mono_font, optical_glass_card, segmented_bar,
    semibold_font, status_pill,
};
use crate::widgets::liquid_orb::liquid_vi_orb;

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
    let eng = app.engine();
    let plat = app.platform();
    let vi = eng.vietnamese_enabled;

    let hero_methods: [(InputMethod, &str); 4] = [
        (InputMethod::Telex, "Telex"),
        (InputMethod::Vni, "VNI"),
        (InputMethod::Viqr, "VIQR"),
        (InputMethod::Custom, tr(is_vi, "Tuỳ chỉnh", "Custom")),
    ];

    let mut root = column![].spacing(14).width(Length::Fill).height(Length::Fill);

    // Optional Active Bypass Warning Banner
    if let Some(reason) = &app.bypass_reason {
        root = root.push(banner(
            p,
            PillTone::Warn,
            row![
                text(if is_vi {
                    format!("Đang tạm ngưng bộ gõ: {reason}")
                } else {
                    format!("IME paused: {reason}")
                })
                .size(12.0)
                .font(semibold_font())
                .color(p.warn),
                space::horizontal(),
                text(tr(
                    is_vi,
                    "Gõ vẫn hoạt động bình thường trong ô thử bên dưới",
                    "Typing still works inside the test box below",
                ))
                .size(11.0)
                .color(p.text_secondary),
            ]
            .align_y(Alignment::Center),
        ));
    }

    // -------------------------------------------------------------------------
    // ROW 1: Single-Row Sequoia Tactile Hero Card (94px)
    // -------------------------------------------------------------------------
    let orb = liquid_vi_orb(vi, p, Message::ToggleVietnamese);

    let method_name = input_method_name(eng.input_method, is_vi);
    let charset_lbl = charset_short(eng.charset);
    let hotkey_hint = plat.vi_toggle_hotkey_summary_localized(is_vi);

    let method_control: Element<'a, Message> = if eng.input_method == InputMethod::SimpleTelex {
        row![
            status_pill(p, PillTone::Accent, "Simple Telex"),
            segmented_bar(
                p,
                &hero_methods,
                InputMethod::SimpleTelex,
                Message::SetInputMethod,
                false,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        segmented_bar(
            p,
            &hero_methods,
            eng.input_method,
            Message::SetInputMethod,
            false,
        )
    };

    let hero_meta_btn = button(
        text(format!("{method_name} · {charset_lbl} · {hotkey_hint}"))
            .size(12.5)
            .color(p.text_secondary),
    )
    .padding(0)
    .on_press(Message::SelectTab(NavTab::Engine))
    .style(ghost_button_style(p, 6.0));

    let hero_row = row![
        orb,
        column![
            text(if vi {
                tr(is_vi, "Tiếng Việt đang bật", "Vietnamese Active")
            } else {
                tr(is_vi, "Chế độ Tiếng Anh", "English Mode")
            })
            .size(18.0)
            .font(bold_font())
            .color(p.text_primary),
            hero_meta_btn,
        ]
        .spacing(3)
        .width(Length::Fill),
        method_control,
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let hero_card = optical_glass_card(
        p,
        14.0,
        Padding::from([16, 18]),
        container(hero_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(94.0));

    root = root.push(hero_card);

    // -------------------------------------------------------------------------
    // ROW 2: 2x2 Semantic Muted Feature Cards
    // -------------------------------------------------------------------------
    let tile_smart_en = glass_feature_tile(
        p,
        IconKind::SmartEn,
        p.feat_cyan,
        "Smart English",
        eng.smart_english_restore,
        Message::SetSmartEnglish,
    );
    let tile_per_app = glass_feature_tile(
        p,
        IconKind::Layers,
        p.feat_violet,
        tr(is_vi, "Theo ứng dụng", "Per-App Memory"),
        plat.smart_per_app_enabled,
        Message::SetSmartPerApp,
    );
    let tile_hud = glass_feature_tile(
        p,
        IconKind::CaretHud,
        p.feat_emerald,
        "Caret HUD",
        plat.show_floating_hud,
        Message::SetShowFloatingHud,
    );
    let tile_game = glass_feature_tile(
        p,
        IconKind::Gamepad,
        p.feat_amber,
        tr(is_vi, "Chế độ Game", "Game Mode"),
        plat.game_fullscreen_bypass,
        Message::SetGameBypass,
    );

    let feature_grid = column![
        row![tile_smart_en, tile_per_app]
            .spacing(12)
            .width(Length::Fill),
        row![tile_hud, tile_game].spacing(12).width(Length::Fill),
    ]
    .spacing(12)
    .width(Length::Fill);

    root = root.push(feature_grid);

    // -------------------------------------------------------------------------
    // ROW 3: Live Typing Sandbox + AST & Stats Telemetry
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
            shadow: Shadow::default(),
            ..container::Style::default()
        });

    let latency_label = if app.last_latency_us == 0 {
        tr(is_vi, "— · Sẵn sàng", "— · Ready").to_string()
    } else {
        format!("{} µs · Native Rust", app.last_latency_us)
    };

    let reinstalls = app.shared.hook_reinstall_count();
    let stuck_rec = app.shared.stuck_mod_recoveries();
    let stats = &app.store.typing_stats;

    let mut header_right = row![
        led_dot,
        text(latency_label)
            .size(11.5)
            .font(mono_font())
            .color(p.text_secondary),
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    if reinstalls > 0 || stuck_rec > 0 {
        header_right = header_right.push(status_pill(
            p,
            PillTone::Neutral,
            if is_vi {
                format!("Self-Heal: {reinstalls} hook · {stuck_rec} phím")
            } else {
                format!("Self-Heal: {reinstalls} hook · {stuck_rec} keys")
            },
        ));
    }

    if !app.sandbox_text.is_empty() {
        header_right = header_right.push(
            button(text(tr(is_vi, "Xoá", "Clear")).size(10.5))
                .padding(Padding::from([2, 8]))
                .on_press(Message::SandboxClear)
                .style(secondary_button_style(p, 999.0)),
        );
    }

    let sandbox_header = row![
        text(tr(is_vi, "Thử gõ trực tiếp", "Live Typing Sandbox"))
            .size(12.0)
            .color(p.text_secondary),
        space::horizontal(),
        header_right,
    ]
    .align_y(Alignment::Center);

    let sandbox_input = text_input(
        tr(
            is_vi,
            "Gõ thử tiếng Việt ngay tại đây...",
            "Type Vietnamese here to test live...",
        ),
        &app.sandbox_text,
    )
    .on_input(Message::SandboxTextChanged)
    .size(21.0)
    .padding(Padding::from([2, 0]))
    .width(Length::Fill)
    .style(sandbox_input_style(p));

    let mut chips_row = row![].spacing(7).align_y(Alignment::Center);
    if !app.live_word.is_empty() {
        chips_row = chips_row.push(status_pill(p, PillTone::Accent, app.live_word.as_str()));
    }
    if let Some(b) = &app.live_breakdown {
        if !b.initial.is_empty() {
            chips_row = chips_row.push(syllable_chip(p, &b.initial, false));
        }
        if !b.medial.is_empty() {
            chips_row = chips_row.push(syllable_chip(p, &b.medial, false));
        }
        if !b.nucleus.is_empty() {
            chips_row = chips_row.push(syllable_chip(p, &b.nucleus, true));
        }
        if !b.coda.is_empty() {
            chips_row = chips_row.push(syllable_chip(p, &b.coda, false));
        }
        chips_row = chips_row.push(syllable_chip(
            p,
            tone_label(b.tone, is_vi),
            b.tone != Tone::Ngang,
        ));
    } else {
        chips_row = chips_row
            .push(syllable_chip(p, tr(is_vi, "Âm đầu", "Onset"), false))
            .push(syllable_chip(p, tr(is_vi, "Âm chính", "Nucleus"), false))
            .push(syllable_chip(p, tr(is_vi, "Âm cuối", "Coda"), false))
            .push(syllable_chip(p, tr(is_vi, "Thanh", "Tone"), false));
    }

    // Place stats / sample action on a dedicated footer row beneath syllable chips so 6-chip words
    // never collide with or clip long stats pills on compact widths (`P2-16`).
    let mut footer_row = row![].spacing(6).align_y(Alignment::Center);
    if stats.vietnamese_words > 0 || stats.snippet_expansions > 0 {
        footer_row = footer_row.push(status_pill(
            p,
            PillTone::Neutral,
            if is_vi {
                format!(
                    "{} từ VI · {} gõ tắt · tiết kiệm {} phím",
                    stats.vietnamese_words, stats.snippet_expansions, stats.chars_saved
                )
            } else {
                format!(
                    "{} VI words · {} snippets · {} keys saved",
                    stats.vietnamese_words, stats.snippet_expansions, stats.chars_saved
                )
            },
        ));
    } else {
        footer_row = footer_row.push(
            text(tr(
                is_vi,
                "Phân tách hình vị theo thời gian thực · Nhấn Esc để khôi phục từ tiếng Anh",
                "Real-time syllable breakdown · Press Esc to restore raw English word",
            ))
            .size(11.0)
            .color(p.text_muted),
        );
    }
    footer_row = footer_row.push(space::horizontal());
    if app.sandbox_text.is_empty() {
        footer_row = footer_row.push(
            button(text(tr(is_vi, "Mẫu: Tiếng Việt", "Sample: Tiếng Việt")).size(10.5))
                .padding(Padding::from([3, 8]))
                .on_press(Message::SandboxInsertSample("Tiếng Việt mượt mà"))
                .style(secondary_button_style(p, 999.0)),
        );
    }

    let sandbox_card = optical_glass_card(
        p,
        14.0,
        Padding::from([16, 18]),
        column![
            sandbox_header,
            sandbox_input,
            space::vertical().height(Length::Fixed(4.0)),
            chips_row,
            space::vertical(),
            footer_row,
        ]
        .spacing(6)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    root = root.push(sandbox_card);

    root.into()
}

fn syllable_chip<'a>(p: PaletteTokens, label: &'a str, highlight: bool) -> Element<'a, Message> {
    let (bg, border_c, fg) = if highlight {
        (p.accent_soft, p.accent_border, p.accent_text)
    } else {
        (p.bg_recessed, p.border_subtle, p.text_secondary)
    };

    container(text(label).size(11.0).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 8]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
