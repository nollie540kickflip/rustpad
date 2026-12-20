use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::editor::document::{Document, ViewMode};
use crate::editor::search::SearchState;
use crate::editor::table::{logical_row_for_byte_offset, Delimiter};

/// Renders the editable CSV/TSV table view. Returns `true` if `doc.content` was modified.
pub fn show_table_view(
    ui: &mut egui::Ui,
    doc: &mut Document,
    search: &mut SearchState,
    font_size: f32,
    dark_mode: bool,
) -> bool {
    let mut changed = false;
    let mut add_row_clicked = false;
    let mut add_col_clicked = false;

    let toolbar_bg = if dark_mode {
        egui::Color32::from_rgb(36, 39, 46)
    } else {
        egui::Color32::from_rgb(240, 242, 246)
    };

    egui::Frame::new()
        .fill(toolbar_bg)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📝 テキスト表示へ").clicked() {
                    doc.set_view_mode(ViewMode::Text);
                }

                ui.separator();
                ui.label("区切り:");
                if ui
                    .selectable_label(doc.table_delimiter == Delimiter::Comma, Delimiter::Comma.label())
                    .clicked()
                {
                    doc.set_table_delimiter(Delimiter::Comma);
                }
                if ui
                    .selectable_label(doc.table_delimiter == Delimiter::Tab, Delimiter::Tab.label())
                    .clicked()
                {
                    doc.set_table_delimiter(Delimiter::Tab);
                }

                ui.separator();
                ui.checkbox(&mut doc.table_has_header, "1行目をヘッダー");

                ui.separator();
                if ui.button("+ 行追加").clicked() {
                    add_row_clicked = true;
                }
                if ui.button("+ 列追加").clicked() {
                    add_col_clicked = true;
                }
            });
        });

    ui.separator();

    // If the user just clicked "テキスト表示へ", skip rendering the table this frame.
    if doc.view_mode != ViewMode::Table {
        return false;
    }

    let search_active = search.is_open && !search.query.is_empty();
    let mut scroll_to_logical_row: Option<usize> = None;
    if search.jump_to_match_requested && search_active {
        if let Some(m) = search.current_match() {
            scroll_to_logical_row = Some(logical_row_for_byte_offset(
                &doc.content,
                m.byte_start,
                doc.table_delimiter,
            ));
        }
        search.jump_to_match_requested = false;
    }

    if add_row_clicked {
        doc.ensure_table_cache().add_row();
        doc.sync_content_from_table();
        changed = true;
    }
    if add_col_clicked {
        doc.ensure_table_cache().add_column();
        doc.sync_content_from_table();
        changed = true;
    }

    let doc_id = doc.id;
    let delimiter = doc.table_delimiter;
    let has_header_setting = doc.table_has_header;

    // Ensure cache is populated before reading table structure.
    let (row_count, col_count) = {
        let table = doc.ensure_table_cache();
        (table.rows.len(), table.column_count)
    };

    if row_count == 0 {
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label("データが空です。");
                ui.add_space(8.0);
                if ui.button("+ 最初の行を追加").clicked() {
                    doc.ensure_table_cache().add_row();
                    doc.sync_content_from_table();
                    changed = true;
                }
            });
        });
        return changed;
    }

    let has_header = has_header_setting && row_count > 0;
    let display_cols = col_count.max(1);
    let body_row_offset = usize::from(has_header);
    let body_row_count = row_count.saturating_sub(body_row_offset);

    let row_height = (font_size + 12.0).max(26.0);
    let header_height = (font_size + 14.0).max(28.0);

    let scroll_to_body_row = scroll_to_logical_row.and_then(|logical_row| {
        if has_header {
            logical_row.checked_sub(1)
        } else {
            Some(logical_row)
        }
    });

    let match_bg = if dark_mode {
        egui::Color32::from_rgb(110, 88, 25)
    } else {
        egui::Color32::from_rgb(255, 238, 150)
    };
    let line_num_color = if dark_mode {
        egui::Color32::from_rgb(130, 136, 148)
    } else {
        egui::Color32::from_rgb(120, 126, 138)
    };

    let mut pending_cell_edit: Option<(usize, usize, String)> = None;
    let mut pending_delete_row: Option<usize> = None;
    let mut new_active_cell: Option<(usize, usize)> = None;

    let table_ref = doc.ensure_table_cache();

    egui::ScrollArea::horizontal()
        .id_salt(("table_hscroll", doc_id, delimiter))
        .show(ui, |ui| {
            let mut builder = TableBuilder::new(ui)
                .id_salt(("table_grid", doc_id, delimiter, has_header))
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .vscroll(true)
                .column(Column::exact(48.0));

            for _ in 0..display_cols {
                builder = builder.column(Column::initial(150.0).at_least(60.0).resizable(true));
            }

            if let Some(target_body_row) = scroll_to_body_row {
                builder = builder.scroll_to_row(target_body_row, Some(egui::Align::Center));
            }

            builder
                .header(header_height, |mut header| {
                    header.col(|ui| {
                        let label = if has_header { "1" } else { "#" };
                        let resp = ui.label(
                            egui::RichText::new(label)
                                .monospace()
                                .strong()
                                .color(line_num_color),
                        );
                        if has_header {
                            resp.context_menu(|ui| {
                                if ui.button("この行を削除").clicked() {
                                    pending_delete_row = Some(0);
                                    ui.close_menu();
                                }
                            });
                        }
                    });

                    for col_idx in 0..display_cols {
                        header.col(|ui| {
                            if has_header {
                                let mut buf = table_ref.cell(0, col_idx).to_owned();
                                let is_match = search_active
                                    && table_ref.cell_matches(
                                        0,
                                        col_idx,
                                        &search.query,
                                        search.case_sensitive,
                                    );
                                let resp = render_cell_editor(
                                    ui,
                                    &mut buf,
                                    doc_id,
                                    0,
                                    col_idx,
                                    font_size,
                                    is_match.then_some(match_bg),
                                    true,
                                );
                                if resp.gained_focus() || resp.has_focus() {
                                    new_active_cell = Some((0, col_idx));
                                }
                                if resp.changed() {
                                    pending_cell_edit = Some((0, col_idx, buf));
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new(format!("Col {}", col_idx + 1))
                                        .monospace()
                                        .strong()
                                        .size(font_size * 0.92),
                                );
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_height, body_row_count, |mut row| {
                        let actual_row = row.index() + body_row_offset;

                        row.col(|ui| {
                            let resp = ui.label(
                                egui::RichText::new(format!("{}", actual_row + 1))
                                    .monospace()
                                    .color(line_num_color),
                            );
                            resp.context_menu(|ui| {
                                if ui.button("この行を削除").clicked() {
                                    pending_delete_row = Some(actual_row);
                                    ui.close_menu();
                                }
                            });
                        });

                        for col_idx in 0..display_cols {
                            row.col(|ui| {
                                let mut buf = table_ref.cell(actual_row, col_idx).to_owned();
                                let is_match = search_active
                                    && table_ref.cell_matches(
                                        actual_row,
                                        col_idx,
                                        &search.query,
                                        search.case_sensitive,
                                    );
                                let resp = render_cell_editor(
                                    ui,
                                    &mut buf,
                                    doc_id,
                                    actual_row,
                                    col_idx,
                                    font_size,
                                    is_match.then_some(match_bg),
                                    false,
                                );
                                if resp.gained_focus() || resp.has_focus() {
                                    new_active_cell = Some((actual_row, col_idx));
                                }
                                if resp.changed() {
                                    pending_cell_edit = Some((actual_row, col_idx, buf));
                                }
                            });
                        }
                    });
                });
        });

    if let Some(cell) = new_active_cell {
        doc.active_cell = Some(cell);
    }

    if let Some((r, c, new_val)) = pending_cell_edit {
        if doc.ensure_table_cache().set_cell(r, c, new_val) {
            doc.sync_content_from_table();
            changed = true;
        }
    }

    if let Some(del_row) = pending_delete_row {
        if doc.ensure_table_cache().delete_row(del_row) {
            doc.sync_content_from_table();
            doc.active_cell = None;
            changed = true;
        }
    }

    changed
}

// Cell editor needs coordinates, font/theme styling, and header flag for unique egui IDs.
#[expect(clippy::too_many_arguments)]
fn render_cell_editor(
    ui: &mut egui::Ui,
    buf: &mut String,
    doc_id: u64,
    row_idx: usize,
    col_idx: usize,
    font_size: f32,
    bg_override: Option<egui::Color32>,
    is_header: bool,
) -> egui::Response {
    let font = if is_header {
        egui::FontId::proportional(font_size)
    } else {
        egui::FontId::monospace(font_size)
    };
    let id = egui::Id::new(("table_cell", doc_id, row_idx, col_idx));

    let mut edit = if buf.contains('\n') {
        egui::TextEdit::multiline(buf).desired_rows(1)
    } else {
        egui::TextEdit::singleline(buf)
    }
    .id(id)
    .font(font)
    .frame(false)
    .desired_width(f32::INFINITY);

    if let Some(bg) = bg_override {
        edit = edit.background_color(bg);
    }

    ui.add(edit)
}
