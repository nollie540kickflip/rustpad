use std::fmt::Write as _;

use eframe::egui;
use eframe::egui::text::{CCursor, CCursorRange};

use crate::editor::document::Document;
use crate::editor::highlight::{build_layout_job, HighlightOptions};
use crate::editor::search::SearchState;

/// メインのエディタ領域（行番号ガター + シンタックスハイライト付き TextEdit）を描画する。
/// テキストが変更された場合は true を返す。
pub fn show_editor_view(
    ui: &mut egui::Ui,
    doc: &mut Document,
    search: &mut SearchState,
    font_size: f32,
    dark_mode: bool,
) -> bool {
    let mut text_changed = false;

    let language = doc.language.clone();
    let search_matches = if search.is_open && !search.query.is_empty() {
        search.matches.clone()
    } else {
        Vec::new()
    };
    let current_match = search.current;

    let line_count = doc.line_count();
    let digits = line_count.to_string().len().max(3);
    let mut gutter_text = String::with_capacity(line_count * (digits + 1));
    for line_no in 1..=line_count {
        if line_no > 1 {
            gutter_text.push('\n');
        }
        let _ = write!(&mut gutter_text, "{:>width$}", line_no, width = digits);
    }

    let gutter_bg = if dark_mode {
        egui::Color32::from_rgb(30, 32, 38)
    } else {
        egui::Color32::from_rgb(240, 242, 246)
    };
    let gutter_fg = if dark_mode {
        egui::Color32::from_rgb(130, 140, 155)
    } else {
        egui::Color32::from_rgb(120, 128, 140)
    };

    let editor_id = egui::Id::new(("rustpad_editor", doc.id));

    let mut layouter = |ui: &egui::Ui, string: &str, _wrap_width: f32| {
        let opts = HighlightOptions {
            language: &language,
            font_size,
            dark_mode,
            search_matches: &search_matches,
            current_match,
        };
        let job = build_layout_job(ui.ctx(), ui.style(), string, &opts);
        ui.fonts(|f| f.layout_job(job))
    };

    egui::ScrollArea::both()
        .id_salt(("editor_scroll", doc.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // 左側: 行番号ガター
                egui::Frame::NONE
                    .fill(gutter_bg)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&gutter_text)
                                    .font(egui::FontId::monospace(font_size))
                                    .color(gutter_fg),
                            )
                            .selectable(false),
                        );
                    });

                ui.separator();

                // 右側: コードエディタ本体
                let available_height = ui.available_height().max(400.0);
                let output = egui::TextEdit::multiline(&mut doc.content)
                    .id(editor_id)
                    .font(egui::FontId::monospace(font_size))
                    .code_editor()
                    .frame(false)
                    .margin(egui::Margin::symmetric(8, 4))
                    .lock_focus(true)
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(ui.available_width().max(400.0), available_height))
                    .layouter(&mut layouter)
                    .show(ui);

                if output.response.changed() {
                    text_changed = true;
                }

                // 検索一致箇所へのジャンプ
                if search.jump_to_match_requested {
                    if let Some(m) = search.current_match() {
                        let range = CCursorRange::two(
                            CCursor::new(m.char_start),
                            CCursor::new(m.char_end),
                        );
                        let mut state = output.state;
                        state.cursor.set_char_range(Some(range));
                        state.store(ui.ctx(), output.response.id);
                        doc.cursor_char_index = m.char_start;
                    }
                    search.jump_to_match_requested = false;
                } else if let Some(cursor_range) = output.cursor_range {
                    doc.cursor_char_index = cursor_range.primary.ccursor.index;
                }
            });
        });

    text_changed
}
