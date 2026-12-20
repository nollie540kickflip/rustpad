use eframe::egui;

use crate::editor::document::Document;

pub fn show_status_bar(
    ctx: &egui::Context,
    doc: &Document,
    font_size: f32,
    status_message: Option<&str>,
    dark_mode: &mut bool,
) {
    let (line, col) = doc.cursor_line_col();
    let total_lines = doc.line_count();
    let total_chars = doc.char_count();

    egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
        ui.horizontal(|ui| {
            let path_label = doc
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "無題".to_owned());
            ui.label(egui::RichText::new(path_label).small());

            if let Some(msg) = status_message {
                ui.separator();
                ui.label(egui::RichText::new(msg).small().strong());
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let theme_icon = if *dark_mode { "🌙 Dark" } else { "☀ Light" };
                if ui
                    .add(egui::Button::new(egui::RichText::new(theme_icon).small()).frame(false))
                    .on_hover_text("テーマ切替")
                    .clicked()
                {
                    *dark_mode = !*dark_mode;
                }

                ui.separator();
                ui.label(egui::RichText::new(format!("{:.0}px", font_size)).small());

                ui.separator();
                ui.label(egui::RichText::new("UTF-8").small());

                ui.separator();
                ui.label(egui::RichText::new(doc.language_label()).small());

                ui.separator();
                ui.label(
                    egui::RichText::new(format!("{} 行 / {} 文字", total_lines, total_chars))
                        .small(),
                );

                ui.separator();
                ui.label(egui::RichText::new(format!("行 {}, 列 {}", line, col)).small());
            });
        });
    });
}
