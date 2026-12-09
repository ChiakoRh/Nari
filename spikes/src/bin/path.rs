// SPDX-License-Identifier: GPL-3.0-or-later

//! Which font files actually load? The body font decides how a Windows path
//! and a Japanese title look.

use ryuko::{BoxOpts, Context, FontRole};

fn main() {
    let mut ctx = Context::headless(680, 360);
    let paths = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\YuGothR.ttc",
        r"C:\Windows\Fonts\YuGothB.ttc",
        r"C:\Windows\Fonts\msgothic.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        "resources/fonts/ShipporiMincho-Medium.ttf",
    ];
    let mut loaded: Vec<(String, bool)> = Vec::new();
    for _ in 0..3 {
        ctx.frame(1.0 / 60.0, |ui| {
            if loaded.is_empty() {
                for path in paths {
                    let font = ui.load_font_file(path);
                    loaded.push((path.to_string(), !font.is_none()));
                }
                let segoe = ui.load_font_file(r"C:\Windows\Fonts\segoeui.ttf");
                let yugoth = ui.load_font_file(r"C:\Windows\Fonts\YuGothR.ttc");
                ui.add_font_fallback(segoe, yugoth);
                ui.set_font_role(FontRole::Body, segoe);
                ui.set_font_role(FontRole::Medium, segoe);
            }
            ui.column(BoxOpts::new().pad(14.0).gap(6.0), |ui| {
                ui.heading("Font probe", 3);
                for (path, ok) in &loaded {
                    ui.text(&format!("{ok}  {path}"));
                }
                ui.text(r"C:\Users\CHR\Desktop\CHR Miozici\jpop");
                ui.text("オリジナル Nari 夜のピエロ");
            });
        });
    }
    let path = std::env::temp_dir().join("oc/fonts.png");
    println!("wrote {}", ctx.write_png(&path.to_string_lossy()));
}
