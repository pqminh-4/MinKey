use std::collections::BTreeMap;

use iced::widget::{button, column, container, pick_list, row, scrollable, space, text, text_input};
use iced::{Alignment, Background, Border, Element, Length, Padding};
use minkey_core::{InputMethod, ToneStyle};
use minkey_platform_win::{CustomHotkey, InjectionMode};

use crate::app::{
    CharsetOpt, CustomKeyField, ENGINE_SCROLL_ID, HotkeyRecordTarget, Message, MinKeyApp,
};
use crate::i18n::{format_hotkey_conflicts, hotkey_display_localized, tr};
use crate::icons::{IconKind, icon};
use crate::theme::{
    PaletteTokens, danger_button_style, pick_list_menu_style, pick_list_style,
    primary_button_style, scrollable_style, secondary_button_style,
    text_input_style,
};
use crate::widgets::bento::{
    PillTone, banner, bento_card, mono_font, semibold_font, status_pill, switch_row, tip,
};

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let is_vi = app.ui_is_vi();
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
            tr(is_vi, "Không tự w→ư, không [ ]", "No auto w→ư, no [ ]"),
            eng.input_method == InputMethod::SimpleTelex,
            Message::SetInputMethod(InputMethod::SimpleTelex),
        ),
        option_card(
            p,
            "VNI",
            tr(is_vi, "Số 1-9 bỏ dấu & mũ", "Digits 1–9 for tones & marks"),
            eng.input_method == InputMethod::Vni,
            Message::SetInputMethod(InputMethod::Vni),
        ),
        option_card(
            p,
            "VIQR",
            tr(is_vi, "Chuẩn ký tự ASCII", "ASCII mnemonic standard"),
            eng.input_method == InputMethod::Viqr,
            Message::SetInputMethod(InputMethod::Viqr),
        ),
        option_card(
            p,
            tr(is_vi, "Tuỳ chỉnh", "Custom"),
            tr(is_vi, "Tự gán 12 phím dấu", "Assign 12 custom diacritic keys"),
            eng.input_method == InputMethod::Custom,
            Message::SetInputMethod(InputMethod::Custom),
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    let mut method_section = column![
        row![
            text(tr(is_vi, "Kiểu gõ Tiếng Việt", "Vietnamese Input Method"))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            space::horizontal(),
            button(text(tr(is_vi, "Khôi phục mặc định bộ gõ", "Reset Engine Defaults")).size(11.0))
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
        let conflicts = find_keymap_conflicts(km, is_vi);

        let key_rows = column![
            row![
                key_cell(p, tr(is_vi, "Sắc", "Acute"), km.tone_sac, CustomKeyField::ToneSac),
                key_cell(p, tr(is_vi, "Huyền", "Grave"), km.tone_huyen, CustomKeyField::ToneHuyen),
                key_cell(p, tr(is_vi, "Hỏi", "Hook"), km.tone_hoi, CustomKeyField::ToneHoi),
                key_cell(p, tr(is_vi, "Ngã", "Tilde"), km.tone_nga, CustomKeyField::ToneNga),
                key_cell(p, tr(is_vi, "Nặng", "Dot"), km.tone_nang, CustomKeyField::ToneNang),
                key_cell(p, tr(is_vi, "Xoá dấu", "Clear"), km.remove_tone, CustomKeyField::RemoveTone),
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
                text(tr(
                    is_vi,
                    "Bảng phím Tuỳ chỉnh (nhập 1 ký tự mỗi ô)",
                    "Custom Keymap (enter 1 ASCII key per cell)",
                ))
                .size(12.0)
                .font(semibold_font())
                .color(p.text_secondary),
                space::horizontal(),
                button(text(tr(is_vi, "Khôi phục phím mặc định", "Reset Keymap")).size(11.5))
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
                text(if is_vi {
                    format!("Phát hiện phím trùng nhau: {}", conflicts.join(", "))
                } else {
                    format!("Duplicate key bindings detected: {}", conflicts.join(", "))
                })
                .size(11.5)
                .color(p.warn),
            ));
        }

        method_section = method_section.push(custom_box);
    }

    // 2. Tone Style & Output Charset Card
    let charset_opts = CharsetOpt::all(is_vi).to_vec();
    let tone_card = bento_card(
        p,
        column![
            row![
                text(tr(
                    is_vi,
                    "Quy tắc đặt dấu & Bảng mã đầu ra",
                    "Tone Placement & Output Charset",
                ))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
                space::horizontal(),
                pick_list(
                    charset_opts,
                    Some(CharsetOpt::new(eng.charset, is_vi)),
                    Message::SetCharset,
                )
                .text_size(12.0)
                .padding(Padding::from([5, 11]))
                .width(Length::Fixed(195.0))
                .style(pick_list_style(p))
                .menu_style(pick_list_menu_style(p)),
            ]
            .align_y(Alignment::Center),
            row![
                option_card(
                    p,
                    tr(is_vi, "Chuẩn mới (Bộ GD&ĐT)", "Modern Orthography"),
                    tr(
                        is_vi,
                        "hoà, khoẻ, thuỷ — đặt vào nguyên âm chính",
                        "hoà, khoẻ, thuỷ — tone on main vowel",
                    ),
                    eng.tone_style == ToneStyle::Modern,
                    Message::SetToneStyle(ToneStyle::Modern),
                ),
                option_card(
                    p,
                    tr(is_vi, "Chuẩn truyền thống (Cũ)", "Traditional Orthography"),
                    tr(
                        is_vi,
                        "hòa, khỏe, thủy — kiểu báo chí cổ điển",
                        "hòa, khỏe, thủy — classic editorial placement",
                    ),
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
            text(tr(
                is_vi,
                "Âm vị học & Hỗ trợ gõ thông minh",
                "Phonotactics & Typing Intelligence",
            ))
            .size(13.5)
            .font(semibold_font())
            .color(p.text_primary),
            switch_row(
                p,
                tr(is_vi, "Bỏ dấu tự do (Free Tone)", "Free Tone Marking"),
                tr(
                    is_vi,
                    "Cho phép gõ dấu thanh ở bất kỳ vị trí nào trong âm tiết",
                    "Type tone keys at any point within a syllable",
                ),
                eng.free_tone_marking,
                Message::SetFreeToneMarking,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Kiểm tra chính tả âm vị tiếng Việt",
                    "Vietnamese Syllable Spellcheck",
                ),
                tr(
                    is_vi,
                    "Phân tích cấu trúc âm đầu · đệm · chính · cuối theo thời gian thực",
                    "Real-time onset · medial · nucleus · coda phonotactic validation",
                ),
                eng.spellcheck_enabled,
                Message::SetSpellcheck,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Smart English Restore & Bảo vệ URL / Code",
                    "Smart English Restore & URL/Code Protection",
                ),
                tr(
                    is_vi,
                    "Tự trả nguyên bản cho từ tiếng Anh, email, tên miền (.vn) và biến lập trình (my_var)",
                    "Automatically restores English words, emails, domains (.vn), and identifiers (my_var)",
                ),
                eng.smart_english_restore,
                Message::SetSmartEnglish,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Nhấn phím Esc khôi phục từ gốc tiếng Anh",
                    "Press Esc to Restore Raw ASCII Word",
                ),
                tr(
                    is_vi,
                    "Nhấn Esc ngay khi đang gõ một từ để trả về nguyên bản ASCII chưa bỏ dấu",
                    "Press Esc while composing to revert the current word to untouched ASCII",
                ),
                plat.esc_restore_raw_word,
                Message::SetEscRestore,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Tự viết hoa chữ cái đầu câu (Auto-Capitalize)",
                    "Auto-Capitalize Sentence Start",
                ),
                tr(
                    is_vi,
                    "Tự động viết hoa sau dấu chấm (.), chấm hỏi (?), chấm than (!) hoặc xuống dòng",
                    "Automatically capitalizes after '.', '?', '!' or new lines",
                ),
                eng.auto_capitalize,
                Message::SetAutoCapitalize,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Cho phép phụ âm ngoại lai (f, j, w, z)",
                    "Allow Foreign Onsets (f, j, w, z)",
                ),
                tr(
                    is_vi,
                    "Không báo sai chính tả khi âm tiết mở đầu bằng f, j, w, z",
                    "Permit syllables starting with loanword consonants f, j, w, z",
                ),
                eng.allow_foreign_consonants,
                Message::SetAllowForeignConsonants,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Gõ tắt phụ âm đầu (cc=ch, gg=gi, kk=kh, nn=ng, pp=ph, qq=qu, tt=th)",
                    "Quick Initial Consonants (cc=ch, gg=gi, kk=kh, nn=ng, pp=ph, qq=qu, tt=th)",
                ),
                tr(
                    is_vi,
                    "Tăng tốc gõ phụ âm ghép đầu âm tiết",
                    "Speed up double-letter Vietnamese onset consonants",
                ),
                eng.quick_start_consonants,
                Message::SetQuickStartConsonants,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Gõ tắt phụ âm cuối (g=ng, h=nh, k=ch)",
                    "Quick Final Consonants (g=ng, h=nh, k=ch)",
                ),
                tr(
                    is_vi,
                    "Rút gọn phụ âm cuối hai ký tự khi gõ nhanh",
                    "Shorthand single-key codas for faster typing",
                ),
                eng.quick_end_consonants,
                Message::SetQuickEndConsonants,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Phím [ và ] tạo ơ / ư (Telex)",
                    "Telex [ and ] Keys for ơ / ư",
                ),
                tr(
                    is_vi,
                    "Tắt nếu bạn hay viết code cần gõ dấu ngoặc vuông liên tục",
                    "Disable if you code frequently and need literal square brackets",
                ),
                eng.telex_bracket_vowels,
                Message::SetTelexBracketVowels,
            ),
        ]
        .spacing(8),
    )
    .width(Length::Fill);

    // 4. Custom Dictionaries Card (`FEAT-04`)
    let mut en_chips = row![].spacing(6).align_y(Alignment::Center);
    for word in &eng.user_english_whitelist {
        en_chips = en_chips.push(removable_word_chip(
            p,
            word,
            Message::RemoveUserEnWord(word.clone()),
        ));
    }
    let mut vn_chips = row![].spacing(6).align_y(Alignment::Center);
    for word in &eng.user_vietnamese_words {
        vn_chips = vn_chips.push(removable_word_chip(
            p,
            word,
            Message::RemoveUserVnWord(word.clone()),
        ));
    }

    let dict_card = bento_card(
        p,
        column![
            text(tr(is_vi, "Từ điển ngoại lệ cá nhân", "Personal Exception Dictionaries"))
                .size(13.5)
                .font(semibold_font())
                .color(p.text_primary),
            row![
                column![
                    text(if is_vi {
                        format!(
                            "Từ Tiếng Anh / Kỹ thuật luôn giữ nguyên ({})",
                            eng.user_english_whitelist.len()
                        )
                    } else {
                        format!(
                            "English / Technical Words Always Kept Raw ({})",
                            eng.user_english_whitelist.len()
                        )
                    })
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                    row![
                        text_input(
                            tr(
                                is_vi,
                                "vd: kubectl, nginx, github...",
                                "e.g. kubectl, nginx, github...",
                            ),
                            &app.user_en_word_input,
                        )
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
                            text(tr(
                                is_vi,
                                "Chưa có từ ngoại lệ Tiếng Anh.",
                                "No custom English exceptions yet.",
                            ))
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
                    text(if is_vi {
                        format!(
                            "Từ Tiếng Việt ngoại lệ không trả về EN ({})",
                            eng.user_vietnamese_words.len()
                        )
                    } else {
                        format!(
                            "Custom Vietnamese Words Never Reverted ({})",
                            eng.user_vietnamese_words.len()
                        )
                    })
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.text_secondary),
                    row![
                        text_input(
                            tr(is_vi, "vd: xoã, chảnh, quẩy...", "e.g. xoã, chảnh, quẩy..."),
                            &app.user_vn_word_input,
                        )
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
                            text(tr(
                                is_vi,
                                "Chưa có từ Tiếng Việt tuỳ chỉnh.",
                                "No custom Vietnamese words yet.",
                            ))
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

    // 5. Injection Mode & Interactive Custom Global Hotkey Recorder
    let hotkey_conflicts = plat.find_hotkey_conflicts();
    let disabled_hk = CustomHotkey::disabled();
    let mut injection_col = column![
        text(tr(
            is_vi,
            "Phương thức chèn ký tự & Phím tắt toàn cục",
            "Keystroke Injection & Global Hotkey Recorder",
        ))
        .size(13.5)
        .font(semibold_font())
        .color(p.text_primary),
        row![
            option_card(
                p,
                tr(is_vi, "Tự động (Khuyên dùng)", "Auto (Recommended)"),
                tr(
                    is_vi,
                    "Tối ưu riêng cho Chrome, Edge, Office & Terminal",
                    "Adaptive strategy for Chrome, Edge, Office & Terminals",
                ),
                plat.injection_mode == InjectionMode::Auto,
                Message::SetInjectionMode(InjectionMode::Auto),
            ),
            option_card(
                p,
                tr(is_vi, "Siêu tốc (FastAtomic)", "FastAtomic"),
                tr(
                    is_vi,
                    "Gửi SendInput trực tiếp trong 1 lần gọi, tối ưu độ trễ",
                    "Single-call SendInput batch for lowest latency",
                ),
                plat.injection_mode == InjectionMode::FastAtomic,
                Message::SetInjectionMode(InjectionMode::FastAtomic),
            ),
            option_card(
                p,
                tr(is_vi, "Chống gợi ý (AutocompleteSafe)", "AutocompleteSafe"),
                tr(
                    is_vi,
                    "Ngắt gợi ý thanh địa chỉ trình duyệt & ô công thức Excel",
                    "Neutralizes browser Omnibox & Excel formula autocomplete",
                ),
                plat.injection_mode == InjectionMode::AutocompleteSafe,
                Message::SetInjectionMode(InjectionMode::AutocompleteSafe),
            ),
        ]
        .spacing(8),
        row![
            switch_row(
                p,
                "Ctrl + Shift",
                tr(is_vi, "Chuyển nhanh VI / EN", "Quick toggle VI / EN"),
                plat.ctrl_shift_toggle,
                Message::SetCtrlShiftToggle,
            ),
            switch_row(
                p,
                "Alt + Z",
                tr(is_vi, "Chuyển nhanh VI / EN", "Quick toggle VI / EN"),
                plat.alt_z_toggle,
                Message::SetAltZToggle,
            ),
        ]
        .spacing(8),
        row![
            switch_row(
                p,
                "Alt + Shift",
                tr(
                    is_vi,
                    "Tổ hợp phụ quen thuộc Windows",
                    "Classic Windows secondary toggle chord",
                ),
                plat.alt_shift_toggle,
                Message::SetAltShiftToggle,
            ),
            switch_row(
                p,
                tr(
                    is_vi,
                    "Âm thanh bíp nhẹ khi đổi VI/EN",
                    "Subtle Audio Beep on VI/EN Switch",
                ),
                tr(
                    is_vi,
                    "Phát tín hiệu cao/thấp không cần nhìn khay hệ thống",
                    "High/low acoustic cue without looking at the taskbar",
                ),
                plat.sound_feedback_on_switch,
                Message::SetSoundFeedback,
            ),
        ]
        .spacing(8),
        text(tr(
            is_vi,
            "Bộ ghi phím tắt tương tác (nhấn Ghi phím rồi bấm tổ hợp bất kỳ, nhấn Esc để huỷ)",
            "Interactive Hotkey Recorder (click Record, press any shortcut, Esc to cancel)",
        ))
        .size(11.5)
        .font(semibold_font())
        .color(p.text_secondary),
        row![
            hotkey_recorder_slot(
                p,
                is_vi,
                tr(is_vi, "Phím chuyển VI/EN phụ", "Custom VI/EN Toggle"),
                plat.vi_toggle_custom_hotkey.as_ref().unwrap_or(&disabled_hk),
                HotkeyRecordTarget::ViToggle,
                app.recording_hotkey == Some(HotkeyRecordTarget::ViToggle),
                false,
            ),
            hotkey_recorder_slot(
                p,
                is_vi,
                tr(is_vi, "Phím AI Command Bar", "AI Command Bar"),
                &plat.ai_hotkey,
                HotkeyRecordTarget::AiBar,
                app.recording_hotkey == Some(HotkeyRecordTarget::AiBar),
                true,
            ),
            hotkey_recorder_slot(
                p,
                is_vi,
                tr(is_vi, "Chuyển mã Clipboard", "Quick-Convert Clipboard"),
                &plat.quick_convert_hotkey,
                HotkeyRecordTarget::QuickConvert,
                app.recording_hotkey == Some(HotkeyRecordTarget::QuickConvert),
                true,
            ),
        ]
        .spacing(8),
    ]
    .spacing(10);

    if !hotkey_conflicts.is_empty() {
        let conflict_str = format_hotkey_conflicts(&hotkey_conflicts, is_vi);
        injection_col = injection_col.push(banner(
            p,
            PillTone::Warn,
            text(if is_vi {
                format!("Cảnh báo trùng phím tắt: {conflict_str}")
            } else {
                format!("Hotkey conflict warning: {conflict_str}")
            })
            .size(11.5)
            .color(p.warn),
        ));
    }

    let injection_card = bento_card(p, injection_col).width(Length::Fill);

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
        .id(iced::widget::Id::new(ENGINE_SCROLL_ID))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(scrollable_style(p))
        .into()
}

fn hotkey_recorder_slot<'a>(
    p: PaletteTokens,
    is_vi: bool,
    title: &'static str,
    hk: &CustomHotkey,
    target: HotkeyRecordTarget,
    is_recording: bool,
    has_default: bool,
) -> Element<'a, Message> {
    let badge_text = if is_recording {
        tr(
            is_vi,
            "Đang chờ phím... (Esc huỷ)",
            "Press keys... (Esc cancel)",
        )
        .to_string()
    } else {
        hotkey_display_localized(hk, is_vi)
    };
    let badge_tone = if is_recording {
        PillTone::Warn
    } else if hk.is_enabled() {
        PillTone::Accent
    } else {
        PillTone::Neutral
    };

    let mut actions = row![].spacing(5).align_y(Alignment::Center);
    if is_recording {
        actions = actions.push(
            button(
                text(tr(is_vi, "Huỷ", "Cancel"))
                    .size(11.0)
                    .font(semibold_font()),
            )
            .padding(Padding::from([4, 9]))
            .on_press(Message::CancelHotkeyRecord)
            .style(secondary_button_style(p, 7.0)),
        );
    } else {
        actions = actions.push(tip(
            button(
                text(tr(is_vi, "Ghi phím", "Record"))
                    .size(11.0)
                    .font(semibold_font()),
            )
            .padding(Padding::from([4, 9]))
            .on_press(Message::StartHotkeyRecord(target))
            .style(primary_button_style(p, 7.0)),
            tr(
                is_vi,
                "Nhấn rồi bấm tổ hợp phím mới (Ctrl/Alt/Shift/Win + phím hoặc F1–F12)",
                "Click then press a shortcut (Ctrl/Alt/Shift/Win + key or F1–F12)",
            ),
            p,
        ));
        if hk.is_enabled() {
            actions = actions.push(
                button(text(tr(is_vi, "Xoá", "Clear")).size(11.0))
                    .padding(Padding::from([4, 8]))
                    .on_press(Message::ClearCustomHotkey(target))
                    .style(danger_button_style(p, 7.0)),
            );
        }
        if has_default {
            actions = actions.push(
                button(text(tr(is_vi, "Mặc định", "Default")).size(11.0))
                    .padding(Padding::from([4, 8]))
                    .on_press(Message::ResetCustomHotkey(target))
                    .style(secondary_button_style(p, 7.0)),
            );
        }
    }

    container(
        column![
            text(title)
                .size(11.5)
                .font(semibold_font())
                .color(p.text_secondary),
            status_pill(p, badge_tone, badge_text),
            actions,
        ]
        .spacing(7),
    )
    .width(Length::Fill)
    .padding(Padding::from([10, 12]))
    .style(move |_| container::Style {
        background: Some(Background::Color(if is_recording {
            p.warn_bg
        } else {
            p.bg_recessed
        })),
        border: Border {
            color: if is_recording {
                p.warn_border
            } else {
                p.border_subtle
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    })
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
    .height(Length::Fixed(74.0))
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

/// Deterministic `BTreeMap` keymap conflict detector allowing valid shared modifiers (`ă`+`ơ/ư` or `â`+`ê`+`ô`).
fn find_keymap_conflicts(km: &minkey_core::CustomKeymap, is_vi: bool) -> Vec<String> {
    let pairs: [(&str, char); 12] = [
        (tr(is_vi, "Sắc", "Acute"), km.tone_sac),
        (tr(is_vi, "Huyền", "Grave"), km.tone_huyen),
        (tr(is_vi, "Hỏi", "Hook"), km.tone_hoi),
        (tr(is_vi, "Ngã", "Tilde"), km.tone_nga),
        (tr(is_vi, "Nặng", "Dot"), km.tone_nang),
        (tr(is_vi, "Xoá dấu", "Clear"), km.remove_tone),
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
        let is_valid_breve_horn = names.iter().all(|&n| n == "ă" || n == "ơ/ư");
        let is_valid_circumflex = names.iter().all(|&n| n == "â" || n == "ê" || n == "ô");
        if !(is_valid_breve_horn || is_valid_circumflex) {
            out.push(format!("'{}' ({})", ch, names.join(" & ")));
        }
    }
    out
}
