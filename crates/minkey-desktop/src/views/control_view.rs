use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Element, Length, Padding};
use minkey_core::{Charset, InputMethod, Tone};
use minstudio_ui::fonts::{DISPLAY_SEMIBOLD, MONO_MEDIUM, UI_SEMIBOLD};
use minstudio_ui::theme::ghost_btn_style;
use minstudio_ui::widgets::{keycap, v_divider};
use minstudio_ui::{focus_column_stage, focus_stage_frame};

use crate::app::{Message, MinKeyApp, NavTab, input_method_vn_name};
use crate::icons::IconKind;
use crate::theme::{
    PaletteTokens, focus_sandbox_container_style, focus_toggle_capsule_style, focus_toggle_ink,
    sandbox_input_style, secondary_button_style,
};
use crate::widgets::bento::{
    PillTone, banner, focus_live_dot, focus_quick_capsule, focus_syllable_chip, mono_font,
    segmented_bar, semibold_font, status_pill, tip_top,
};
use crate::widgets::liquid_orb::focus_v_e_orb;

const HERO_METHODS_VI: [(InputMethod, &str); 5] = [
    (InputMethod::Telex, "Telex"),
    (InputMethod::Vni, "VNI"),
    (InputMethod::SimpleTelex, "Simple Telex"),
    (InputMethod::Viqr, "VIQR"),
    (InputMethod::Custom, "Tuỳ chỉnh"),
];

const HERO_METHODS_EN: [(InputMethod, &str); 5] = [
    (InputMethod::Telex, "Telex"),
    (InputMethod::Vni, "VNI"),
    (InputMethod::SimpleTelex, "Simple Telex"),
    (InputMethod::Viqr, "VIQR"),
    (InputMethod::Custom, "Custom"),
];

