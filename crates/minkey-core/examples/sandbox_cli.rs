use std::io::{self, Write};

use minkey_core::{Engine, EngineConfig, InputMethod, ToneStyle};

fn main() {
    println!("==============================================================");
    println!("  MinKey Core Engine — Interactive Sandbox CLI (Phase 1)");
    println!("==============================================================");
    println!("⚠️  LƯU Ý QUAN TRỌNG KHI TEST TELEX TRONG TERMINAL:");
    println!("  Nếu máy bạn đang bật sẵn bộ gõ khác (UniKey / EVKey / Windows IME)");
    println!("  ở chế độ Telex, bộ gõ đó sẽ chặn phím (ee, ow, s, f, j...) trước khi");
    println!("  Terminal kịp gửi phím thô vào MinKey (trong khi phím số 1..9 của VNI");
    println!("  không bị bộ gõ Telex cũ chặn nên VNI vẫn chạy bình thường!).");
    println!("  👉 Hãy tạm chuyển UniKey/EVKey hoặc bàn phím Windows sang [E / ENG]");
    println!("     khi gõ thử Telex tại đây nhé!\n");
    println!("Lệnh nhanh:");
    println!("  /telex | /vni | /viqr   : Đổi kiểu gõ");
    println!("  /modern | /trad         : Đổi quy tắc đặt dấu (hoà vs hòa)");
    println!("  /en | /vi               : Chuyển chế độ Anh / Việt");
    println!("  /quit                   : Thoát");
    println!("--------------------------------------------------------------\n");

    let mut engine = Engine::new(EngineConfig::default());
    let stdin = io::stdin();

    loop {
        let mode = if engine.config().vietnamese_enabled {
            "VI"
        } else {
            "EN"
        };
        print!(
            "[{} | {:?} | {:?}] > ",
            mode,
            engine.config().input_method,
            engine.config().tone_style
        );
        let _ = io::stdout().flush();

        let mut line = String::new();
        if stdin.read_line(&mut line).is_err() || line.is_empty() {
            break;
        }
        let raw_line = line.trim_end_matches(&['\r', '\n'][..]);
        let cmd = raw_line.trim().to_ascii_lowercase();

        match cmd.as_str() {
            "/quit" | "/exit" => break,
            "/telex" => {
                let mut c = engine.config().clone();
                c.input_method = InputMethod::Telex;
                engine.set_config(c);
                println!("-> Đã chuyển sang kiểu gõ Telex.\n");
                continue;
            }
            "/vni" => {
                let mut c = engine.config().clone();
                c.input_method = InputMethod::Vni;
                engine.set_config(c);
                println!("-> Đã chuyển sang kiểu gõ VNI.\n");
                continue;
            }
            "/viqr" => {
                let mut c = engine.config().clone();
                c.input_method = InputMethod::Viqr;
                engine.set_config(c);
                println!("-> Đã chuyển sang kiểu gõ VIQR.\n");
                continue;
            }
            "/modern" => {
                let mut c = engine.config().clone();
                c.tone_style = ToneStyle::Modern;
                engine.set_config(c);
                println!("-> Đã chọn quy tắc bỏ dấu Chuẩn mới (hoà, thuỷ).\n");
                continue;
            }
            "/trad" => {
                let mut c = engine.config().clone();
                c.tone_style = ToneStyle::Traditional;
                engine.set_config(c);
                println!("-> Đã chọn quy tắc bỏ dấu Chuẩn cũ (hòa, thủy).\n");
                continue;
            }
            "/vi" => {
                engine.set_vietnamese_enabled(true);
                println!("-> Đã BẬT chế độ Tiếng Việt.\n");
                continue;
            }
            "/en" => {
                engine.set_vietnamese_enabled(false);
                println!("-> Đã chuyển sang chế độ Tiếng Anh.\n");
                continue;
            }
            _ => {}
        }

        let had_non_ascii = !raw_line.is_ascii();

        engine.reset();
        let mut input_with_space = String::from(raw_line);
        input_with_space.push(' ');
        let mut rendered = engine.feed_str(&input_with_space);
        if rendered.ends_with(' ') && !raw_line.ends_with(' ') {
            rendered.pop();
        }

        println!("  Phím nhận vào : {raw_line:?}");
        println!("  Kết quả MinKey: {rendered}");
        if had_non_ascii && engine.config().input_method == InputMethod::Telex {
            println!(
                "  💡 Lưu ý: Chuỗi nhận vào đã có sẵn ký tự Unicode có dấu (do bộ gõ khác trên Windows xử lý trước)."
            );
            println!(
                "     Hãy tắt tạm bộ gõ hiện tại sang [E / ENG] để kiểm tra chuẩn xác bộ xử lý Telex của MinKey!"
            );
        }
        println!();
    }
}
