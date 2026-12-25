use eframe::egui;

use crate::editor::document::{Document, ViewMode};

// Explicit `Toggle*` verbs keep status bar actions consistent with `MenuAction`.
#[expect(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBarAction {
    ToggleTheme,
    ToggleViewMode,
    ToggleMarkdownPreview,
    ToggleWhitespace,
}

pub fn show_status_bar(
    ctx: &egui::Context,
    doc: &Document,
    font_size: f32,
    status_message: Option<&str>,
    dark_mode: bool,
    show_whitespace: bool,
) -> Option<StatusBarAction> {
    let mut action = None;
    let total_lines = doc.line_count();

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
                let theme_icon = if dark_mode { "🌙 Dark" } else { "☀ Light" };
                if ui
                    .add(egui::Button::new(egui::RichText::new(theme_icon).small()).frame(false))
                    .on_hover_text("テーマ切替")
                    .clicked()
                {
                    action = Some(StatusBarAction::ToggleTheme);
                }

                ui.separator();
                ui.label(egui::RichText::new(format!("{:.0}px", font_size)).small());

                ui.separator();
                let (mode_label, mode_hint) = match doc.view_mode {
                    ViewMode::Table => ("📊 列表示", "テキスト表示へ切替 (Ctrl+Shift+E)"),
                    ViewMode::Text => ("📝 テキスト", "列表示（テーブル）へ切替 (Ctrl+Shift+E)"),
                    ViewMode::LargeFile => {
                        ("⚡ 高速閲覧", "通常テキスト編集モードへ切替 (Ctrl+Shift+E)")
                    }
                };
                if ui
                    .add(egui::Button::new(egui::RichText::new(mode_label).small()).frame(false))
                    .on_hover_text(mode_hint)
                    .clicked()
                {
                    action = Some(StatusBarAction::ToggleViewMode);
                }

                if doc.view_mode == ViewMode::Text {
                    ui.separator();
                    let ws_label = if show_whitespace {
                        egui::RichText::new("¶ 特殊文字 ON").small().strong()
                    } else {
                        egui::RichText::new("¶ 特殊文字").small()
                    };
                    if ui
                        .add(egui::Button::new(ws_label).frame(false))
                        .on_hover_text("特殊文字（空白・タブ・改行）の表示切替 (Ctrl+Shift+W)")
                        .clicked()
                    {
                        action = Some(StatusBarAction::ToggleWhitespace);
                    }
                }

                if doc.view_mode == ViewMode::Text
                    && (doc.language == "md" || doc.markdown_preview)
                {
                    ui.separator();
                    let preview_label = if doc.markdown_preview {
                        egui::RichText::new("👁 プレビュー ON").small().strong()
                    } else {
                        egui::RichText::new("👁 プレビュー").small()
                    };
                    if ui
                        .add(egui::Button::new(preview_label).frame(false))
                        .on_hover_text("Markdown プレビューを切替 (Ctrl+Shift+M)")
                        .clicked()
                    {
                        action = Some(StatusBarAction::ToggleMarkdownPreview);
                    }
                }

                ui.separator();
                ui.label(egui::RichText::new("UTF-8").small());

                ui.separator();
                let lang_text = if doc.view_mode == ViewMode::Table {
                    doc.table_delimiter.label()
                } else {
                    doc.language_label()
                };
                ui.label(egui::RichText::new(lang_text).small());

                ui.separator();
                match doc.view_mode {
                    ViewMode::Table => {
                        if let Some((rows, cols)) = doc.table_dimensions() {
                            ui.label(
                                egui::RichText::new(format!("{} 行 × {} 列", rows, cols)).small(),
                            );
                        } else {
                            let total_chars = doc.char_count();
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} 行 / {} 文字",
                                    total_lines, total_chars
                                ))
                                .small(),
                            );
                        }
                        if let Some((matched, total)) = doc.table_filtered_body_count() {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("フィルタ: {} / {} 行", matched, total))
                                    .small()
                                    .strong(),
                            );
                        }
                        if let Some((r, c)) = doc.active_cell {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("セル ({}, {})", r + 1, c + 1)).small(),
                            );
                        }
                        if !doc.selected_columns.is_empty() {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "選択列: {} 列",
                                    doc.selected_columns.len()
                                ))
                                .small()
                                .strong(),
                            );
                        }
                    }
                    ViewMode::Text => {
                        let (line, col) = doc.cursor_line_col();
                        let total_chars = doc.char_count();
                        ui.label(
                            egui::RichText::new(format!(
                                "{} 行 / {} 文字",
                                total_lines, total_chars
                            ))
                            .small(),
                        );
                        ui.separator();
                        ui.label(egui::RichText::new(format!("行 {}, 列 {}", line, col)).small());
                        if let Some(rect) = doc.rect_selection {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "矩形: {} 行 × {} 列",
                                    rect.line_count(),
                                    rect.col_width()
                                ))
                                .small()
                                .strong(),
                            );
                        }
                    }
                    ViewMode::LargeFile => {
                        let size_mb = doc.content.len() as f64 / (1024.0 * 1024.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} 行 / {:.2} MB",
                                total_lines, size_mb
                            ))
                            .small(),
                        );
                        if let Some(line_idx) = doc.selected_log_line {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("選択行 {}", line_idx + 1)).small(),
                            );
                        }
                    }
                }
            });
        });
    });

    action
}