pub fn view<'a>(app: &'a MinKeyApp, p: PaletteTokens) -> Element<'a, Message> {
    let t = p.to_studio_theme();
    let eng = app.engine();
    let plat = app.platform();
    let vi = eng.vietnamese_enabled;
    let is_vi = app.ui_is_vi();

    let method_name = input_method_vn_name(eng.input_method);
    let method_upper = match eng.input_method {
        InputMethod::Telex => "TELEX",
        InputMethod::SimpleTelex => "SIMPLE TELEX",
        InputMethod::Vni => "VNI",
        InputMethod::Viqr => "VIQR",
        InputMethod::Custom => {
            if is_vi {
                "TUỲ CHỈNH"
            } else {
                "CUSTOM"
            }
        }
    };
    let charset_short = match eng.charset {
        Charset::Unicode => "Unicode",
        Charset::UnicodeComposite => "NFD",
        Charset::VniWindows => "VNI Win",
        Charset::Tcvn3 => "TCVN3",
        Charset::Cp1258 => "CP1258",
    };

    // -------------------------------------------------------------------------
    // 1. TOP CENTERED DYNAMIC ISLAND (Hook Health · Active App · Telex/VNI · Live Status)
    // -------------------------------------------------------------------------
    let led_color = if app.bypass_reason.is_some() {
        p.warn
    } else if vi {
        p.ok
    } else {
        p.text_muted
    };

    let latency_text = if app.last_latency_us == 0 {
        if is_vi {
            "Sẵn sàng".to_string()
        } else {
            "Ready".to_string()
        }
    } else {
        format!("{} µs", app.last_latency_us)
    };

    let reinstalls = app.shared.hook_reinstall_count();
    let stuck_rec = app.shared.stuck_mod_recoveries();

    let hook_app_label = if let Some(reason) = &app.bypass_reason {
        let short: String = reason.chars().take(20).collect();
        format!("Bypass · {short}")
    } else if !app.current_app.exe_name.is_empty() {
        let exe: String = app.current_app.exe_name.chars().take(18).collect();
        if reinstalls > 0 || stuck_rec > 0 {
            format!("{exe} · Heal {}", reinstalls + stuck_rec)
        } else {
            format!("{exe} · Hook OK")
        }
    } else if reinstalls > 0 || stuck_rec > 0 {
        format!("Hook OK · Heal {}", reinstalls + stuck_rec)
    } else {
        "Hook OK".to_string()
    };

    let live_status_btn = tip_top(
        button(
            row![
                focus_live_dot(p, led_color, 7.5),
                text(if vi { "VI" } else { "EN" })
                    .font(MONO_MEDIUM)
                    .size(11.0)
                    .color(if vi { t.accent_text } else { p.text_primary }),
                text("·").size(10.5).color(p.text_muted),
                text(latency_text)
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(p.text_secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([3, 8]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(Message::ToggleVietnamese),
        if is_vi {
            "Trạng thái bộ gõ & độ trễ Native Rust (Nhấn chuyển VI/EN)"
        } else {
            "Live IME status & Native Rust latency (Click to toggle VI/EN)"
        },
        p,
    );

    let hook_health_btn = tip_top(
        button(
            text(hook_app_label)
                .font(MONO_MEDIUM)
                .size(10.5)
                .color(if app.bypass_reason.is_some() {
                    p.warn
                } else {
                    p.text_secondary
                }),
        )
        .padding(Padding::from([3, 8]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(Message::SelectTab(NavTab::Apps)),
        if is_vi {
            "Ứng dụng hiện hành & sức khoẻ Keyboard Hook (Mở Quy tắc Ứng dụng)"
        } else {
            "Active app & Keyboard Hook health (Open Smart App Rules)"
        },
        p,
    );

    let telex_island_btn = button(text("Telex").font(UI_SEMIBOLD).size(10.5))
        .padding(Padding::from([3, 8]))
        .style(ghost_btn_style(t, eng.input_method == InputMethod::Telex, 999.0))
        .on_press(Message::SetInputMethod(InputMethod::Telex));

    let vni_island_btn = button(text("VNI").font(UI_SEMIBOLD).size(10.5))
        .padding(Padding::from([3, 8]))
        .style(ghost_btn_style(t, eng.input_method == InputMethod::Vni, 999.0))
        .on_press(Message::SetInputMethod(InputMethod::Vni));

    let mut island_row = row![
        live_status_btn,
        v_divider(t, 14.0),
        hook_health_btn,
        v_divider(t, 14.0),
        telex_island_btn,
        vni_island_btn,
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if !matches!(eng.input_method, InputMethod::Telex | InputMethod::Vni) {
        island_row = island_row.push(status_pill(p, PillTone::Accent, method_name));
    }

    island_row = island_row.push(
        button(
            text(charset_short)
                .font(MONO_MEDIUM)
                .size(10.0)
                .color(p.text_muted),
        )
        .padding(Padding::from([3, 7]))
        .style(ghost_btn_style(t, false, 999.0))
        .on_press(Message::SelectTab(NavTab::Engine)),
    );

    // -------------------------------------------------------------------------
    // 2. CENTERED FOCAL HERO STAGE (Open See-Through Canvas + Glowing V/E Centerpiece)
    // -------------------------------------------------------------------------
    let mut hero_stack = column![]
        .spacing(14)
        .width(Length::Fill)
        .align_x(Alignment::Center);

    if let Some(reason) = &app.bypass_reason {
        hero_stack = hero_stack.push(
            container(banner(
                p,
                PillTone::Warn,
                row![
                    text(if is_vi {
                        format!("Đang tạm ngưng bộ gõ: {reason}")
                    } else {
                        format!("IME temporarily bypassed: {reason}")
                    })
                    .size(11.5)
                    .font(semibold_font())
                    .color(p.warn),
                    space::horizontal(),
                    text(if is_vi {
                        "Ô thử bên dưới vẫn gõ bình thường"
                    } else {
                        "Live sandbox remains active below"
                    })
                    .size(10.5)
                    .color(p.text_secondary),
                ]
                .align_y(Alignment::Center),
            ))
            .max_width(580.0),
        );
    }

    // 2A. Oversized Tactile Glowing V / E Mode Toggle Centerpiece
    let toggle_ink = focus_toggle_ink(p, vi);
    let hero_title = if vi {
        format!(
            "{} · {}",
            if is_vi { "TIẾNG VIỆT" } else { "VIETNAMESE" },
            method_upper
        )
    } else if is_vi {
        "TIẾNG ANH · EN".to_string()
    } else {
        "ENGLISH · DIRECT".to_string()
    };

    let hotkey_summary = plat.vi_toggle_hotkey_summary();
    let toggle_tooltip = if is_vi {
        if vi {
            format!("Đang bật Tiếng Việt ({hotkey_summary}) · Nhấn chuyển nhanh sang Tiếng Anh")
        } else {
            format!("Đang gõ Tiếng Anh ({hotkey_summary}) · Nhấn bật lại Tiếng Việt")
        }
    } else if vi {
        format!("Vietnamese IME active ({hotkey_summary}) · Click to switch to Direct English")
    } else {
        format!("Direct English mode ({hotkey_summary}) · Click to enable Vietnamese IME")
    };

    let centerpiece_toggle = tip_top(
        button(
            row![
                focus_v_e_orb(vi, p, t),
                text(hero_title)
                    .font(DISPLAY_SEMIBOLD)
                    .size(17.5)
                    .color(toggle_ink),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(64.0))
        .padding(Padding {
            top: 10.0,
            right: 28.0,
            bottom: 10.0,
            left: 11.0,
        })
        .style(focus_toggle_capsule_style(p, t, vi))
        .on_press(Message::ToggleVietnamese),
        toggle_tooltip,
        p,
    );

    hero_stack = hero_stack.push(centerpiece_toggle);

    // 2B. Clean Compact Input Method Pills directly below centerpiece
    let methods = if is_vi {
        &HERO_METHODS_VI
    } else {
        &HERO_METHODS_EN
    };
    let method_pills = segmented_bar(p, methods, eng.input_method, Message::SetInputMethod, false);
    hero_stack = hero_stack.push(method_pills);

    // 2C. Minimalist Live Typing Sandbox Input + Inline Syllable Breakdown Chips
    let sandbox_placeholder = if is_vi {
        "gõ tiếng Việt nhanh..."
    } else {
        "type Vietnamese here..."
    };

    let mut sandbox_inner = row![
        text_input(sandbox_placeholder, &app.sandbox_text)
            .on_input(Message::SandboxTextChanged)
            .size(17.5)
            .padding(Padding::from([2, 2]))
            .width(Length::Fill)
            .style(sandbox_input_style(p)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if !app.sandbox_text.is_empty() {
        sandbox_inner = sandbox_inner.push(
            button(text(if is_vi { "Xoá" } else { "Clear" }).size(10.5))
                .padding(Padding::from([3, 9]))
                .on_press(Message::SandboxClear)
                .style(secondary_button_style(p, 999.0)),
        );
    } else {
        sandbox_inner = sandbox_inner.push(
            button(text(if is_vi { "Mẫu" } else { "Sample" }).size(10.5))
                .padding(Padding::from([3, 9]))
                .on_press(Message::SandboxInsertSample("Tiếng Việt mượt mà"))
                .style(secondary_button_style(p, 999.0)),
        );
    }

    let sandbox_box = container(sandbox_inner)
        .width(Length::Fill)
        .max_width(560.0)
        .padding(Padding::from([9, 14]))
        .style(focus_sandbox_container_style(p, t));

    // Inline syllable breakdown / word preview chips + live typing stats
    let mut chips_row = row![].spacing(6).align_y(Alignment::Center);
    if !app.live_word.is_empty() {
        chips_row = chips_row.push(status_pill(p, PillTone::Accent, app.live_word.as_str()));
    }
    if let Some(b) = &app.live_breakdown {
        if !b.initial.is_empty() {
            chips_row = chips_row.push(focus_syllable_chip(p, &b.initial, false));
        }
        if !b.medial.is_empty() {
            chips_row = chips_row.push(focus_syllable_chip(p, &b.medial, false));
        }
        if !b.nucleus.is_empty() {
            chips_row = chips_row.push(focus_syllable_chip(p, &b.nucleus, true));
        }
        if !b.coda.is_empty() {
            chips_row = chips_row.push(focus_syllable_chip(p, &b.coda, false));
        }
        chips_row = chips_row.push(focus_syllable_chip(
            p,
            tone_label(b.tone, is_vi),
            b.tone != Tone::Ngang,
        ));
    } else if !app.sandbox_text.trim().is_empty() {
        for word in app.sandbox_text.split_whitespace().take(4) {
            chips_row = chips_row.push(focus_syllable_chip(p, word, false));
        }
    } else if is_vi {
        chips_row = chips_row
            .push(focus_syllable_chip(p, "Âm đầu", false))
            .push(focus_syllable_chip(p, "Âm chính", false))
            .push(focus_syllable_chip(p, "Âm cuối", false))
            .push(focus_syllable_chip(p, "Thanh", false));
    } else {
        chips_row = chips_row
            .push(focus_syllable_chip(p, "Initial", false))
            .push(focus_syllable_chip(p, "Nucleus", false))
            .push(focus_syllable_chip(p, "Coda", false))
            .push(focus_syllable_chip(p, "Tone", false));
    }

    let stats = &app.store.typing_stats;
    chips_row = chips_row.push(space::horizontal());
    if stats.vietnamese_words > 0 || stats.snippet_expansions > 0 {
        let stats_label = if is_vi {
            format!(
                "{} từ VI · {} gõ tắt",
                stats.vietnamese_words, stats.snippet_expansions
            )
        } else {
            format!(
                "{} VI words · {} macros",
                stats.vietnamese_words, stats.snippet_expansions
            )
        };
        chips_row = chips_row.push(
            text(stats_label)
                .font(mono_font())
                .size(10.5)
                .color(p.text_muted),
        );
    } else {
        chips_row = chips_row.push(keycap(t, "Ctrl+K"));
    }

    let sandbox_group = column![
        sandbox_box,
        container(chips_row).width(Length::Fill).max_width(560.0),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_x(Alignment::Center);

    hero_stack = hero_stack.push(sandbox_group);

    // 2D. Quick AI Command Bar Trigger Capsule + Compact Smart Context Pills Row
    let ai_hotkey = plat.ai_hotkey.display_label();
    let ai_label = if ai_hotkey == "Đã tắt" {
        "AI Command Bar".to_string()
    } else {
        format!("{} · AI", ai_hotkey.replace(" + ", "+"))
    };

    let ai_capsule = tip_top(
        focus_quick_capsule(
            p,
            t,
            IconKind::Sparkles,
            t.accent_to,
            ai_label,
            app.active_profile().ai.enabled,
            Message::OpenAiBar,
        ),
        if is_vi {
            "Mở nhanh AI Command Bar (Sửa dấu, dịch song ngữ, viết lại)"
        } else {
            "Launch Inline AI Command Bar (Restore accents, translate, rewrite)"
        },
        p,
    );

    let smart_en_capsule = tip_top(
        focus_quick_capsule(
            p,
            t,
            IconKind::SmartEn,
            p.feat_cyan,
            "Smart EN",
            eng.smart_english_restore,
            Message::SetSmartEnglish(!eng.smart_english_restore),
        ),
        if is_vi {
            "Smart English Restore: Tự giữ nguyên từ tiếng Anh, URL & tên biến code"
        } else {
            "Smart English Restore: Auto-preserve English words, URLs & code identifiers"
        },
        p,
    );

    let per_app_label = if is_vi { "Theo App" } else { "Per-App" };
    let per_app_capsule = tip_top(
        focus_quick_capsule(
            p,
            t,
            IconKind::Layers,
            p.feat_violet,
            per_app_label,
            plat.smart_per_app_enabled,
            Message::SetSmartPerApp(!plat.smart_per_app_enabled),
        ),
        if is_vi {
            "Smart Per-App: Nhớ trạng thái VI/EN riêng cho từng ứng dụng"
        } else {
            "Smart Per-App: Remember VI/EN mode individually per application"
        },
        p,
    );

    let hud_capsule = tip_top(
        focus_quick_capsule(
            p,
            t,
            IconKind::CaretHud,
            p.feat_emerald,
            "Caret HUD",
            plat.show_floating_hud,
            Message::SetShowFloatingHud(!plat.show_floating_hud),
        ),
        if is_vi {
            "Floating Caret HUD: Hiện nhãn VI/EN siêu gọn ngay tại con trỏ"
        } else {
            "Floating Caret HUD: Show compact VI/EN indicator right at caret"
        },
        p,
    );

    let game_capsule = tip_top(
        focus_quick_capsule(
            p,
            t,
            IconKind::Gamepad,
            p.feat_amber,
            "Game",
            plat.game_fullscreen_bypass,
            Message::SetGameBypass(!plat.game_fullscreen_bypass),
        ),
        if is_vi {
            "Chế độ Game: Tự bypass hook khi chơi Game toàn màn hình"
        } else {
            "Game Mode: Auto-bypass keyboard hook in fullscreen Direct3D/Vulkan games"
        },
        p,
    );

    let quick_row = row![
        ai_capsule,
        smart_en_capsule,
        per_app_capsule,
        hud_capsule,
        game_capsule,
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    hero_stack = hero_stack.push(quick_row);

    let hero_stage = focus_stage_frame(t, 680.0, 24, hero_stack);
    focus_column_stage(t, island_row, hero_stage)
}

fn tone_label(tone: Tone, is_vi: bool) -> &'static str {
    if is_vi {
        match tone {
            Tone::Ngang => "Ngang",
            Tone::Sac => "Sắc",
            Tone::Huyen => "Huyền",
            Tone::Hoi => "Hỏi",
            Tone::Nga => "Ngã",
            Tone::Nang => "Nặng",
        }
    } else {
        match tone {
            Tone::Ngang => "Level",
            Tone::Sac => "Acute",
            Tone::Huyen => "Grave",
            Tone::Hoi => "Hook",
            Tone::Nga => "Tilde",
            Tone::Nang => "Dot",
        }
    }
}
