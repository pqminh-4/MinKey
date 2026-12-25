use std::io::{self, Write};

use minkey_core::{Charset, Engine, EngineConfig, InputMethod, ToneStyle};

fn main() {
    println!("==============================================================");
    println!("  MinKey Core Engine — Interactive Sandbox CLI");
    println!("==============================================================");
    println!("Luu y khi test Telex trong Terminal: tam tat bo go khac ve [ENG].\n");
    println!("Lenh nhanh:");
    println!("  /telex | /simple | /vni | /viqr | /custom  : Doi kieu go");
    println!("  /utf8 | /nfd | /vniwin | /tcvn3 | /cp1258  : Doi bang ma dau ra");
    println!("  /modern | /trad                            : Doi quy tac bo dau (hoà vs hòa)");
    println!("  /snippets                                  : Bat/tat go tat (snippets)");
    println!("  /esc                                       : Khoi phuc tu goc (nhu phim Esc)");
    println!("  /en | /vi                                  : Chuyen che do Anh / Viet");
    println!("  /quit                                      : Thoat");
    println!("--------------------------------------------------------------\n");

    let mut engine = Engine::new(EngineConfig::default());
    let stdin = io::stdin();

    loop {
        let mode = if engine.config().vietnamese_enabled {
            "VI"
        } else {
            "EN"
        };
        let snip = if engine.config().snippets_enabled {
            "SNIP:ON"
        } else {
            "SNIP:OFF"
        };
        print!(
            "[{} | {:?} | {:?} | {:?} | {}] > ",
            mode,
            engine.config().input_method,
            engine.config().charset,
            engine.config().tone_style,
            snip,
        );
        let _ = io::stdout().flush();

        let mut line = String::new();
        if stdin.read_line(&mut line).is_err() || line.is_empty() {
            break;
        }
        let raw_line = line.trim_end_matches(&['\r', '\n'][..]);
        let cmd = raw_line.trim().to_ascii_lowercase();

        let mut handled_cmd = true;
        match cmd.as_str() {
            "/quit" | "/exit" => break,
            "/telex" => set_method(&mut engine, InputMethod::Telex),
            "/simple" | "/simpletelex" => set_method(&mut engine, InputMethod::SimpleTelex),
            "/vni" => set_method(&mut engine, InputMethod::Vni),
            "/viqr" => set_method(&mut engine, InputMethod::Viqr),
            "/custom" => set_method(&mut engine, InputMethod::Custom),
            "/utf8" | "/unicode" => set_charset(&mut engine, Charset::Unicode),
            "/nfd" => set_charset(&mut engine, Charset::UnicodeComposite),
            "/vniwin" => set_charset(&mut engine, Charset::VniWindows),
            "/tcvn3" => set_charset(&mut engine, Charset::Tcvn3),
            "/cp1258" => set_charset(&mut engine, Charset::Cp1258),
            "/modern" => {
                let mut c = engine.config().clone();
                c.tone_style = ToneStyle::Modern;
                engine.set_config(c);
                println!("-> ToneStyle::Modern (hoà, thuỷ)\n");
            }
            "/trad" => {
                let mut c = engine.config().clone();
                c.tone_style = ToneStyle::Traditional;
                engine.set_config(c);
                println!("-> ToneStyle::Traditional (hòa, thủy)\n");
            }
            "/snippets" => {
                let mut c = engine.config().clone();
                c.snippets_enabled = !c.snippets_enabled;
                let enabled = c.snippets_enabled;
                engine.set_config(c);
                println!("-> Snippets: {}\n", if enabled { "ON" } else { "OFF" });
            }
            "/esc" => {
                let res = engine.restore_raw_word();
                println!(
                    "-> Esc restore: {:?} (surface={:?})\n",
                    res.action, res.word_surface
                );
            }
            "/vi" => {
                engine.set_vietnamese_enabled(true);
                println!("-> Mode: VI\n");
            }
            "/en" => {
                engine.set_vietnamese_enabled(false);
                println!("-> Mode: EN\n");
            }
            _ => handled_cmd = false,
        }
        if handled_cmd {
            continue;
        }

        engine.reset();
        let mut input_with_space = String::from(raw_line);
        input_with_space.push(' ');
        let mut rendered = engine.feed_str(&input_with_space);
        if rendered.ends_with(' ') && !raw_line.ends_with(' ') {
            rendered.pop();
        }

        println!("  Input : {raw_line:?}");
        println!("  Output: {rendered}\n");
    }
}

fn set_method(engine: &mut Engine, method: InputMethod) {
    let mut c = engine.config().clone();
    c.input_method = method;
    engine.set_config(c);
    println!("-> InputMethod::{method:?}\n");
}

fn set_charset(engine: &mut Engine, charset: Charset) {
    let mut c = engine.config().clone();
    c.charset = charset;
    engine.set_config(c);
    println!("-> Charset::{charset:?}\n");
}
