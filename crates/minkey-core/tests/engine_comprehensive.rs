use chrono::TimeZone;
use minkey_core::{
    Charset, Engine, EngineConfig, InputMethod, KeyAction, SnippetContext, SnippetEntry,
    TextCaseTransform, ToneStyle, convert_text, strip_diacritics,
};

fn telex_modern(s: &str) -> String {
    let cfg = EngineConfig {
        snippets_enabled: false,
        ..Default::default()
    };
    let mut engine = Engine::new(cfg);
    engine.feed_str(s)
}

fn telex_traditional(s: &str) -> String {
    let cfg = EngineConfig {
        tone_style: ToneStyle::Traditional,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut engine = Engine::new(cfg);
    engine.feed_str(s)
}

#[test]
fn test_complex_vietnamese_syllables_telex() {
    let cases = [
        ("tieengs ", "tiếng "),
        ("vieetj ", "việt "),
        ("nghieeng ", "nghiêng "),
        ("khuya ", "khuya "),
        ("khuyur ", "khuỷu "),
        ("thuowr ", "thuở "),
        ("thuowngr ", "thưởng "),
        ("huow ", "huơ "),
        ("huowng ", "hương "),
        ("huowu ", "hươu "),
        ("quowr ", "quở "),
        ("quoocs ", "quốc "),
        ("giuowngf ", "giường "),
        ("gieengs ", "giếng "),
        ("giwx ", "giữ "),
        ("giwax ", "giữa "),
        ("gif ", "gì "),
        ("giaf ", "già "),
        ("gifa ", "già "),
        ("ginf ", "gìn "),
        ("xooong ", "xoong "),
        ("xong ", "xong "),
        ("xoong ", "xông "),
        ("ngoawnf ngoeof ", "ngoằn ngoèo "),
        ("chuyeenj ", "chuyện "),
        ("nguyeenx ", "nguyễn "),
        ("ruowuj ", "rượu "),
        // All 3 common ways of typing `được`!
        ("dduowcj ", "được "),
        ("dduwowcj ", "được "),
        ("dduwocj ", "được "),
        ("nuwowcs ", "nước "),
        ("muowif ", "mười "),
        ("cuar ", "của "),
        ("cuawr ", "cửa "),
    ];

    for (raw, expected) in cases {
        assert_eq!(
            telex_modern(raw),
            expected,
            "Failed on Telex input: {raw:?}"
        );
    }
}

#[test]
fn test_free_tone_marking_and_tone_switching() {
    // Free-order modifiers and tones at the end of syllable
    assert_eq!(telex_modern("tienges "), "tiếng ");
    assert_eq!(telex_modern("muonos "), "muốn ");
    assert_eq!(telex_modern("tuyetes "), "tuyết ");
    assert_eq!(telex_modern("tuanaf "), "tuần ");
    assert_eq!(telex_modern("duocwj "), "dược ");
    assert_eq!(telex_modern("dduocwj "), "được ");
}

#[test]
fn test_tone_changing_and_removal() {
    assert_eq!(telex_modern("toans"), "toán");
    assert_eq!(telex_modern("toansf"), "toàn");
    assert_eq!(telex_modern("toansfr"), "toản");
    assert_eq!(telex_modern("toansfrx"), "toãn");
    assert_eq!(telex_modern("toansfrxj"), "toạn");
    assert_eq!(telex_modern("toansfrxjz"), "toan");
}

#[test]
fn test_modern_vs_traditional_tone_placement() {
    let pairs = [
        ("hoaf ", "hoà ", "hòa "),
        ("hoas ", "hoá ", "hóa "),
        ("khoer ", "khoẻ ", "khỏe "),
        ("xoef ", "xoè ", "xòe "),
        ("thuyr ", "thuỷ ", "thủy "),
        ("tuyf ", "tuỳ ", "tùy "),
        ("nguyj ", "nguỵ ", "ngụy "),
        // Must remain IDENTICAL in both styles (`qu` initial & closed syllables)
        ("quys ", "quý ", "quý "),
        ("quaf ", "quà ", "quà "),
        ("quar ", "quả ", "quả "),
        ("hoangf ", "hoàng ", "hoàng "),
        ("toans ", "toán ", "toán "),
        ("xoetj ", "xoẹt ", "xoẹt "),
        ("tuyts ", "tuýt ", "tuýt "),
    ];

    for (raw, expected_modern, expected_trad) in pairs {
        assert_eq!(
            telex_modern(raw),
            expected_modern,
            "Modern style mismatch for {raw:?}"
        );
        assert_eq!(
            telex_traditional(raw),
            expected_trad,
            "Traditional style mismatch for {raw:?}"
        );
    }
}

#[test]
fn test_uppercase_and_mixed_case_sentences() {
    assert_eq!(
        telex_modern("CHUWX QUOOCS NGWX VIEETJ NAM "),
        "CHỮ QUỐC NGỮ VIỆT NAM "
    );
    assert_eq!(telex_modern("DDaf Nawxng Vieetj Nam "), "Đà Nẵng Việt Nam ");
    // Standard Telex double-key escape (`gass` -> `gas`, `tass` -> `tas`)
    assert_eq!(telex_modern("gass tass "), "gas tas ");
}

#[test]
fn test_smart_english_auto_restore() {
    let english_words = [
        "window ",
        "raw ",
        "law ",
        "saw ",
        "draw ",
        "view ",
        "review ",
        "user ",
        "use ",
        "true ",
        "value ",
        "series ",
        "function ",
        "json ",
        "javascript ",
        "zero ",
        "string ",
        "status ",
        "state ",
        "style ",
        "start ",
        "smart ",
        "struct ",
        "create ",
        "process ",
        "private ",
        "props ",
        "class ",
        "switch ",
        "swim ",
        "twitter ",
        "web ",
        "wifi ",
        "work ",
        "word ",
        "warm ",
        "text ",
        "next ",
        "left ",
        "soft ",
        "shift ",
        "part ",
        "sort ",
        "port ",
        "short ",
        "sport ",
        "boolean ",
        "google ",
        "document ",
        "choose ",
        "await ",
        "export ",
        "root ",
        "boot ",
        "loop ",
        "hoop ",
        "meet ",
        "keep ",
        "deep ",
        "was ",
        "way ",
        "war ",
        "win ",
        "wow ",
        "pass ",
        "mass ",
        "boss ",
        "loss ",
        "less ",
        "miss ",
        "off ",
        "buff ",
        "diff ",
        "err ",
        "arr ",
        "dad ",
        "did ",
        "dead ",
        "download ",
        "discord ",
    ];

    for word in english_words {
        assert_eq!(
            telex_modern(word),
            word,
            "Smart English Restore failed to preserve English word: {word:?}"
        );
    }

    // Meanwhile explicit `uwas ` (typed with `uw`, not bare `w`) MUST stay Vietnamese `ứa `!
    assert_eq!(telex_modern("uwas "), "ứa ");
    // And Vietnamese chat abbreviations starting with `dd` MUST stay `đc `, `đt `, `đk `!
    assert_eq!(telex_modern("ddc "), "đc ");
    assert_eq!(telex_modern("ddt "), "đt ");
    assert_eq!(telex_modern("ddk "), "đk ");
}

#[test]
fn test_mixed_bilingual_sentence() {
    let raw = "Minhf ddang code function xuwr lys string trong window vaof buooir sangs ";
    let expected = "Mình đang code function xử lý string trong window vào buổi sáng ";
    assert_eq!(telex_modern(raw), expected);
}

#[test]
fn test_vni_viqr_brackets_and_shorthands() {
    // VNI
    let mut vni_cfg = EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut vni = Engine::new(vni_cfg.clone());
    assert_eq!(
        vni.feed_str("Tie61ng Vie65t d9u7o75c ha82ng nga2y "),
        "Tiếng Việt được hằng ngày "
    );
    // VNI double-digit undo (`11` -> literal `1`)
    vni_cfg.smart_english_restore = true;
    let mut vni2 = Engine::new(vni_cfg);
    assert_eq!(vni2.feed_str("a11 "), "a1 ");

    // VIQR
    let viqr_cfg = EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut viqr = Engine::new(viqr_cfg);
    assert_eq!(
        viqr.feed_str("Tie^'ng Vie^.t ddu+o+.c "),
        "Tiếng Việt được "
    );

    // Telex Bracket vowels `[` -> `ơ`, `]` -> `ư`, and double `[[` -> `[`
    assert_eq!(telex_modern("m[s n]s "), "mớ nứ ");
    assert_eq!(telex_modern("[[ "), "[ ");
    assert_eq!(telex_modern("]] "), "] ");
}

#[test]
fn test_quick_consonants_accurately() {
    let quick_cfg = EngineConfig {
        quick_start_consonants: true,
        quick_end_consonants: true,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut quick_engine = Engine::new(quick_cfg);
    // `t-t-u-o-w-g-f` -> `th` + `ươ` + `ng` + `f` = `thường`
    // `c-c-i-h-s` -> `ch` + `i` + `nh` + `s` = `chính`
    // `k-k-a-k-s` -> `kh` + `a` + `ch` + `s` = `khách`
    assert_eq!(
        quick_engine.feed_str("ttuowgf ccihs kkaks "),
        "thường chính khách "
    );
}

#[test]
fn test_backspace_and_minimal_diff_actions() {
    let cfg = EngineConfig {
        snippets_enabled: false,
        ..Default::default()
    };
    let mut engine = Engine::new(cfg);

    // Plain ASCII keys should emit `PassThrough` (0 synthetic events!)
    assert_eq!(engine.process_char('t').action, KeyAction::PassThrough);
    assert_eq!(engine.process_char('i').action, KeyAction::PassThrough);
    assert_eq!(engine.process_char('e').action, KeyAction::PassThrough);

    // Second `e` transforms `tie` -> `tiê` (delete 1 char `'e'`, insert `"ê"`)
    assert_eq!(
        engine.process_char('e').action,
        KeyAction::Replace {
            backspace_count: 1,
            insert_text: "ê".to_string(),
            cursor_move_left: 0,
        }
    );

    assert_eq!(engine.process_char('n').action, KeyAction::PassThrough);
    assert_eq!(engine.process_char('g').action, KeyAction::PassThrough);

    // `'s'` transforms `tiêng` -> `tiếng` (LCP `"ti"`, delete 3 chars `"êng"`, insert `"ếng"`)
    assert_eq!(
        engine.process_char('s').action,
        KeyAction::Replace {
            backspace_count: 3,
            insert_text: "ếng".to_string(),
            cursor_move_left: 0,
        }
    );

    // Backspace test via `feed_str` (`\u{0008}` = Backspace):
    // `"tieengs"` ("tiếng") + Backspace -> `"tiến"`, `"tieengs\u{0008}p "` -> `"tiếp "`
    let mut engine2 = Engine::new(EngineConfig {
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(engine2.feed_str("tieengs\u{0008} "), "tiến ");
    assert_eq!(engine2.feed_str("tieengs\u{0008}\u{0008}p "), "tiếp ");
}

#[test]
fn test_backspace_recovery_across_digits_typos_and_spaces() {
    // 1. Telex: `"la2"` -> Backspace `'2'` -> `'f'` => `"là"` (exact user scenario!)
    assert_eq!(telex_modern("la2\u{0008}f "), "là ");
    assert_eq!(telex_modern("la23\u{0008}\u{0008}f "), "là ");
    assert_eq!(telex_modern("la \u{0008}f "), "là ");
    assert_eq!(telex_modern("la;\u{0008}f "), "là ");
    // Vietnamese word followed by number stays intact (`"tháng2"`), and Backspace recalls `"tháng"`
    assert_eq!(telex_modern("thangs2 "), "tháng2 ");
    assert_eq!(telex_modern("thangs2\u{0008}f "), "thàng ");
    // Mid-word typo (`"tieenk"` auto-restored) -> Backspace `'k'` -> `"tiên"` + `"gs"` => `"tiếng"`!
    assert_eq!(telex_modern("tieenk\u{0008}gs "), "tiếng ");
    // Double-key escape (`"tassk"`) -> 1 Backspace stays `"tas"`, 2 Backspaces unlocks `"ta"` + `'f'` => `"tà"`!
    assert_eq!(telex_modern("tassk\u{0008} "), "tas ");
    assert_eq!(telex_modern("tassk\u{0008}\u{0008}f "), "tà ");

    // 2. VNI: `"laf"` / `"la9"` / `"la "` -> Backspace -> `'2'` => `"là"` (exact user VNI scenarios!)
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(vni.feed_str("laf\u{0008}2 "), "là ");
    assert_eq!(vni.feed_str("la9\u{0008}2 "), "là ");
    assert_eq!(vni.feed_str("la \u{0008}2 "), "là ");
    assert_eq!(vni.feed_str("thang19 "), "tháng9 ");
    assert_eq!(vni.feed_str("thang19\u{0008}2 "), "thàng ");
    assert_eq!(vni.feed_str("tie61nk\u{0008}g "), "tiếng ");
}

#[test]
fn test_bidirectional_charsets_and_toolkit() {
    let sample =
        "Trăm năm trong cõi người ta, chữ tài chữ mệnh khéo là ghét nhau. Đỗ Mười ự ợ ẵ ẫ ỷ ỵ!";

    for charset in [
        Charset::Unicode,
        Charset::UnicodeComposite,
        Charset::VniWindows,
        Charset::Tcvn3,
        Charset::Cp1258,
    ] {
        let encoded = convert_text(
            sample,
            Charset::Unicode,
            charset,
            false,
            TextCaseTransform::Keep,
        );
        let roundtrip = convert_text(
            &encoded,
            charset,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep,
        );
        if charset == Charset::Tcvn3 {
            // TCVN3 folds uppercase toned vowels (`Đỗ Mười` -> `Đỗ Mười` because `Đ` and `M` are consonants!)
            assert_eq!(roundtrip, sample, "TCVN3 roundtrip failed");
        } else {
            assert_eq!(
                roundtrip, sample,
                "Roundtrip failed for charset {charset:?}"
            );
        }
    }

    assert_eq!(
        strip_diacritics("Tiếng Việt Đậm Đà Bản Sắc"),
        "Tieng Viet Dam Da Ban Sac"
    );
    assert_eq!(
        convert_text(
            "nguyễn văn an",
            Charset::Unicode,
            Charset::Unicode,
            false,
            TextCaseTransform::TitleCase
        ),
        "Nguyễn Văn An"
    );
}

#[test]
fn test_dynamic_snippets_cursor_and_unikey_import() {
    let mut engine = Engine::default();
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "mail".to_string(),
        expansion: "Kính gửi {{cursor}}, trân trọng!".to_string(),
        category: "Email".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "clip".to_string(),
        expansion: "[{{clipboard}} - {{date:YYYY-MM-DD}}]".to_string(),
        category: "Dynamic".to_string(),
        enabled: true,
        case_sensitive: false,
    });

    // 1. Case-adaptive built-in snippets (`ko` -> `không`, `Ko` -> `Không`, `KO` -> `KHÔNG`)
    assert_eq!(
        engine.feed_str("ko Ko KO vn "),
        "không Không KHÔNG Việt Nam "
    );

    // 2. Cursor positioning (`{{cursor}}` types right inside the template!)
    // Typing `mail ` expands to `"Kính gửi , trân trọng! "` and moves cursor back before `", trân trọng! "`
    // so typing `"Anh Minh"` inserts right after `"Kính gửi "`!
    assert_eq!(
        engine.feed_str("mail Anh Minh"),
        "Kính gửi Anh Minh, trân trọng! "
    );

    // 3. Dynamic timestamp + clipboard expansion
    let ctx = SnippetContext {
        timestamp: chrono::Local
            .with_ymd_and_hms(2026, 12, 1, 23, 45, 0)
            .unwrap(),
        clipboard_text: "MinKey v0.1".to_string(),
    };
    let expanded = engine
        .snippets()
        .expand("clip", &ctx)
        .expect("should expand clip");
    assert_eq!(expanded.text, "[MinKey v0.1 - 2026-12-01]");

    // 4. UniKey macro file import & export
    let unikey_sample = "\
;DO NOT DELETE THIS LINE*** version=1 ***
chxh:Cộng hoà Xã hội Chủ nghĩa Việt Nam
tphcm:Thành phố Hồ Chí Minh
";
    let imported = engine.snippets_mut().import_unikey_format(unikey_sample);
    assert_eq!(imported, 2);
    engine.reset();
    assert_eq!(engine.feed_str("tphcm "), "Thành phố Hồ Chí Minh ");
}

#[test]
fn test_authentic_vni_windows_compatibility() {
    // Real VNI-Windows (VNI-Times / UniKey) strings decoded to Unicode and re-encoded back
    let authentic_pairs = [
        (
            "Coäng hoaø xaõ hoäi chuû nghóa Vieät Nam",
            "Cộng hoà xã hội chủ nghĩa Việt Nam",
        ),
        (
            "ñöôïc ñaët taïi maët baèng naéng thaúng saün toå",
            "được đặt tại mặt bằng nắng thẳng sẵn tổ",
        ),
        (
            "CÖÛA TOÅ ÑAËT SAÜN THAÚNG VIEÄT",
            "CỬA TỔ ĐẶT SẴN THẲNG VIỆT",
        ),
        ("kî chò chí chæ chòu löïa", "kỵ chị chí chỉ chịu lựa"),
    ];

    for (vni_win, unicode) in authentic_pairs {
        let decoded = convert_text(
            vni_win,
            Charset::VniWindows,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep,
        );
        assert_eq!(
            decoded, unicode,
            "Authentic VNI-Windows decode failed for {vni_win:?}"
        );

        let reencoded = convert_text(
            unicode,
            Charset::Unicode,
            Charset::VniWindows,
            false,
            TextCaseTransform::Keep,
        );
        assert_eq!(
            reencoded, vni_win,
            "Authentic VNI-Windows encode failed for {unicode:?}"
        );
    }

    // Legacy 2-byte `y` + `0xEF` (`kyï`) also decodes cleanly to `kỵ`
    assert_eq!(
        convert_text(
            "kyï",
            Charset::VniWindows,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep
        ),
        "kỵ"
    );
}

#[test]
fn test_custom_keymap_distinct_and_symbol_keys() {
    use minkey_core::CustomKeymap;
    let cfg = EngineConfig {
        input_method: InputMethod::Custom,
        snippets_enabled: false,
        custom_keymap: CustomKeymap {
            circumflex_a: 'q',
            circumflex_e: '^',
            circumflex_o: '6',
            breve_a: '(',
            horn_ou: '+',
            tone_sac: '\'',
            ..CustomKeymap::default()
        },
        ..Default::default()
    };
    let mut engine = Engine::new(cfg);
    assert_eq!(
        engine.feed_str("taqm tie^'ng co6' ta(ng du+o+ng "),
        "tâm tiếng cố tăng dương "
    );
}

#[test]
fn test_w_undo_free_tone_off_phonotactics_and_backspace_raw() {
    // 1. Standalone `w` undo after consonants & `gi` (`tww` -> `tw`, `giww` -> `giw`, `ww` -> `w`)
    assert_eq!(telex_modern("ww tww giww "), "w tw giw ");

    // 2. `free_tone_marking = false` applies consistently to BreveA, HornOU, TelexW as well
    let strict_telex = EngineConfig {
        free_tone_marking: false,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut e_telex = Engine::new(strict_telex);
    assert_eq!(e_telex.feed_str("tangw duocw "), "tangw duocw ");
    assert_eq!(e_telex.feed_str("tawng dduowjc "), "tăng được ");

    let strict_vni = EngineConfig {
        input_method: InputMethod::Vni,
        free_tone_marking: false,
        snippets_enabled: false,
        ..Default::default()
    };
    let mut e_vni = Engine::new(strict_vni);
    assert_eq!(e_vni.feed_str("tan8 "), "tan8 ");
    assert_eq!(e_vni.feed_str("ta8n "), "tăn ");

    // 3. VNI delayed `9` undo (`da99` -> `da9`)
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(vni.feed_str("da99 "), "da9 ");

    // 4. Orthographic phonotactics: bare `qu` with tone (`qus`), `c` before `e/i`, `g` before `e`
    assert_eq!(telex_modern("qus ces cis ges ger "), "qus ces cis ges ger ");

    // 5. Backspace preserves original ASCII `raw_keys` when Smart English Restore triggers later
    assert_eq!(telex_modern("tieengs\u{0008}k "), "tieensk ");
}

#[test]
fn test_snippet_safety_clipboard_casing_and_raw_fallback() {
    let mut engine = Engine::default();
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "badfmt".to_string(),
        expansion: "Test {{date:%}} {{date:%Q}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "url".to_string(),
        expansion: "Link: {{clipboard}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "as".to_string(),
        expansion: "Anh Sơn".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });

    let ctx = SnippetContext {
        timestamp: chrono::Local
            .with_ymd_and_hms(2026, 12, 3, 10, 30, 0)
            .unwrap(),
        clipboard_text: "https://example.com/AbCdEf".to_string(),
    };

    // Malformed `{{date:%}}` must NEVER panic
    let bad = engine
        .snippets()
        .expand("badfmt", &ctx)
        .expect("should expand safely");
    assert_eq!(bad.text, "Test {{date:%}} {{date:%Q}}");

    // Uppercase trigger `URL` uppercases static text, NOT `{{clipboard}}` URL!
    let url = engine
        .snippets()
        .expand("URL", &ctx)
        .expect("should expand url");
    assert_eq!(url.text, "LINK: https://example.com/AbCdEf");

    // Snippet trigger colliding with Telex tone key (`as` -> `á` before fallback) still expands!
    assert_eq!(engine.feed_str("as "), "Anh Sơn ");
}

#[test]
fn test_v031_english_backspace_uu_diphthong_and_multibyte_backspace() {
    // 1. P0: English mode (`snippets_in_english_mode = true`) Backspace must NOT wipe whole word
    let en_cfg = EngineConfig {
        vietnamese_enabled: false,
        snippets_enabled: true,
        snippets_in_english_mode: true,
        ..Default::default()
    };
    let mut en = Engine::new(en_cfg.clone());
    assert_eq!(en.feed_str("hello \u{0008}\u{0008}"), "hell");
    let mut en2 = Engine::new(en_cfg.clone());
    assert_eq!(en2.feed_str("kox\u{0008} "), "không ");
    let mut en3 = Engine::new(en_cfg);
    assert_eq!(en3.feed_str("foo cd\u{0008}\u{0008}\u{0008}"), "foo");

    // 2. P1: `ưu` diphthong (`lưu`, `cứu`, `hữu`, `mưu`, `bưu`, `sưu`, `tựu`) across Telex/VNI/VIQR
    assert_eq!(
        telex_modern("luuw cuuws huuwx muuw buuw suuw tuuwj "),
        "lưu cứu hữu mưu bưu sưu tựu "
    );
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(vni.feed_str("luu7 cuu71 huu74 "), "lưu cứu hữu ");
    let mut viqr = Engine::new(EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(viqr.feed_str("luu+ cuu+' "), "lưu cứu ");

    // 3. P1: Backspacing last letter in multi-codepoint charsets leaves ZERO zombie chars
    for charset in [
        Charset::VniWindows,
        Charset::Cp1258,
        Charset::UnicodeComposite,
    ] {
        let mut e = Engine::new(EngineConfig {
            charset,
            snippets_enabled: false,
            ..Default::default()
        });
        assert_eq!(e.feed_str("as\u{0008}"), "", "Failed for {charset:?}");
        assert_eq!(e.feed_str("aas\u{0008}"), "", "Failed for {charset:?}");
        assert_eq!(e.feed_str("as\u{0008}b"), "b", "Failed for {charset:?}");
    }

    // 4. P1: `{{cursor}}` measures target charset length (VniWindows / NFD)
    let mut vni_snip = Engine::new(EngineConfig {
        charset: Charset::VniWindows,
        snippets_enabled: true,
        ..Default::default()
    });
    vni_snip.snippets_mut().upsert(SnippetEntry {
        trigger: "mail".to_string(),
        expansion: "Kính gửi {{cursor}}, trân trọng!".to_string(),
        category: "Email".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    let expected_vni = convert_text(
        "Kính gửi Anh Minh, trân trọng! ",
        Charset::Unicode,
        Charset::VniWindows,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(vni_snip.feed_str("mail Anh Minh"), expected_vni);
}

#[test]
fn test_v031_viqr_simpletelex_custom_and_english_double_tone() {
    // 1. P1: VIQR sentence punctuation (`.` / `?`), `\` escape, and locked-word boundary
    let mut viqr = Engine::new(EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(viqr.feed_str("tie^'ng. "), "tiếng. ");
    assert_eq!(viqr.feed_str("xin cha`o. "), "xin chào. ");
    assert_eq!(viqr.feed_str("To^i ddi\\. "), "Tôi đi. ");
    assert_eq!(viqr.feed_str("hello.to^i "), "hello.tôi ");

    // 2. P1: SimpleTelex must NOT convert `[` `]` `{` `}` into `ơ` `ư`
    let mut simple = Engine::new(EngineConfig {
        input_method: InputMethod::SimpleTelex,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(simple.feed_str("[1, 2] {tieengs} w "), "[1, 2] {tiếng} w ");

    // 3. P1: CustomKeymap with 2 shared circumflex keys & custom circumflex_o double undo
    use minkey_core::CustomKeymap;
    let mut c1 = Engine::new(EngineConfig {
        input_method: InputMethod::Custom,
        snippets_enabled: false,
        custom_keymap: CustomKeymap {
            circumflex_a: '^',
            circumflex_e: '^',
            circumflex_o: '6',
            ..CustomKeymap::default()
        },
        ..Default::default()
    });
    assert_eq!(c1.feed_str("ta^ te^ co66 "), "tâ tê co6 ");

    // 4. P1: Double-tone English words & Backspace on `pass` / `off` / `err`
    for w in [
        "worry ",
        "warranty ",
        "session ",
        "issue ",
        "assert ",
        "assign ",
        "sorry ",
        "coffee ",
        "dessert ",
        "guess ",
    ] {
        assert_eq!(telex_modern(w), w, "Corrupted English word: {w:?}");
    }
    assert_eq!(telex_modern("pass\u{0008}"), "pas");
    assert_eq!(telex_modern("pass\u{0008}\u{0008}"), "pa");
    assert_eq!(telex_modern("off\u{0008}"), "of");
    assert_eq!(telex_modern("err\u{0008}"), "er");

    // 5. P2: Phonotactics, standalone `w` undo, `dinhdd`, `quick_end_consonants` & `ooo` Backspace
    assert_eq!(
        telex_modern("nginx giis quus worm worn AWS laws dud "),
        "nginx giis quus worm worn AWS laws dud "
    );
    assert_eq!(
        telex_modern("waw giwaw wiw twnw Ww "),
        "waw giwaw wiw twnw W "
    );
    assert_eq!(telex_modern("xooo\u{0008}k "), "xok ");

    let mut no_restore = Engine::new(EngineConfig {
        smart_english_restore: false,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(no_restore.feed_str("dinhdd "), "dinhd ");

    let mut no_spell = Engine::new(EngineConfig {
        spellcheck_enabled: false,
        smart_english_restore: false,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(no_spell.feed_str("fee "), "fê ");

    let mut quick_end = Engine::new(EngineConfig {
        quick_end_consonants: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(quick_end.feed_str("bag\u{0008}k "), "bank ");

    // 6. P2: Snippets clipboard `{{cursor}}` safety, `{{{date}}}`, UniKey multiline/BOM/`#`, TitleCase, CP1258 `₫`
    let mut engine = Engine::default();
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "cc".to_string(),
        expansion: "Code: {{clipboard}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "brace".to_string(),
        expansion: "{{{date:YYYY}}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    let ctx = SnippetContext {
        timestamp: chrono::Local
            .with_ymd_and_hms(2026, 12, 5, 1, 0, 0)
            .unwrap(),
        clipboard_text: "foo {{cursor}} bar".to_string(),
    };
    let cc = engine.snippets().expand("cc", &ctx).unwrap();
    assert_eq!(cc.text, "Code: foo {{cursor}} bar");
    assert_eq!(cc.cursor_move_left, 0);
    assert_eq!(
        engine.snippets().expand("brace", &ctx).unwrap().text,
        "{2026}"
    );

    engine.snippets_mut().upsert(SnippetEntry {
        trigger: "#sig".to_string(),
        expansion: "Line1\nSĐT: 0901".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    let exported = engine.snippets().export_unikey_format();
    let mut imported_store = minkey_core::SnippetStore::new();
    let n = imported_store.import_unikey_format(&format!("\u{FEFF}{exported}"));
    assert!(n >= 1);
    assert_eq!(
        imported_store.expand("#sig", &ctx).unwrap().text,
        "Line1\nSĐT: 0901"
    );

    assert_eq!(
        convert_text(
            "'việt nam' “việt nam” {việt nam}",
            Charset::Unicode,
            Charset::Unicode,
            false,
            TextCaseTransform::TitleCase
        ),
        "'Việt Nam' “Việt Nam” {Việt Nam}"
    );
    let cp = convert_text(
        "50.000₫",
        Charset::Unicode,
        Charset::Cp1258,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(
        convert_text(
            &cp,
            Charset::Cp1258,
            Charset::Unicode,
            false,
            TextCaseTransform::Keep
        ),
        "50.000₫"
    );
}

#[test]
fn test_v060_english_telex_vni_viqr_and_phonotactics_fixes() {
    // 1. BUG-06: Prior-transform double-undo & expanded English double-tone stems
    let english_words = [
        "referred ",
        "referral ",
        "deferred ",
        "harass ",
        "harassment ",
        "giraffe ",
        "tariff ",
        "tariffs ",
        "morass ",
        "reseed ",
        "beseech ",
        "effect ",
        "effort ",
        "affect ",
        "afford ",
        "affair ",
        "suffer ",
        "suffix ",
        "sufficient ",
        "traffic ",
        "essay ",
        "essential ",
        "vessel ",
        "hassle ",
        "cassette ",
        "chassis ",
        "mirror ",
        "borrow ",
        "surround ",
        "surrender ",
        "irregular ",
        "irrelevant ",
        "quarrel ",
        "cherry ",
        "parrot ",
        "lorry ",
    ];
    for w in english_words {
        assert_eq!(telex_modern(w), w, "English word corrupted in Telex: {w:?}");
    }

    // 2. BUG-21: Tightened phonotactics (`ng`/`c`/`ch`/`nh`, open `â`, `gyms`, `ddr`, `wars`, `quick_end`)
    for w in [
        "things ", "rings ", "sings ", "kings ", "pings ", "pics ", "mics ", "tics ", "techs ",
        "lochs ", "moochs ", "SaaS ", "PaaS ", "BaaS ", "gyms ", "ddr ", "ddns ", "ddxyz ",
        "wars ", "wons ", "wongs ", "wom ",
    ] {
        assert_eq!(telex_modern(w), w, "Phonotactic false negative for {w:?}");
    }
    // Valid Vietnamese words with `c`/`ch`/`nh`/`ng` MUST keep working!
    assert_eq!(
        telex_modern("tichs tinhs tinhf keenh beechnh benhej cheches xengf xeng3 "),
        "tích tính tình kênh beechnh bệnh chếch xèng xeng3 "
    );
    let mut quick_end = Engine::new(EngineConfig {
        quick_end_consonants: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(
        quick_end.feed_str("big bak oak books looks "),
        "big bak oak books looks "
    );

    // 3. BUG-15: VNI unapplicable digits & non-adjacent `9` after `đ`
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(
        vni.feed_str("ngay28 mai18 bao17 tieu617 toan17 chao27 vie65t2 ho5c3 ca1c2 "),
        "ngày8 mái8 báo7 tiếu7 toán7 chào7 việt2 học3 các2 "
    );
    assert_eq!(vni.feed_str("d9e629 d9o659 d9u7o75c9 "), "đề9 độ9 được9 ");

    // 4. BUG-15: VIQR sentence punctuation on Nặng/Hỏi & `\` escape (empty buffer, C:\doc, Backspace)
    let mut viqr = Engine::new(EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(
        viqr.feed_str("To^i la` ngu+o+`i Vie^.t. Ho.c Vie^.t. Ba.n pha?i ho?i? "),
        "Tôi là người Việt. Học Việt. Bạn phải hỏi? "
    );
    assert_eq!(viqr.feed_str("\\. to^i "), ". tôi ");
    assert_eq!(viqr.feed_str("C:\\doc D:\\data "), "C:\\doc D:\\data ");
    assert_eq!(viqr.feed_str("ddi\\\u{0008} "), "đi ");
    assert_eq!(viqr.feed_str("a\n\\\u{0008}d "), "a\nd ");
    assert_eq!(viqr.feed_str("d\\da\u{0008} "), "dd ");

    // 5. BUG-22 & BUG-33: Standalone-`w` undo (`wuw`/`woww`), `thuowngr\b\b`, `dduow\b`, `wW`, `[w`, `coooo`
    assert_eq!(telex_modern("wuw cwuw woww giwoww "), "wuw cwuw wow giwow ");
    assert_eq!(
        telex_modern("thuowngr\u{0008}\u{0008} huowng\u{0008}\u{0008} "),
        "thuở huơ "
    );
    assert_eq!(telex_modern("dduow\u{0008}k "), "dduwk ");
    assert_eq!(telex_modern("wW [w ]w coooo "), "w [w ]w coooo ");

    // CustomKeymap unbound digits end locked word cleanly; `.` respects VIQR punctuation
    let mut custom = Engine::new(EngineConfig {
        input_method: InputMethod::Custom,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(custom.feed_str("hello2tieengs "), "hello2tiếng ");

    // Disabling `spellcheck_enabled` alone unlocks `fee` -> `fê` & `did` -> `đi`
    let mut no_spell = Engine::new(EngineConfig {
        spellcheck_enabled: false,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(no_spell.feed_str("fee did "), "fê đi ");

    // Spellcheck-on, Smart-English-off rolls back invalid 2-vowel TelexW
    let mut spell_only = Engine::new(EngineConfig {
        spellcheck_enabled: true,
        smart_english_restore: false,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(spell_only.feed_str("hoaiw huayw "), "hoaiw huayw ");
}

#[test]
fn test_v060_esc_restore_snippet_undo_url_protection_auto_cap_and_detect_charset() {
    use minkey_core::detect_charset;

    // 1. FEAT-02 & BUG-15: Intra-token protection (`shopee.vn`, `info@company.vn`, `my_ko`, `my_var_name`)
    let mut eng = Engine::default();
    assert_eq!(
        eng.feed_str("shopee.vn google.com.vn info@company.vn my_ko a/vn a.dc my_var_name "),
        "shopee.vn google.com.vn info@company.vn my_ko a/vn a.dc my_var_name "
    );
    // Closing delimiter snippet expansion `"(ko)"`
    assert_eq!(eng.feed_str("(ko) "), "(không) ");

    // 2. FEAT-01: Backspace right after snippet expansion reverts to original trigger
    assert_eq!(eng.feed_str("ko \u{0008} "), "ko ");

    // 3. BUG-15: Snippets with digits, `_`, `#`, `;` work directly through `Engine::feed_str`
    eng.snippets_mut().upsert(SnippetEntry {
        trigger: "#sig".to_string(),
        expansion: "Quốc Minh".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    eng.snippets_mut().upsert(SnippetEntry {
        trigger: "t2".to_string(),
        expansion: "Thứ Hai".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    eng.snippets_mut().upsert(SnippetEntry {
        trigger: "my_sig".to_string(),
        expansion: "MinKey Team".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(
        eng.feed_str("#sig t2 my_sig "),
        "Quốc Minh Thứ Hai MinKey Team "
    );

    // 4. FEAT-01: `Esc` (`restore_raw_word`) reverts valid-Vietnamese English collisions (`test`, `moon`, `rust`)
    let mut esc_eng = Engine::new(EngineConfig {
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(esc_eng.feed_str("test"), "tét");
    let res = esc_eng.restore_raw_word();
    assert!(res.restored_to_english);
    assert_eq!(res.word_surface, "test");
    assert_eq!(
        res.action,
        KeyAction::Replace {
            backspace_count: 2,
            insert_text: "est".to_string(),
            cursor_move_left: 0,
        }
    );
    // Calling `restore_raw_word` on already-literal or empty word passes Esc through!
    assert_eq!(esc_eng.restore_raw_word().action, KeyAction::PassThrough);

    // 5. FEAT-04: User custom English whitelist, Vietnamese whitelist, and `auto_capitalize`
    let mut custom_dict = Engine::new(EngineConfig {
        snippets_enabled: false,
        auto_capitalize: true,
        user_english_whitelist: vec!["rust".to_string(), "moon".to_string()],
        user_vietnamese_words: vec!["píc".to_string()],
        ..Default::default()
    });
    assert_eq!(
        custom_dict.feed_str("rust moon. tooi dungf minkey! ratas pics\nchao "),
        "rust moon. Tôi dùng minkey! Rất píc\nChao "
    );

    // 6. BUG-23: SentenceCase with decimals/versions/domains, TitleCase with `—`, UniKey `;` + spacing, date tokenizer
    assert_eq!(
        convert_text(
            "Số 3.5 là đẹp. MinKey v0.6.0 beta. Xem example.com nhé",
            Charset::Unicode,
            Charset::Unicode,
            false,
            TextCaseTransform::SentenceCase
        ),
        "Số 3.5 là đẹp. Minkey v0.6.0 beta. Xem example.com nhé"
    );
    assert_eq!(
        convert_text(
            "hà nội—sài gòn",
            Charset::Unicode,
            Charset::Unicode,
            false,
            TextCaseTransform::TitleCase
        ),
        "Hà Nội—Sài Gòn"
    );

    let mut store = minkey_core::SnippetStore::new();
    let imp = store.import_unikey_format(";DO NOT DELETE\n;sig:Kính gửi \n");
    assert_eq!(imp, 1);
    let ctx = SnippetContext {
        timestamp: chrono::Local
            .with_ymd_and_hms(2026, 12, 11, 21, 30, 5)
            .unwrap(),
        clipboard_text: String::new(),
    };
    assert_eq!(store.expand(";sig", &ctx).unwrap().text, "Kính gửi ");
    store.upsert(SnippetEntry {
        trigger: "sum".to_string(),
        expansion: "{{date:Summer YYYY}} {{date:Pass HH:mm:ss}} {{weekday}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(
        store.expand("sum", &ctx).unwrap().text,
        "Summer 2026 Pass 21:30:05 Thứ Sáu"
    );

    // Case-sensitive remove protection (`remove("VN")` must NOT delete `case_sensitive: true` `"vn"`)
    let mut cs_store = minkey_core::SnippetStore::with_defaults();
    assert!(!cs_store.remove("VN"));
    assert!(cs_store.expand("vn", &ctx).is_some());

    // 7. FEAT-03: Automatic source charset detection
    let sample = "Cộng hoà xã hội chủ nghĩa Việt Nam được đặt tại Hà Nội";
    for cs in [
        Charset::Unicode,
        Charset::UnicodeComposite,
        Charset::VniWindows,
        Charset::Tcvn3,
        Charset::Cp1258,
    ] {
        let encoded = convert_text(sample, Charset::Unicode, cs, false, TextCaseTransform::Keep);
        assert_eq!(
            detect_charset(&encoded),
            cs,
            "Failed to auto-detect charset {cs:?}"
        );
    }
}

#[test]
fn test_v073_detect_charset_latin1_nfc_and_non_vn_ranges() {
    use minkey_core::detect_charset;

    // BUG-C1: Standard Unicode NFC phrases using ONLY Latin-1 accented Vietnamese letters
    // must NEVER be misclassified as TCVN3, VNI-Windows, or CP1258!
    for phrase in [
        "Cô giáo",
        "Bánh mì",
        "Mùa hè",
        "Tôi yêu em quá",
        "Con cá",
        "Con chó",
        "Chú tôi",
        "Bán cá",
        "toán học",
        "Chào bạn",
        "",
        "Pure ASCII text 123",
        "über naïve café",
    ] {
        assert_eq!(
            detect_charset(phrase),
            Charset::Unicode,
            "Unicode phrase misclassified: {phrase:?}"
        );
    }

    // Genuine legacy encodings MUST still be detected accurately
    let tcvn_phrase = convert_text(
        "Cô giáo dạy Tiếng Việt rất hay",
        Charset::Unicode,
        Charset::Tcvn3,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(detect_charset(&tcvn_phrase), Charset::Tcvn3);

    let vni_phrase = convert_text(
        "Tôi yêu Tiếng Việt lắm",
        Charset::Unicode,
        Charset::VniWindows,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(detect_charset(&vni_phrase), Charset::VniWindows);

    let cp1258_phrase = convert_text(
        "Tiếng Việt Nam",
        Charset::Unicode,
        Charset::Cp1258,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(detect_charset(&cp1258_phrase), Charset::Cp1258);
}

#[test]
fn test_v073_triple_o_vni_viqr_snippets_user_vn_words_and_code_tokens() {
    // 1. BUG-C2: Telex triple-`o` escape (`tooo`, `rooom`, `booom`, `loook`) restores 2 `o`s,
    // while `xoong`/`boong` and 4-`o` `coooo` still work and `b-o-s-o-o` restores `bosoo`!
    assert_eq!(
        telex_modern("tooo rooom booom loook xooong booong coooo bosoo "),
        "too room boom look xoong boong coooo bosoo "
    );

    // 2. BUG-C3: Non-alpha snippet triggers work in VNI, VIQR, Custom, and accented triggers
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethod::Vni,
        snippets_enabled: true,
        ..Default::default()
    });
    vni.snippets_mut().upsert(SnippetEntry {
        trigger: "t2".to_string(),
        expansion: "Thứ Hai".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    vni.snippets_mut().upsert(SnippetEntry {
        trigger: "q1".to_string(),
        expansion: "Quận 1".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(vni.feed_str("t2 q1 "), "Thứ Hai Quận 1 ");

    let mut viqr_snip = Engine::new(EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: true,
        ..Default::default()
    });
    viqr_snip.snippets_mut().upsert(SnippetEntry {
        trigger: ".sig".to_string(),
        expansion: "Trân trọng".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    viqr_snip.snippets_mut().upsert(SnippetEntry {
        trigger: "?help".to_string(),
        expansion: "Hướng dẫn".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(viqr_snip.feed_str(".sig ?help "), "Trân trọng Hướng dẫn ");

    let mut accented_snip = Engine::default();
    accented_snip.snippets_mut().upsert(SnippetEntry {
        trigger: "á_1".to_string(),
        expansion: "Mục 1".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(accented_snip.feed_str("as_1 "), "Mục 1 ");

    // 3. BUG-C4: `user_vietnamese_words` exempts early-rejected words (`Đăk`, `gêm`, `fở`, `zời`, `cê`, `bíng`)
    let mut vn_wl = Engine::new(EngineConfig {
        snippets_enabled: false,
        user_vietnamese_words: vec![
            "Đăk".to_string(),
            "gêm".to_string(),
            "fở".to_string(),
            "zời".to_string(),
            "cê".to_string(),
            "bíng".to_string(),
        ],
        ..Default::default()
    });
    assert_eq!(
        vn_wl.feed_str("Ddawk geem fowr zowif cee bings "),
        "Đăk gêm fở zời cê bíng "
    );

    // 4. BUG-C5: `code_token_locked` survives Backspace & resets on operators/delimiters
    let mut code = Engine::new(EngineConfig {
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(code.feed_str("my_tieenk\u{0008} "), "my_tieen ");
    assert_eq!(
        code.feed_str("my_var=tooi foo_bar-vieetj (my_var),tooi "),
        "my_var=tôi foo_bar-việt (my_var),tôi "
    );

    // 5. BUG-C6: Valid Vietnamese words `quỵu`, `loẻng xoẻng`, `oéc`, `toéc`, delayed-d `đàn`/`đòn`
    assert_eq!(
        telex_modern("quyuj loengr xoengr oecs toecs dandf dondf "),
        "quỵu loẻng xoẻng oéc toéc đàn đòn "
    );

    // 6. BUG-C7: VIQR mid-word `\d` preserves prior diacritics; `\0` removes tone; Esc clears pending `\`
    let mut viqr = Engine::new(EngineConfig {
        input_method: InputMethod::Viqr,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(viqr.feed_str("ddi\\d ta'\\d "), "đid tád ");
    assert_eq!(
        viqr.feed_str("tie^'ng\\0 ba'\\0 Vie^.t\\0' "),
        "tiêng ba Viết "
    );
    assert_eq!(viqr.feed_str("ddi\\ "), "đi\\ ");

    // 7. BUG-C7: Long >64-char token stays untouched mid-word and resumes Vietnamese after Space
    let long_tok = format!("{}tieengs ", "bcdfghjk".repeat(9));
    assert_eq!(
        telex_modern(&format!("{long_tok}vieetj ")),
        format!("{long_tok}việt ")
    );
}

#[test]
fn test_v073_features_uo_switch_en_autocap_nfd_cursor_and_snippet_fixes() {
    // 1. `ươ` -> `uô` modifier switch (`c-u-o-w-o-n` -> `cuôn`)
    assert_eq!(telex_modern("cuowon "), "cuôn ");

    // 2. `auto_capitalize` in English mode + opening quotes/parentheses
    let mut en_cap = Engine::new(EngineConfig {
        vietnamese_enabled: false,
        auto_capitalize: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(
        en_cap.feed_str("hello. world! \"quoted\"? (paren)\nnext "),
        "hello. World! \"Quoted\"? (Paren)\nNext "
    );

    let mut vi_cap = Engine::new(EngineConfig {
        vietnamese_enabled: true,
        auto_capitalize: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(
        vi_cap.feed_str("xin chaof. \"tooi\"! (vieetj) "),
        "xin chào. \"Tôi\"! (Việt) "
    );

    // 3. `allow_foreign_consonants = true`
    let mut foreign = Engine::new(EngineConfig {
        allow_foreign_consonants: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(foreign.feed_str("fowr zowif "), "fở zời ");

    // 4. NFD (`Charset::UnicodeComposite`) with `{{cursor}}` snippet in `feed_str`
    let mut nfd_snip = Engine::new(EngineConfig {
        charset: Charset::UnicodeComposite,
        snippets_enabled: true,
        ..Default::default()
    });
    nfd_snip.snippets_mut().upsert(SnippetEntry {
        trigger: "mail".to_string(),
        expansion: "Kính gửi {{cursor}}, trân trọng!".to_string(),
        category: "Email".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    let expected_nfd = convert_text(
        "Kính gửi Anh Minh, trân trọng! ",
        Charset::Unicode,
        Charset::UnicodeComposite,
        false,
        TextCaseTransform::Keep,
    );
    assert_eq!(nfd_snip.feed_str("mail Anh Minh"), expected_nfd);

    // 5. Expanded English double-tone stems (`baffle`, `raffle`, `truss`, `sierra`, `garrison`)
    for w in [
        "baffle ",
        "raffle ",
        "daffodil ",
        "gaffe ",
        "truss ",
        "chaff ",
        "riff ",
        "sierra ",
        "garrison ",
        "guerrilla ",
    ] {
        assert_eq!(telex_modern(w), w, "Corrupted English word: {w:?}");
    }

    // 6. UniKey import skips comment lines containing `:` (`; Author: Minh`, `# Date: ...`)
    // and export ignores triggers with `:` / newlines
    let mut store = minkey_core::SnippetStore::new();
    let count = store.import_unikey_format(
        ";DO NOT DELETE\n; Author: Minh\n# Date: 2026-12-22\n#sig:MinKey\n;hi:Xin chào\n",
    );
    assert_eq!(count, 2);
    assert!(store.entries().iter().any(|e| e.trigger == "#sig"));
    assert!(store.entries().iter().any(|e| e.trigger == ";hi"));
    assert!(!store.entries().iter().any(|e| e.trigger.contains("Author")));

    // 7. Extended date format tokens (`yyyy`, `dd`, `M`, `D`, `H`) without corrupting English words
    let ctx = SnippetContext {
        timestamp: chrono::Local.with_ymd_and_hms(2026, 5, 3, 9, 4, 7).unwrap(),
        clipboard_text: String::new(),
    };
    store.upsert(SnippetEntry {
        trigger: "dt".to_string(),
        expansion: "{{date:dd/M/yyyy H:mm:ss}} {{date:May Day}}".to_string(),
        category: "Test".to_string(),
        enabled: true,
        case_sensitive: false,
    });
    assert_eq!(
        store.expand("dt", &ctx).unwrap().text,
        "03/5/2026 9:04:07 May Day"
    );

    // 8. `boundary_backup` restores sentence-cap & intra-token flags when deleting `.` or `_`
    let mut bkp = Engine::new(EngineConfig {
        auto_capitalize: true,
        snippets_enabled: false,
        ..Default::default()
    });
    assert_eq!(bkp.feed_str("hello.\u{0008} world "), "hello world ");

    // 9. `CustomKeymap::find_conflicts` detects invalid duplicate keys while permitting shared `w` and `^`
    use minkey_core::CustomKeymap;
    assert!(CustomKeymap::default().find_conflicts().is_empty());
    let shared_circ = CustomKeymap {
        circumflex_a: '^',
        circumflex_e: '^',
        circumflex_o: '^',
        ..CustomKeymap::default()
    };
    assert!(shared_circ.find_conflicts().is_empty());
    let conflicted = CustomKeymap {
        tone_sac: 'f',
        tone_huyen: 'f',
        ..CustomKeymap::default()
    };
    assert_eq!(conflicted.find_conflicts().len(), 1);
}
