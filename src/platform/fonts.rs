use std::fs;
use std::path::Path;
use std::sync::Arc;

use eframe::egui;

const JAPANESE_FONT_KEY: &str = "japanese_fallback";

const FONT_CANDIDATES: &[&str] = &[
    // Windows ネイティブ
    r"C:\Windows\Fonts\BIZ-UDGothicR.ttc",
    r"C:\Windows\Fonts\YuGothM.ttc",
    r"C:\Windows\Fonts\meiryo.ttc",
    r"C:\Windows\Fonts\msgothic.ttc",
    // Linux ネイティブ
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
    "/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf",
    // WSL から参照可能な Windows フォント
    "/mnt/c/Windows/Fonts/BIZ-UDGothicR.ttc",
    "/mnt/c/Windows/Fonts/YuGothM.ttc",
    "/mnt/c/Windows/Fonts/meiryo.ttc",
    "/mnt/c/Windows/Fonts/msgothic.ttc",
];

/// 環境に応じた日本語フォントを検出し、Proportional / Monospace のフォールバックへ登録する
pub fn configure_japanese_fonts(ctx: &egui::Context) -> Option<&'static str> {
    let mut fonts = egui::FontDefinitions::default();

    for &path in FONT_CANDIDATES {
        if !Path::new(path).exists() {
            continue;
        }
        if let Ok(bytes) = fs::read(path) {
            fonts.font_data.insert(
                JAPANESE_FONT_KEY.to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );

            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push(JAPANESE_FONT_KEY.to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push(JAPANESE_FONT_KEY.to_owned());
            }

            ctx.set_fonts(fonts);
            return Some(path);
        }
    }

    None
}
