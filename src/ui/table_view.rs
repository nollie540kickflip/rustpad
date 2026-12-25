use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::editor::document::{Document, ViewMode};
use crate::editor::search::SearchState;
use crate::editor::table::{
    column_letter, logical_row_for_byte_offset, ColumnFilter, ColumnFilterMode, Delimiter,
};
use crate::ui::theme::EditorTheme;

/// Result of rendering the table view for a single frame.
pub struct TableViewOutcome {
    pub changed: bool,
    pub status_message: Option<String>,
    pub export_request: Option<(Delimiter, Delimiter)>,
}

enum ColumnAction {
    Copy(Vec<usize>),
    Cut(Vec<usize>),
    Delete(Vec<usize>),
    PasteAt { insert_at: usize, text: String },
}

/// Renders the editable CSV/TSV table view with multi-column selection,
/// cut/copy/delete, and column paste support.
pub fn show_table_view(
    ui: &mut egui::Ui,
    doc: &mut Document,
    search: &mut SearchState,
    column_clipboard: &mut Option<String>,
    font_size: f32,
    dark_mode: bool,
) -> TableViewOutcome {
    let mut changed = false;
    let mut status_message: Option<String> = None;
    let mut pending_col_action = handle_column_keyboard_events(ui.ctx(), doc);
    let theme = EditorTheme::from_dark_mode(dark_mode);

    let toolbar = render_table_toolbar(ui, doc, column_clipboard, theme.toolbar_bg);
    if toolbar.changed {
        changed = true;
    }
    if toolbar.status_message.is_some() {
        status_message = toolbar.status_message;
    }
    let export_request = toolbar.export_request;
    let add_row_clicked = toolbar.add_row_clicked;
    let add_col_clicked = toolbar.add_col_clicked;
    if toolbar.col_action.is_some() {
        pending_col_action = toolbar.col_action;
    }

    ui.separator();

    // If the user just clicked "テキスト表示へ", skip rendering the table this frame.
    if doc.view_mode != ViewMode::Table {
        return TableViewOutcome {
            changed,
            status_message,
            export_request,
        };
    }

    let search_active = search.is_open && !search.query.is_empty();
    let mut scroll_to_logical_row: Option<usize> = None;
    if search.jump_to_match_requested && search_active {
        if let Some(m) = search.current_match() {
            scroll_to_logical_row = Some(logical_row_for_byte_offset(
                &doc.content,
                m.byte_start,
                doc.table.delimiter,
            ));
        }
        search.jump_to_match_requested = false;
    }

    if add_row_clicked {
        doc.ensure_table_cache().add_row();
        doc.sync_content_from_table();
        changed = true;
        if doc.table.filter.has_active_filters() {
            status_message = Some(
                "末尾に空行を追加しました（フィルタ条件により非表示の場合があります）".to_owned(),
            );
        }
    }
    if add_col_clicked {
        doc.ensure_table_cache().add_column();
        doc.sync_content_from_table();
        changed = true;
    }

    if let Some(action) = pending_col_action.take() {
        let (did_change, msg) = apply_column_action(ui.ctx(), doc, column_clipboard, action);
        if did_change {
            changed = true;
        }
        if msg.is_some() {
            status_message = msg;
        }
    }

    let doc_id = doc.id;
    let delimiter = doc.table.delimiter;
    let has_header_setting = doc.table.has_header;

    // Ensure cache is populated before reading table structure.
    let (row_count, col_count) = {
        let table = doc.ensure_table_cache();
        (table.rows.len(), table.column_count)
    };
    doc.clamp_column_selection(col_count);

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
        return TableViewOutcome {
            changed,
            status_message,
            export_request,
        };
    }

    let has_header = has_header_setting && row_count > 0;
    let display_cols = col_count.max(1);
    let body_row_offset = usize::from(has_header);
    let body_row_count = row_count.saturating_sub(body_row_offset);

    doc.table.filter.ensure_len(display_cols);
    let show_filter_row = doc.table.filter.visible;
    let filter_row_height = if show_filter_row { 26.0 } else { 0.0 };

    let row_height = (font_size + 12.0).max(26.0);
    let header_height = if has_header {
        row_height + 24.0 + filter_row_height
    } else {
        26.0 + filter_row_height
    };

    let match_bg = theme.match_bg;
    let selected_col_bg = theme.selected_col_bg;
    let selected_header_bg = theme.selected_header_bg;
    let unselected_header_bg = theme.unselected_header_bg;
    let line_num_color = theme.gutter_fg;

    let selected_cols_snapshot = doc.table.selected_columns.clone();
    let has_clipboard = column_clipboard.is_some();

    let mut pending_cell_edit: Option<(usize, usize, String)> = None;
    let mut pending_delete_row: Option<usize> = None;
    let mut new_active_cell: Option<(usize, usize)> = None;
    let mut pending_col_click: Option<(usize, bool, bool)> = None;
    let mut pending_right_click_select: Option<usize> = None;
    let mut deferred_col_action: Option<ColumnAction> = None;

    let mut filter_changed = false;
    let filtered_rows: Option<Vec<usize>> = doc.ensure_table_filtered_rows().map(<[usize]>::to_vec);
    let mut table_filter = std::mem::take(&mut doc.table.filter);
    let table_ref = doc.ensure_table_cache();
    let visible_body_count = filtered_rows.as_ref().map_or(body_row_count, Vec::len);

    let scroll_to_body_row = scroll_to_logical_row.and_then(|logical_row| {
        if let Some(rows) = &filtered_rows {
            rows.iter().position(|&r| r == logical_row)
        } else if has_header {
            logical_row.checked_sub(1)
        } else {
            Some(logical_row)
        }
    });

    egui::ScrollArea::horizontal()
        .id_salt(("table_hscroll", doc_id, delimiter))
        .show(ui, |ui| {
            let mut builder = TableBuilder::new(ui)
                .id_salt(("table_grid", doc_id, delimiter, has_header, show_filter_row))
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
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("#")
                                    .monospace()
                                    .strong()
                                    .color(line_num_color),
                            );
                            if has_header {
                                let resp = ui.label(
                                    egui::RichText::new("1")
                                        .monospace()
                                        .strong()
                                        .color(line_num_color),
                                );
                                resp.context_menu(|ui| {
                                    if ui.button("この行を削除").clicked() {
                                        pending_delete_row = Some(0);
                                        ui.close_menu();
                                    }
                                });
                            }
                            if show_filter_row {
                                ui.label(egui::RichText::new("🔍").small().color(line_num_color))
                                    .on_hover_text("各列で AND 絞り込み");
                            }
                        });
                    });

                    for (col_idx, col_filter) in table_filter
                        .columns
                        .iter_mut()
                        .enumerate()
                        .take(display_cols)
                    {
                        let is_col_selected = selected_cols_snapshot.binary_search(&col_idx).is_ok();
                        header.col(|ui| {
                            ui.vertical(|ui| {
                                let letter = column_letter(col_idx);
                                let text_color = if is_col_selected {
                                    egui::Color32::WHITE
                                } else {
                                    ui.visuals().text_color()
                                };
                                let btn_fill = if is_col_selected {
                                    selected_header_bg
                                } else {
                                    unselected_header_bg
                                };

                                let col_btn = ui.add_sized(
                                    egui::vec2(ui.available_width(), 20.0),
                                    egui::Button::new(
                                        egui::RichText::new(&letter)
                                            .monospace()
                                            .strong()
                                            .size(12.0)
                                            .color(text_color),
                                    )
                                    .fill(btn_fill),
                                );

                                if col_btn.clicked() {
                                    let (shift, cmd) = ui.input(|i| {
                                        (i.modifiers.shift, i.modifiers.command || i.modifiers.ctrl)
                                    });
                                    pending_col_click = Some((col_idx, shift, cmd));
                                }

                                if col_btn.secondary_clicked() && !is_col_selected {
                                    pending_right_click_select = Some(col_idx);
                                }

                                col_btn.context_menu(|ui| {
                                    let target_cols = if is_col_selected {
                                        selected_cols_snapshot.clone()
                                    } else {
                                        vec![col_idx]
                                    };
                                    let first_col =
                                        target_cols.first().copied().unwrap_or(col_idx);
                                    let last_col = target_cols.last().copied().unwrap_or(col_idx);

                                    if ui.button("列を切り取り (Ctrl+X)").clicked() {
                                        deferred_col_action = Some(ColumnAction::Cut(target_cols));
                                        ui.close_menu();
                                    } else if ui.button("列をコピー (Ctrl+C)").clicked() {
                                        deferred_col_action =
                                            Some(ColumnAction::Copy(target_cols));
                                        ui.close_menu();
                                    } else if ui.button("列を削除 (Delete)").clicked() {
                                        deferred_col_action =
                                            Some(ColumnAction::Delete(target_cols));
                                        ui.close_menu();
                                    } else {
                                        ui.separator();
                                        let paste_left = ui.add_enabled(
                                            has_clipboard,
                                            egui::Button::new("左に列を貼り付け"),
                                        );
                                        if paste_left.clicked() {
                                            if let Some(clip) = column_clipboard.as_ref() {
                                                deferred_col_action = Some(ColumnAction::PasteAt {
                                                    insert_at: first_col,
                                                    text: clip.clone(),
                                                });
                                            }
                                            ui.close_menu();
                                        }
                                        let paste_right = ui.add_enabled(
                                            has_clipboard,
                                            egui::Button::new("右に列を貼り付け"),
                                        );
                                        if paste_right.clicked() {
                                            if let Some(clip) = column_clipboard.as_ref() {
                                                deferred_col_action = Some(ColumnAction::PasteAt {
                                                    insert_at: last_col + 1,
                                                    text: clip.clone(),
                                                });
                                            }
                                            ui.close_menu();
                                        }
                                    }
                                });

                                if has_header {
                                    let mut buf = table_ref.cell(0, col_idx).to_owned();
                                    let is_match = search_active
                                        && table_ref.cell_matches(
                                            0,
                                            col_idx,
                                            &search.query,
                                            search.case_sensitive,
                                        );
                                    let bg = if is_match {
                                        Some(match_bg)
                                    } else if is_col_selected {
                                        Some(selected_col_bg)
                                    } else {
                                        None
                                    };
                                    let resp = render_cell_editor(
                                        ui, &mut buf, doc_id, 0, col_idx, font_size, bg, true,
                                    );
                                    if resp.gained_focus() || resp.has_focus() {
                                        new_active_cell = Some((0, col_idx));
                                    }
                                    if resp.changed() {
                                        pending_cell_edit = Some((0, col_idx, buf));
                                    }
                                }

                                if show_filter_row
                                    && render_column_filter_controls(
                                        ui,
                                        col_filter,
                                        doc_id,
                                        col_idx,
                                        dark_mode,
                                    )
                                {
                                    filter_changed = true;
                                }
                            });
                        });
                    }
                })
                .body(|body| {
                    body.rows(row_height, visible_body_count, |mut row| {
                        let actual_row = filtered_rows
                            .as_ref()
                            .map_or(row.index() + body_row_offset, |rows| rows[row.index()]);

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
                            let is_col_selected =
                                selected_cols_snapshot.binary_search(&col_idx).is_ok();
                            row.col(|ui| {
                                let mut buf = table_ref.cell(actual_row, col_idx).to_owned();
                                let is_match = search_active
                                    && table_ref.cell_matches(
                                        actual_row,
                                        col_idx,
                                        &search.query,
                                        search.case_sensitive,
                                    );
                                let bg = if is_match {
                                    Some(match_bg)
                                } else if is_col_selected {
                                    Some(selected_col_bg)
                                } else {
                                    None
                                };
                                let resp = render_cell_editor(
                                    ui, &mut buf, doc_id, actual_row, col_idx, font_size, bg, false,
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

    doc.table.filter = table_filter;
    if filter_changed {
        doc.invalidate_table_filter_cache();
        doc.ensure_table_filtered_rows();
    }

    if let Some((col_idx, shift, cmd)) = pending_col_click {
        surrender_any_focus(ui.ctx());
        if shift {
            doc.select_column_range(col_idx);
        } else if cmd {
            doc.toggle_column_selection(col_idx);
        } else {
            doc.select_column_single(col_idx);
        }
    } else if let Some(col_idx) = pending_right_click_select {
        surrender_any_focus(ui.ctx());
        doc.select_column_single(col_idx);
    }

    if let Some(action) = deferred_col_action {
        let (did_change, msg) = apply_column_action(ui.ctx(), doc, column_clipboard, action);
        if did_change {
            changed = true;
        }
        if msg.is_some() {
            status_message = msg;
        }
    }

    if let Some(cell) = new_active_cell {
        doc.table.active_cell = Some(cell);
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
            doc.table.active_cell = None;
            changed = true;
        }
    }

    TableViewOutcome {
        changed,
        status_message,
        export_request,
    }
}

struct TableToolbarOutcome {
    changed: bool,
    status_message: Option<String>,
    export_request: Option<(Delimiter, Delimiter)>,
    add_row_clicked: bool,
    add_col_clicked: bool,
    col_action: Option<ColumnAction>,
}

fn render_table_toolbar(
    ui: &mut egui::Ui,
    doc: &mut Document,
    column_clipboard: &Option<String>,
    toolbar_bg: egui::Color32,
) -> TableToolbarOutcome {
    let mut changed = false;
    let mut status_message: Option<String> = None;
    let mut export_request: Option<(Delimiter, Delimiter)> = None;
    let mut add_row_clicked = false;
    let mut add_col_clicked = false;
    let mut col_action: Option<ColumnAction> = None;

    egui::Frame::new()
        .fill(toolbar_bg)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("📝 テキスト表示へ").clicked() {
                    doc.set_view_mode(ViewMode::Text);
                }

                ui.separator();
                ui.label("区切り:");
                if ui
                    .selectable_label(
                        doc.table.delimiter == Delimiter::Comma,
                        Delimiter::Comma.label(),
                    )
                    .clicked()
                {
                    doc.set_table_delimiter(Delimiter::Comma);
                }
                if ui
                    .selectable_label(
                        doc.table.delimiter == Delimiter::Tab,
                        Delimiter::Tab.label(),
                    )
                    .clicked()
                {
                    doc.set_table_delimiter(Delimiter::Tab);
                }

                ui.separator();
                let current_delim = doc.table.delimiter;
                let target_delim = current_delim.opposite();
                if ui
                    .button(format!("⇄ {}へ変換", target_delim.format_name()))
                    .on_hover_text(format!(
                        "現在のタブの内容を {} 形式へ変換（区切り文字とクォートを再整形）",
                        target_delim.format_name()
                    ))
                    .clicked()
                    && doc.convert_delimiter_in_place(current_delim, target_delim)
                {
                    changed = true;
                    status_message = Some(format!(
                        "{} → {} に変換しました",
                        current_delim.format_name(),
                        target_delim.format_name()
                    ));
                }
                if ui
                    .button(format!("💾 {}として保存...", target_delim.format_name()))
                    .on_hover_text(format!(
                        "現在のタブを変更せず、{} ファイルとして書き出し",
                        target_delim.format_name()
                    ))
                    .clicked()
                {
                    export_request = Some((current_delim, target_delim));
                }

                ui.separator();
                if ui
                    .checkbox(&mut doc.table.has_header, "1行目をヘッダー")
                    .changed()
                {
                    doc.invalidate_table_filter_cache();
                }

                ui.separator();
                if ui.button("+ 行追加").clicked() {
                    add_row_clicked = true;
                }
                if ui.button("+ 列追加").clicked() {
                    add_col_clicked = true;
                }

                ui.separator();
                let filter_active = doc.table.filter.has_active_filters();
                let active_filter_count = doc.table.filter.active_filter_count();
                let filter_btn_label = if active_filter_count > 0 {
                    format!("🔍 フィルタ ({})", active_filter_count)
                } else {
                    "🔍 フィルタ".to_owned()
                };
                if ui
                    .selectable_label(doc.table.filter.visible || filter_active, filter_btn_label)
                    .on_hover_text("各列ヘッダーのフィルタ行を表示／非表示")
                    .clicked()
                {
                    doc.table.filter.visible = !doc.table.filter.visible;
                }

                if doc.table.filter.visible || filter_active {
                    if ui
                        .selectable_label(doc.table.filter.case_sensitive, "Aa")
                        .on_hover_text("大文字・小文字を区別")
                        .clicked()
                    {
                        doc.table.filter.case_sensitive = !doc.table.filter.case_sensitive;
                        doc.invalidate_table_filter_cache();
                    }

                    if let Some((matched, total)) = doc.table_filtered_body_count() {
                        let count_text = egui::RichText::new(format!("{} / {} 行", matched, total))
                            .small()
                            .strong();
                        let count_text = if matched == 0 {
                            count_text.color(egui::Color32::from_rgb(230, 120, 80))
                        } else {
                            count_text
                        };
                        ui.label(count_text);
                        if ui
                            .small_button("✕ 解除")
                            .on_hover_text("すべての列フィルタをクリア")
                            .clicked()
                        {
                            doc.table.filter.clear_all();
                            doc.invalidate_table_filter_cache();
                        }
                    }
                }

                if !doc.table.selected_columns.is_empty() {
                    ui.separator();
                    let sel_label = format_selected_columns(&doc.table.selected_columns);
                    ui.label(egui::RichText::new(format!("選択: {}", sel_label)).strong());

                    if ui
                        .button("✂ 切り取り")
                        .on_hover_text("選択列を切り取り (Ctrl+X)")
                        .clicked()
                    {
                        col_action = Some(ColumnAction::Cut(doc.table.selected_columns.clone()));
                    }
                    if ui
                        .button("📋 コピー")
                        .on_hover_text("選択列をコピー (Ctrl+C)")
                        .clicked()
                    {
                        col_action = Some(ColumnAction::Copy(doc.table.selected_columns.clone()));
                    }
                    if ui
                        .button("🗑 削除")
                        .on_hover_text("選択列を削除 (Delete)")
                        .clicked()
                    {
                        col_action = Some(ColumnAction::Delete(doc.table.selected_columns.clone()));
                    }

                    if let Some(clip) = column_clipboard.as_ref() {
                        if let (Some(&first), Some(&last)) = (
                            doc.table.selected_columns.first(),
                            doc.table.selected_columns.last(),
                        ) {
                            if ui
                                .button("⬅ 左に貼付")
                                .on_hover_text("選択列の左側に列として貼り付け")
                                .clicked()
                            {
                                col_action = Some(ColumnAction::PasteAt {
                                    insert_at: first,
                                    text: clip.clone(),
                                });
                            }
                            if ui
                                .button("➡ 右に貼付")
                                .on_hover_text("選択列の右側に列として貼り付け")
                                .clicked()
                            {
                                col_action = Some(ColumnAction::PasteAt {
                                    insert_at: last + 1,
                                    text: clip.clone(),
                                });
                            }
                        }
                    }
                }
            });
        });

    TableToolbarOutcome {
        changed,
        status_message,
        export_request,
        add_row_clicked,
        add_col_clicked,
        col_action,
    }
}

/// Handles keyboard shortcuts for selected columns only when no text input has focus.
fn handle_column_keyboard_events(ctx: &egui::Context, doc: &mut Document) -> Option<ColumnAction> {
    if doc.table.selected_columns.is_empty() {
        return None;
    }
    if ctx.memory(|m| m.focused()).is_some() {
        return None;
    }

    let mut action: Option<ColumnAction> = None;

    ctx.input_mut(|input| {
        let events = std::mem::take(&mut input.events);
        let mut remaining = Vec::with_capacity(events.len());

        for event in events {
            match &event {
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } => {
                    doc.clear_column_selection();
                }
                egui::Event::Copy => {
                    action = Some(ColumnAction::Copy(doc.table.selected_columns.clone()));
                }
                egui::Event::Cut => {
                    action = Some(ColumnAction::Cut(doc.table.selected_columns.clone()));
                }
                egui::Event::Paste(pasted) => {
                    let insert_at = doc
                        .table
                        .selected_columns
                        .last()
                        .map(|&c| c + 1)
                        .unwrap_or(0);
                    action = Some(ColumnAction::PasteAt {
                        insert_at,
                        text: pasted.clone(),
                    });
                }
                egui::Event::Key {
                    key: egui::Key::Delete | egui::Key::Backspace,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt && !modifiers.shift => {
                    action = Some(ColumnAction::Delete(doc.table.selected_columns.clone()));
                }
                _ => {
                    remaining.push(event);
                }
            }
        }

        input.events = remaining;
    });

    action
}

fn apply_column_action(
    ctx: &egui::Context,
    doc: &mut Document,
    column_clipboard: &mut Option<String>,
    action: ColumnAction,
) -> (bool, Option<String>) {
    match action {
        ColumnAction::Copy(cols) => {
            let count = cols.len();
            let extracted = doc.ensure_table_cache().extract_columns(&cols);
            ctx.copy_text(extracted.clone());
            *column_clipboard = Some(extracted);
            (false, Some(format!("{} 列をコピーしました", count)))
        }
        ColumnAction::Cut(cols) => {
            let count = cols.len();
            if let Some(extracted) = doc.ensure_table_cache().cut_columns(&cols) {
                doc.table.filter.remove_columns(&cols);
                doc.sync_content_from_table();
                ctx.copy_text(extracted.clone());
                *column_clipboard = Some(extracted);
                doc.clear_column_selection();
                doc.table.active_cell = None;
                (true, Some(format!("{} 列を切り取りました", count)))
            } else {
                (false, None)
            }
        }
        ColumnAction::Delete(cols) => {
            let count = cols.len();
            if doc.ensure_table_cache().delete_columns(&cols) {
                doc.table.filter.remove_columns(&cols);
                doc.sync_content_from_table();
                doc.clear_column_selection();
                doc.table.active_cell = None;
                (true, Some(format!("{} 列を削除しました", count)))
            } else {
                (false, None)
            }
        }
        ColumnAction::PasteAt { insert_at, text } => {
            let inserted = doc
                .ensure_table_cache()
                .insert_columns_from_text(insert_at, &text);
            if inserted > 0 {
                doc.table.filter.insert_columns(insert_at, inserted);
                doc.sync_content_from_table();
                doc.table.selected_columns = (insert_at..insert_at + inserted).collect();
                doc.table.column_selection_anchor = Some(insert_at);
                *column_clipboard = Some(text);
                (true, Some(format!("{} 列を貼り付けました", inserted)))
            } else {
                (false, None)
            }
        }
    }
}

fn surrender_any_focus(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

fn format_selected_columns(cols: &[usize]) -> String {
    if cols.len() <= 4 {
        cols.iter()
            .map(|&c| column_letter(c))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        format!("{} 列", cols.len())
    }
}

fn render_column_filter_controls(
    ui: &mut egui::Ui,
    filter: &mut ColumnFilter,
    doc_id: u64,
    col_idx: usize,
    dark_mode: bool,
) -> bool {
    let mut changed = false;
    let is_active = filter.is_active();
    let active_color = EditorTheme::from_dark_mode(dark_mode).active_accent;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;

        let mode_text = if is_active {
            egui::RichText::new(filter.mode.short_label())
                .small()
                .strong()
                .color(active_color)
        } else {
            egui::RichText::new(filter.mode.short_label()).small()
        };

        let menu_resp = ui.menu_button(mode_text, |ui| {
            for mode in ColumnFilterMode::ALL {
                let selected = filter.mode == mode;
                if ui.selectable_label(selected, mode.menu_label()).clicked() {
                    if filter.mode != mode {
                        filter.mode = mode;
                        changed = true;
                    }
                    ui.close_menu();
                }
            }
        });
        menu_resp
            .response
            .on_hover_text(format!("フィルタ条件: {}", filter.mode.menu_label()));

        let clear_w = 18.0;
        let spacing = ui.spacing().item_spacing.x;
        let text_edit_margin = ui.spacing().button_padding.x * 2.0;
        let reserved = if is_active { clear_w + spacing } else { 0.0 } + text_edit_margin + 4.0;
        let input_width = (ui.available_width() - reserved).max(16.0);
        let needs_query = filter.mode.needs_query();
        let hint = if needs_query {
            "フィルタ..."
        } else {
            "入力不要"
        };

        if ui
            .add_enabled(
                needs_query,
                egui::TextEdit::singleline(&mut filter.query)
                    .id(egui::Id::new(("table_col_filter", doc_id, col_idx)))
                    .desired_width(input_width)
                    .clip_text(true)
                    .hint_text(hint),
            )
            .changed()
        {
            changed = true;
        }

        if is_active
            && ui
                .add_sized(egui::vec2(clear_w, 18.0), egui::Button::new("×"))
                .on_hover_text("この列のフィルタをクリア")
                .clicked()
        {
            filter.clear();
            changed = true;
        }
    });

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
