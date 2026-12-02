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
    assert_eq!(
        telex_modern("DDaf Nawxng Vieetj Nam "),
        "Đà Nẵng Việt Nam "
    );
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
    let sample = "Trăm năm trong cõi người ta, chữ tài chữ mệnh khéo là ghét nhau. Đỗ Mười ự ợ ẵ ẫ ỷ ỵ!";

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
    assert_eq!(engine.feed_str("ko Ko KO vn "), "không Không KHÔNG Việt Nam ");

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
    assert_eq!(
        engine.feed_str("tphcm "),
        "Thành phố Hồ Chí Minh "
    );
}
