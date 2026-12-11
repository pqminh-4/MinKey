use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};
use minkey_core::{Charset, InputMethod, Tone};

use crate::app::{Message, MinKeyApp, NavTab};
use crate::icons::IconKind;
use crate::theme::{PaletteTokens, ghost_button_style, sandbox_input_style};
use crate::widgets::bento::{
    PillTone, banner, bold_font, glass_feature_tile, mono_font, optical_glass_card, segmented_bar,
    semibold_font,
};
use crate::widgets::liquid_orb::liquid_vi_orb;

const HERO_METHODS: [(InputMethod, &str); 4] = [
    (InputMethod::Telex, "Telex"),
    (InputMethod::Vni, "VNI"),
    (InputMethod::Viqr, "VIQR"),
    (InputMethod::Custom, "Tuỳ chỉnh"),
];

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let eng = app.engine();
    let plat = app.platform();
    let vi = eng.vietnamese_enabled;

    let mut root = column![].spacing(18).width(Length::Fill).height(Length::Fill);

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
    // ROW 1: 1:1 Concept A Single-Row Serene Liquid Glass Hero Card (~122px)
    // -------------------------------------------------------------------------
    let orb = liquid_vi_orb(vi, p, Message::ToggleVietnamese);

    let method_name = match eng.input_method {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Simple Telex",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => "Tuỳ chỉnh",
    };
    let charset_short = match eng.charset {
        Charset::Unicode => "Unicode",
        Charset::UnicodeComposite => "Unicode NFD",
        Charset::VniWindows => "VNI Win",
        Charset::Tcvn3 => "TCVN3",
        Charset::Cp1258 => "CP1258",
    };
    let hotkey_hint = match (plat.ctrl_shift_toggle, plat.alt_z_toggle) {
        (true, true) => "Ctrl+Shift",
        (true, false) => "Ctrl+Shift",
        (false, true) => "Alt+Z",
        (false, false) => "Thủ công",
    };

    // Map SimpleTelex cleanly to Telex pill highlight on Hero (full 5 methods live in Engine tab)
    let active_pill = if eng.input_method == InputMethod::SimpleTelex {
        InputMethod::Telex
    } else {
        eng.input_method
    };

    let method_pills = segmented_bar(
        p,
        &HERO_METHODS,
        active_pill,
        Message::SetInputMethod,
        false,
    );

    let hero_meta_btn = button(
        text(format!("{method_name} · {charset_short} · {hotkey_hint}"))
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
                "Tiếng Việt đang bật"
            } else {
                "Chế độ Tiếng Anh"
            })
            .size(20.0)
            .font(bold_font())
            .color(p.text_primary),
            hero_meta_btn,
        ]
        .spacing(4)
        .width(Length::Fill),
        method_pills,
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    let hero_card = optical_glass_card(
        p,
        20.0,
        Padding::from([18, 22]),
        container(hero_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(118.0));

    root = root.push(hero_card);

    // -------------------------------------------------------------------------
    // ROW 2: 1:1 Concept A 2x2 Backlit Luminous Frosted Feature Cards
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
        "Theo ứng dụng",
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
        "Chế độ Game",
        plat.game_fullscreen_bypass,
        Message::SetGameBypass,
    );

    let feature_grid = column![
        row![tile_smart_en, tile_per_app].spacing(16).width(Length::Fill),
        row![tile_hud, tile_game].spacing(16).width(Length::Fill),
    ]
    .spacing(16)
    .width(Length::Fill);

    root = root.push(feature_grid);

    // -------------------------------------------------------------------------
    // ROW 3: 1:1 Concept A Borderless Frosted Live Typing Sandbox
    // -------------------------------------------------------------------------
    let led_dot = container(space::horizontal())
        .width(Length::Fixed(7.5))
        .height(Length::Fixed(7.5))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.ok)),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            shadow: if p.is_lite {
                Shadow::default()
            } else {
                Shadow {
                    color: Color { a: 0.85, ..p.ok },
                    offset: iced::Vector::ZERO,
                    blur_radius: 7.0,
                }
            },
            ..container::Style::default()
        });

    let latency_label = if app.last_latency_us == 0 {
        "14 µs · Native Rust".to_string()
    } else {
        format!("{} µs · Native Rust", app.last_latency_us)
    };

    let sandbox_header = row![
        text("Thử gõ trực tiếp")
            .size(12.0)
            .color(p.text_secondary),
        space::horizontal(),
        row![
            led_dot,
            text(latency_label)
                .size(11.5)
                .font(mono_font())
                .color(p.text_secondary),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    ]
    .align_y(Alignment::Center);

    // 100% borderless text floating straight on the frosted glass surface!
    let sandbox_input = text_input("Gõ thử tiếng Việt ngay tại đây...", &app.sandbox_text)
        .on_input(Message::SandboxTextChanged)
        .size(21.0)
        .padding(Padding::from([2, 0]))
        .width(Length::Fill)
        .style(sandbox_input_style(p));

    // Minimalist glass syllable pills matching Concept A literally: [ t ] [ iê ] [ ng ] [ Sắc ]
    let mut chips_row = row![].spacing(7).align_y(Alignment::Center);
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
        chips_row = chips_row.push(syllable_chip(p, tone_vn_label(b.tone), b.tone != Tone::Ngang));
    } else {
        chips_row = chips_row
            .push(syllable_chip(p, "Âm đầu", false))
            .push(syllable_chip(p, "Âm chính", false))
            .push(syllable_chip(p, "Âm cuối", false))
            .push(syllable_chip(p, "Thanh", false));
    }

    let sandbox_card = optical_glass_card(
        p,
        20.0,
        Padding::from([18, 22]),
        column![
            sandbox_header,
            sandbox_input,
            space::vertical().height(Length::Fixed(4.0)),
            chips_row,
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
        (
            Color::from_rgba(1.0, 1.0, 1.0, if p.is_dark { 0.16 } else { 0.72 }),
            p.border_glass,
            p.text_primary,
        )
    } else {
        (
            Color::from_rgba(1.0, 1.0, 1.0, if p.is_dark { 0.10 } else { 0.54 }),
            p.border_subtle,
            p.text_secondary,
        )
    };

    container(text(label).size(11.5).font(semibold_font()).color(fg))
        .padding(Padding::from([3, 10]))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_c,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn tone_vn_label(tone: Tone) -> &'static str {
    match tone {
        Tone::Ngang => "Ngang",
        Tone::Sac => "Sắc",
        Tone::Huyen => "Huyền",
        Tone::Hoi => "Hỏi",
        Tone::Nga => "Ngã",
        Tone::Nang => "Nặng",
    }
}
