use std::collections::BTreeMap;

use iced::widget::{button, column, container, pick_list, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minkey_core::{InputMethod, ToneStyle};
use minkey_platform_win::InjectionMode;

use crate::app::{
    AI_HOTKEY_PRESETS, CharsetOpt, CustomKeyField, Message, MinKeyApp, QUICK_CONVERT_PRESETS,
    ai_hotkey_to_preset, quick_convert_to_preset,
};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, pick_list_menu_style, pick_list_style,
    primary_button_style, recessed_container_style, scrollable_style, secondary_button_style,
    text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, mono_font, semibold_font, status_pill, switch_row,
};

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let eng = app.engine();
    let plat = app.platform();

    // 1. Input Methods Card
    let methods_row = row![
        option_card(
            p,
            "Telex",
            "aw, aa, oo, s f r x j",
            eng.input_method == InputMethod::Telex,
            Message::SetInputMethod(InputMethod::Telex),
        ),
        option_card(
            p,
            "Simple Telex",
            "Không tự w→ư, không [ ]",
            eng.input_method == InputMethod::SimpleTelex,
            Message::SetInputMethod(InputMethod::SimpleTelex),
        ),
        option_card(
            p,
            "VNI",
            "Số 1-9 bỏ dấu & mũ",
            eng.input_method == InputMethod::Vni,
            Message::SetInputMethod(InputMethod::Vni),
        ),
        option_card(
            p,
            "VIQR",
            "Chuẩn ký tự ASCII",
            eng.input_method == InputMethod::Viqr,
            Message::SetInputMethod(InputMethod::Viqr),
        ),
        option_card(
            p,
            "Tuỳ chỉnh",
            "Tự gán 12 phím dấu",
            eng.input_method == InputMethod::Custom,
            Message::SetInputMethod(InputMethod::Custom),
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    let mut method_section = column![
        row![
            text("Kiểu gõ Tiếng Việt")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            button(text("Khôi phục mặc định bộ gõ").size(11.0))
                .padding(Padding::from([4, 9]))
                .on_press(Message::ResetEngineDefaults)
                .style(secondary_button_style(p, 7.0)),
        ]
        .align_y(Alignment::Center),
        methods_row,
    ]
    .spacing(10);

    // Conditional Custom Keymap 12-key matrix
    if eng.input_method == InputMethod::Custom {
        let km = &eng.custom_keymap;
        let conflicts = find_keymap_conflicts(km);

        let key_rows = column![
            row![
                key_cell(p, "Sắc", km.tone_sac, CustomKeyField::ToneSac),
                key_cell(p, "Huyền", km.tone_huyen, CustomKeyField::ToneHuyen),
                key_cell(p, "Hỏi", km.tone_hoi, CustomKeyField::ToneHoi),
                key_cell(p, "Ngã", km.tone_nga, CustomKeyField::ToneNga),
                key_cell(p, "Nặng", km.tone_nang, CustomKeyField::ToneNang),
                key_cell(p, "Xoá dấu", km.remove_tone, CustomKeyField::RemoveTone),
            ]
            .spacing(8),
            row![
                key_cell(p, "â", km.circumflex_a, CustomKeyField::CircumflexA),
                key_cell(p, "ê", km.circumflex_e, CustomKeyField::CircumflexE),
                key_cell(p, "ô", km.circumflex_o, CustomKeyField::CircumflexO),
                key_cell(p, "ă", km.breve_a, CustomKeyField::BreveA),
                key_cell(p, "ơ / ư", km.horn_ou, CustomKeyField::HornOu),
                key_cell(p, "đ", km.stroke_d, CustomKeyField::StrokeD),
            ]
            .spacing(8),
        ]
        .spacing(8);

        let mut custom_box = column![
            row![
                text("Bảng phím Tuỳ chỉnh (nhập 1 ký tự mỗi ô)")
                    .size(12.0)
                    .font(semibold_font())
                    .color(p.text_secondary),
                space::horizontal(),
                button(text("Khôi phục phím mặc định").size(11.5))
                    .padding(Padding::from([4, 10]))
                    .on_press(Message::ResetCustomKeymap)
                    .style(secondary_button_style(p, 7.0)),
            ]
            .align_y(Alignment::Center),
            key_rows,
        ]
        .spacing(8);

        if !conflicts.is_empty() {
            custom_box = custom_box.push(banner(
                p,
                PillTone::Warn,
                text(format!("Phát hiện phím trùng nhau: {}", conflicts.join(", ")))
                    .size(11.5)
                    .color(p.warn),
            ));
        }

        method_section = method_section.push(custom_box);
    }

    // 2. Tone Style & Output Charset Card
    let tone_card = bento_card(
        p,
        column![
            row![
                text("Quy tắc đặt dấu & Bảng mã đầu ra")
                    .size(13.5)
                    .font(semibold_font())
                    .color(p.text_primary),
                space::horizontal(),
                pick_list(
                    &CharsetOpt::ALL[..],
                    Some(CharsetOpt(eng.charset)),
                    Message::SetCharset,
                )
                .text_size(12.0)
                .padding(Padding::from([5, 11]))
                .width(Length::Fixed(185.0))
                .style(pick_list_style(p))
                .menu_style(pick_list_menu_style(p)),
            ]
            .align_y(Alignment::Center),
            row![
                option_card(
                    p,
                    "Chuẩn mới (Bộ GD&ĐT)",
                    "hoà, khoẻ, thuỷ — đặt vào nguyên âm chính",
                    eng.tone_style == ToneStyle::Modern,
                    Message::SetToneStyle(ToneStyle::Modern),
                ),
                option_card(
                    p,
                    "Chuẩn truyền thống (Cũ)",
                    "hòa, khỏe, thủy — kiểu báo chí cổ điển",
                    eng.tone_style == ToneStyle::Traditional,
                    Message::SetToneStyle(ToneStyle::Traditional),
                ),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 3. Phonotactics & Typing Intelligence Card
    let toggles_card = bento_card(
        p,
        column![
            text("Âm vị học & Hỗ trợ gõ thông minh")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            switch_row(
                p,
                "Bỏ dấu tự do (Free Tone)",
                "Cho phép gõ dấu thanh ở bất kỳ vị trí nào trong âm tiết",
                eng.free_tone_marking,
                Message::SetFreeToneMarking,
            ),
            switch_row(
                p,
                "Kiểm tra chính tả âm vị tiếng Việt",
                "Phân tích cấu trúc âm đầu · đệm · chính · cuối theo thời gian thực",
                eng.spellcheck_enabled,
                Message::SetSpellcheck,
            ),
            switch_row(
                p,
                "Smart English Restore & Bảo vệ URL / Code",
                "Tự trả nguyên bản cho từ tiếng Anh, email, tên miền (.vn) và biến lập trình (my_var)",
                eng.smart_english_restore,
                Message::SetSmartEnglish,
            ),
            switch_row(
                p,
                "Nhấn phím Esc khôi phục từ gốc tiếng Anh",
                "Nhấn Esc ngay khi đang gõ một từ để trả về nguyên bản ASCII chưa bỏ dấu",
                plat.esc_restore_raw_word,
                Message::SetEscRestore,
            ),
            switch_row(
                p,
                "Tự viết hoa chữ cái đầu câu (Auto-Capitalize)",
                "Tự động viết hoa sau dấu chấm (.), chấm hỏi (?), chấm than (!) hoặc xuống dòng",
                eng.auto_capitalize,
                Message::SetAutoCapitalize,
            ),
            switch_row(
                p,
                "Cho phép phụ âm ngoại lai (f, j, w, z)",
                "Không báo sai chính tả khi âm tiết mở đầu bằng f, j, w, z",
                eng.allow_foreign_consonants,
                Message::SetAllowForeignConsonants,
            ),
            switch_row(
                p,
                "Gõ tắt phụ âm đầu (cc=ch, gg=gi, kk=kh, nn=ng, pp=ph, qq=qu, tt=th)",
                "Tăng tốc gõ phụ âm ghép đầu âm tiết",
                eng.quick_start_consonants,
                Message::SetQuickStartConsonants,
            ),
            switch_row(
                p,
                "Gõ tắt phụ âm cuối (g=ng, h=nh, k=ch)",
                "Rút gọn phụ âm cuối hai ký tự khi gõ nhanh",
                eng.quick_end_consonants,
                Message::SetQuickEndConsonants,
            ),
            switch_row(
                p,
                "Phím [ và ] tạo ơ / ư (Telex)",
                "Tắt nếu bạn hay viết code cần gõ dấu ngoặc vuông liên tục",
                eng.telex_bracket_vowels,
                Message::SetTelexBracketVowels,
            ),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 4. Custom Dictionaries Card (`FEAT-04`)
    let mut en_chips = row![].spacing(6).align_y(Alignment::Center);
    for word in eng.user_english_whitelist.iter().take(12) {
        en_chips = en_chips.push(removable_word_chip(
            p,
            word,
            Message::RemoveUserEnWord(word.clone()),
        ));
    }
    let mut vn_chips = row![].spacing(6).align_y(Alignment::Center);
    for word in eng.user_vietnamese_words.iter().take(12) {
        vn_chips = vn_chips.push(removable_word_chip(
            p,
            word,
            Message::RemoveUserVnWord(word.clone()),
        ));
    }

    let dict_card = bento_card(
        p,
        column![
            text("Từ điển ngoại lệ cá nhân")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            row![
                column![
                    text(format!(
                        "Từ Tiếng Anh / Kỹ thuật luôn giữ nguyên ({})",
                        eng.user_english_whitelist.len()
                    ))
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                    row![
                        text_input("vd: kubectl, nginx, github...", &app.user_en_word_input)
                            .on_input(Message::UserEnWordInputChanged)
                            .on_submit(Message::AddUserEnWord)
                            .size(12.0)
                            .padding(Padding::from([6, 9]))
                            .width(Length::Fill)
                            .style(text_input_style(p, 8.0)),
                        button(icon(IconKind::Plus, 13.0, p.text_on_accent))
                            .padding(Padding::from([6, 10]))
                            .on_press(Message::AddUserEnWord)
                            .style(primary_button_style(p, 8.0)),
                    ]
                    .spacing(6),
                    if eng.user_english_whitelist.is_empty() {
                        Element::from(
                            text("Chưa có từ ngoại lệ Tiếng Anh.")
                                .size(11.0)
                                .color(p.text_muted),
                        )
                    } else {
                        scrollable(en_chips)
                            .direction(scrollable::Direction::Horizontal(
                                scrollable::Scrollbar::new().width(4).scroller_width(4),
                            ))
                            .width(Length::Fill)
                            .style(scrollable_style(p))
                            .into()
                    },
                ]
                .spacing(6)
                .width(Length::Fill),
                column![
                    text(format!(
                        "Từ Tiếng Việt ngoại lệ không trả về EN ({})",
                        eng.user_vietnamese_words.len()
                    ))
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                    row![
                        text_input("vd: xoã, chảnh, quẩy...", &app.user_vn_word_input)
                            .on_input(Message::UserVnWordInputChanged)
                            .on_submit(Message::AddUserVnWord)
                            .size(12.0)
                            .padding(Padding::from([6, 9]))
                            .width(Length::Fill)
                            .style(text_input_style(p, 8.0)),
                        button(icon(IconKind::Plus, 13.0, p.text_on_accent))
                            .padding(Padding::from([6, 10]))
                            .on_press(Message::AddUserVnWord)
                            .style(primary_button_style(p, 8.0)),
                    ]
                    .spacing(6),
                    if eng.user_vietnamese_words.is_empty() {
                        Element::from(
                            text("Chưa có từ Tiếng Việt tuỳ chỉnh.")
                                .size(11.0)
                                .color(p.text_muted),
                        )
                    } else {
                        scrollable(vn_chips)
                            .direction(scrollable::Direction::Horizontal(
                                scrollable::Scrollbar::new().width(4).scroller_width(4),
                            ))
                            .width(Length::Fill)
                            .style(scrollable_style(p))
                            .into()
                    },
                ]
                .spacing(6)
                .width(Length::Fill),
            ]
            .spacing(12),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    // 5. Injection Mode & Custom Global Hotkeys Card (`FEAT-08`)
    let injection_card = bento_card(
        p,
        column![
            text("Phương thức chèn ký tự & Phím tắt toàn cục")
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            row![
                option_card(
                    p,
                    "Tự động (Khuyên dùng)",
                    "Tối ưu riêng cho Chrome, Edge, Office & Terminal",
                    plat.injection_mode == InjectionMode::Auto,
                    Message::SetInjectionMode(InjectionMode::Auto),
                ),
                option_card(
                    p,
                    "Siêu tốc (FastAtomic)",
                    "Gửi SendInput trực tiếp trong 1 lần gọi, tối ưu độ trễ",
                    plat.injection_mode == InjectionMode::FastAtomic,
                    Message::SetInjectionMode(InjectionMode::FastAtomic),
                ),
                option_card(
                    p,
                    "Chống gợi ý (AutocompleteSafe)",
                    "Ngắt gợi ý thanh địa chỉ trình duyệt & ô công thức Excel",
                    plat.injection_mode == InjectionMode::AutocompleteSafe,
                    Message::SetInjectionMode(InjectionMode::AutocompleteSafe),
                ),
            ]
            .spacing(8),
            row![
                switch_row(
                    p,
                    "Ctrl + Shift",
                    "Chuyển nhanh VI / EN",
                    plat.ctrl_shift_toggle,
                    Message::SetCtrlShiftToggle,
                ),
                switch_row(
                    p,
                    "Alt + Z",
                    "Chuyển nhanh VI / EN",
                    plat.alt_z_toggle,
                    Message::SetAltZToggle,
                ),
            ]
            .spacing(8),
            row![
                switch_row(
                    p,
                    "Alt + Shift",
                    "Tổ hợp phụ quen thuộc Windows",
                    plat.alt_shift_toggle,
                    Message::SetAltShiftToggle,
                ),
                switch_row(
                    p,
                    "Âm thanh bíp nhẹ khi đổi VI/EN",
                    "Phát tín hiệu cao/thấp không cần nhìn khay hệ thống",
                    plat.sound_feedback_on_switch,
                    Message::SetSoundFeedback,
                ),
            ]
            .spacing(8),
            row![
                container(
                    column![
                        text("Phím tắt AI Command Bar")
                            .size(11.5)
                            .font(semibold_font())
                            .color(p.text_secondary),
                        pick_list(
                            &AI_HOTKEY_PRESETS[..],
                            Some(ai_hotkey_to_preset(&plat.ai_hotkey)),
                            Message::SetAiHotkeyPreset,
                        )
                        .text_size(12.0)
                        .padding(Padding::from([6, 10]))
                        .width(Length::Fill)
                        .style(pick_list_style(p))
                        .menu_style(pick_list_menu_style(p)),
                    ]
                    .spacing(5),
                )
                .width(Length::Fill)
                .padding(Padding::from([9, 12]))
                .style(recessed_container_style(p, 10.0)),
                container(
                    column![
                        text("Phím tắt Chuyển mã nhanh Clipboard")
                            .size(11.5)
                            .font(semibold_font())
                            .color(p.text_secondary),
                        pick_list(
                            &QUICK_CONVERT_PRESETS[..],
                            Some(quick_convert_to_preset(&plat.quick_convert_hotkey)),
                            Message::SetQuickConvertHotkeyPreset,
                        )
                        .text_size(12.0)
                        .padding(Padding::from([6, 10]))
                        .width(Length::Fill)
                        .style(pick_list_style(p))
                        .menu_style(pick_list_menu_style(p)),
                    ]
                    .spacing(5),
                )
                .width(Length::Fill)
                .padding(Padding::from([9, 12]))
                .style(recessed_container_style(p, 10.0)),
            ]
            .spacing(8),
        ]
        .spacing(10),
    )
    .width(Length::Fill);

    let content = column![
        bento_card(p, method_section).width(Length::Fill),
        tone_card,
        toggles_card,
        dict_card,
        injection_card,
    ]
    .spacing(12)
    .padding(Padding {
        top: 0.0,
        right: 4.0,
        bottom: 8.0,
        left: 0.0,
    });

    scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(scrollable_style(p))
        .into()
}

fn removable_word_chip<'a>(
    p: PaletteTokens,
    word: &'a str,
    on_remove: Message,
) -> Element<'a, Message> {
    container(
        row![
            status_pill(p, PillTone::Accent, word),
            button(icon(IconKind::Close, 10.5, p.err))
                .padding(Padding::from([2, 4]))
                .on_press(on_remove)
                .style(danger_button_style(p, 999.0)),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .into()
}

fn option_card<'a>(
    p: PaletteTokens,
    title: &'a str,
    subtitle: &'a str,
    selected: bool,
    on_press: Message,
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
        .spacing(3),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 12]))
    .on_press(on_press)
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
            p.border_glass_bright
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

fn key_cell<'a>(
    p: PaletteTokens,
    label: &'static str,
    current: char,
    field: CustomKeyField,
) -> Element<'a, Message> {
    let val = current.to_string();
    column![
        text(label).size(11.0).color(p.text_secondary),
        text_input("", &val)
            .on_input(move |s| Message::UpdateCustomKey(field, s))
            .font(mono_font())
            .size(13.0)
            .padding(Padding::from([5, 8]))
            .width(Length::Fill)
            .style(text_input_style(p, 7.0)),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

/// Deterministic `BTreeMap` keymap conflict detector allowing valid shared modifiers (`ă`+`ơ/ư` or `â`+`ê`+`ô` — `BUG-20`).
fn find_keymap_conflicts(km: &minkey_core::CustomKeymap) -> Vec<String> {
    let pairs: [(&str, char); 12] = [
        ("Sắc", km.tone_sac),
        ("Huyền", km.tone_huyen),
        ("Hỏi", km.tone_hoi),
        ("Ngã", km.tone_nga),
        ("Nặng", km.tone_nang),
        ("Xoá dấu", km.remove_tone),
        ("â", km.circumflex_a),
        ("ê", km.circumflex_e),
        ("ô", km.circumflex_o),
        ("ă", km.breve_a),
        ("ơ/ư", km.horn_ou),
        ("đ", km.stroke_d),
    ];
    let mut map: BTreeMap<char, Vec<&str>> = BTreeMap::new();
    for (name, ch) in pairs {
        map.entry(ch.to_ascii_lowercase()).or_default().push(name);
    }
    let mut out = Vec::new();
    for (ch, names) in map {
        if names.len() <= 1 {
            continue;
        }
        // `ă` and `ơ/ư` intentionally share `w` (Telex) / `7`/`8`; `â`, `ê`, `ô` intentionally share `6` (VNI) / `^` (VIQR).
        let is_valid_breve_horn = names.iter().all(|&n| n == "ă" || n == "ơ/ư");
        let is_valid_circumflex = names.iter().all(|&n| n == "â" || n == "ê" || n == "ô");
        if !(is_valid_breve_horn || is_valid_circumflex) {
            out.push(format!("'{}' ({})", ch, names.join(" & ")));
        }
    }
    out
}
