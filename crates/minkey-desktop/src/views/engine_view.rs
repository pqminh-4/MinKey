use std::collections::HashMap;

use iced::widget::{button, column, pick_list, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minkey_core::{InputMethod, ToneStyle};
use minkey_platform_win::InjectionMode;

use crate::app::{CharsetOpt, CustomKeyField, Message, MinKeyApp};
use crate::theme::{
    PaletteTokens, pick_list_menu_style, pick_list_style, scrollable_style, secondary_button_style,
    text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, mono_font, semibold_font, switch_row,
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
            "Không dùng phím [ ]",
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
        text("Kiểu gõ Tiếng Việt")
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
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
                button(text("Khôi phục mặc định").size(11.5))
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
                "Smart English Restore",
                "Tự động trả nguyên bản khi gõ từ tiếng Anh như windows, coffee, syntax",
                eng.smart_english_restore,
                Message::SetSmartEnglish,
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

    // 4. Injection Mode & Hotkeys Card
    let injection_card = bento_card(
        p,
        column![
            text("Phương thức chèn ký tự & Phím tắt chuyển chế độ")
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
                    "Phím tắt Ctrl + Shift",
                    "Chuyển nhanh Tiếng Việt / Tiếng Anh",
                    plat.ctrl_shift_toggle,
                    Message::SetCtrlShiftToggle,
                ),
                switch_row(
                    p,
                    "Phím tắt Alt + Z",
                    "Chuyển nhanh Tiếng Việt / Tiếng Anh",
                    plat.alt_z_toggle,
                    Message::SetAltZToggle,
                ),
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
        injection_card,
    ]
    .spacing(12)
    .padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 });

    scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(scrollable_style(p))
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
                .color(if selected { p.text_secondary } else { p.text_muted }),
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
    let mut map: HashMap<char, Vec<&str>> = HashMap::new();
    for (name, ch) in pairs {
        map.entry(ch.to_ascii_lowercase()).or_default().push(name);
    }
    let mut out = Vec::new();
    for (ch, names) in map {
        // `ă` and `ơ/ư` intentionally share `w` by default in Telex
        let is_default_w = names.len() == 2 && names.contains(&"ă") && names.contains(&"ơ/ư");
        if names.len() > 1 && !is_default_w {
            out.push(format!("'{}' ({})", ch, names.join(" & ")));
        }
    }
    out
}
