use std::fmt::Write as _;

use eframe::egui;
use eframe::egui::epaint::text::cursor::RCursor;
use eframe::egui::text::{CCursor, CCursorRange};

use crate::editor::document::Document;
use crate::editor::highlight::{build_layout_job, HighlightOptions};
use crate::editor::rect_selection::{
    backspace, char_index_to_grid_pos, delete_selection, extract_text, grid_pos_to_char_index,
    insert_text, paste_text, GridPos, RectSelection,
};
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
    let editor_id = egui::Id::new(("rustpad_editor", doc.id));
    let mut text_changed = handle_rect_keyboard_events(ui.ctx(), doc, editor_id);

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

                let char_width = ui
                    .fonts(|f| f.glyph_width(&egui::FontId::monospace(font_size), ' '))
                    .max(font_size * 0.5);

                // Alt + ドラッグによる矩形選択の開始・更新・通常クリックによる解除
                handle_rect_pointer_events(
                    ui,
                    doc,
                    &output.galley,
                    output.galley_pos,
                    output.response.rect,
                    output.response.id,
                    char_width,
                );

                // 検索一致箇所へのジャンプ
                if search.jump_to_match_requested {
                    if let Some(m) = search.current_match() {
                        doc.clear_rect_selection();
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
                } else if let Some(rect) = doc.rect_selection {
                    // 矩形選択中は TextEdit 側の線形選択を折りたたんで競合表示を防ぐ
                    let active_char_idx = grid_pos_to_char_index(&doc.content, rect.active);
                    doc.cursor_char_index = active_char_idx;
                    let mut state = output.state;
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::one(CCursor::new(active_char_idx))));
                    state.store(ui.ctx(), output.response.id);

                    paint_rect_selection(
                        ui,
                        &output.galley,
                        output.galley_pos,
                        rect,
                        char_width,
                        dark_mode,
                    );
                } else if let Some(cursor_range) = output.cursor_range {
                    doc.cursor_char_index = cursor_range.primary.ccursor.index;
                }
            });
        });

    text_changed
}

/// `TextEdit::show` より前に矩形選択関連のキーボード・クリップボードイベントを横取りして処理する。
fn handle_rect_keyboard_events(
    ctx: &egui::Context,
    doc: &mut Document,
    editor_id: egui::Id,
) -> bool {
    let editor_focused = ctx.memory(|m| m.has_focus(editor_id));
    if !editor_focused {
        return false;
    }

    let max_line = doc.line_count().saturating_sub(1);
    let mut text_changed = false;
    let mut copy_payload: Option<String> = None;

    ctx.input_mut(|input| {
        let events = std::mem::take(&mut input.events);
        let mut remaining = Vec::with_capacity(events.len());

        for event in events {
            // Alt + Shift + 矢印キーで矩形選択を開始・拡張
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = &event
            {
                if modifiers.alt
                    && modifiers.shift
                    && !modifiers.command
                    && matches!(
                        key,
                        egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::ArrowLeft
                            | egui::Key::ArrowRight
                    )
                {
                    let mut rect = doc.rect_selection.unwrap_or_else(|| {
                        let start = char_index_to_grid_pos(&doc.content, doc.cursor_char_index);
                        RectSelection::new(start, start)
                    });
                    match key {
                        egui::Key::ArrowUp => {
                            rect.active.line = rect.active.line.saturating_sub(1);
                        }
                        egui::Key::ArrowDown => {
                            rect.active.line = (rect.active.line + 1).min(max_line);
                        }
                        egui::Key::ArrowLeft => {
                            rect.active.col = rect.active.col.saturating_sub(1);
                        }
                        egui::Key::ArrowRight => {
                            rect.active.col += 1;
                        }
                        _ => {}
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                    continue;
                }
            }

            let Some(mut rect) = doc.rect_selection else {
                remaining.push(event);
                continue;
            };

            match &event {
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } => {
                    doc.clear_rect_selection();
                }
                egui::Event::Copy => {
                    copy_payload = Some(extract_text(&doc.content, rect));
                }
                egui::Event::Cut => {
                    copy_payload = Some(extract_text(&doc.content, rect));
                    if delete_selection(&mut doc.content, &mut rect) {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Paste(pasted) => {
                    if paste_text(&mut doc.content, &mut rect, pasted) {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Text(text) => {
                    if insert_text(&mut doc.content, &mut rect, text) {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt => {
                    if backspace(&mut doc.content, &mut rect) {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Key {
                    key: egui::Key::Delete,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt => {
                    if delete_selection(&mut doc.content, &mut rect) {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Key {
                    key: egui::Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.command && !modifiers.alt && !modifiers.shift => {
                    if insert_text(&mut doc.content, &mut rect, "    ") {
                        text_changed = true;
                    }
                    doc.rect_selection = Some(rect);
                    doc.cursor_char_index = grid_pos_to_char_index(&doc.content, rect.active);
                }
                egui::Event::Key {
                    key:
                        egui::Key::ArrowUp
                        | egui::Key::ArrowDown
                        | egui::Key::ArrowLeft
                        | egui::Key::ArrowRight
                        | egui::Key::Enter
                        | egui::Key::Home
                        | egui::Key::End,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.alt => {
                    doc.clear_rect_selection();
                    remaining.push(event);
                }
                _ => {
                    remaining.push(event);
                }
            }
        }

        input.events = remaining;
    });

    if let Some(payload) = copy_payload {
        ctx.copy_text(payload);
    }

    text_changed
}

fn handle_rect_pointer_events(
    ui: &egui::Ui,
    doc: &mut Document,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    editor_rect: egui::Rect,
    editor_id: egui::Id,
    char_width: f32,
) {
    let (alt_down, primary_pressed, primary_down, interact_pos) = ui.input(|i| {
        (
            i.modifiers.alt,
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
        )
    });

    if primary_pressed {
        if let Some(pos) = interact_pos {
            if editor_rect.contains(pos) {
                if alt_down {
                    let gp = pointer_to_grid_pos(galley, galley_pos, pos, char_width);
                    doc.rect_selection = Some(RectSelection::new(gp, gp));
                    doc.rect_dragging = true;
                    ui.memory_mut(|m| m.request_focus(editor_id));
                } else {
                    doc.clear_rect_selection();
                }
            }
        }
    }

    if doc.rect_dragging {
        if primary_down {
            if let Some(pos) = interact_pos {
                let gp = pointer_to_grid_pos(galley, galley_pos, pos, char_width);
                if let Some(rect) = &mut doc.rect_selection {
                    rect.active = gp;
                }
            }
        } else {
            doc.rect_dragging = false;
        }
    }
}

fn pointer_to_grid_pos(
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    pointer_pos: egui::Pos2,
    char_width: f32,
) -> GridPos {
    let local = pointer_pos - galley_pos;
    let cursor = galley.cursor_from_pos(local);
    let line = cursor.rcursor.row;

    let col = if let Some(row) = galley.rows.get(line) {
        let row_max_x = row.rect.max.x;
        let row_char_len = row.char_count_excluding_newline();
        if local.x > row_max_x + char_width * 0.5 {
            let extra = ((local.x - row_max_x) / char_width).round().max(0.0) as usize;
            row_char_len + extra
        } else {
            cursor.rcursor.column
        }
    } else {
        cursor.rcursor.column
    };

    GridPos::new(line, col)
}

fn col_to_screen_x(
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    line: usize,
    col: usize,
    char_width: f32,
) -> f32 {
    let Some(row) = galley.rows.get(line) else {
        return galley_pos.x + col as f32 * char_width;
    };
    let row_char_len = row.char_count_excluding_newline();
    if col <= row_char_len {
        let cursor = galley.from_rcursor(RCursor { row: line, column: col });
        galley_pos.x + galley.pos_from_cursor(&cursor).min.x
    } else {
        galley_pos.x + row.rect.max.x + (col - row_char_len) as f32 * char_width
    }
}

fn paint_rect_selection(
    ui: &egui::Ui,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    rect: RectSelection,
    char_width: f32,
    dark_mode: bool,
) {
    let fill_color = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(66, 150, 250, 95)
    } else {
        egui::Color32::from_rgba_unmultiplied(50, 130, 240, 80)
    };
    let caret_color = if dark_mode {
        egui::Color32::from_rgb(130, 195, 255)
    } else {
        egui::Color32::from_rgb(20, 95, 210)
    };

    let painter = ui.painter();
    let start_line = rect.start_line();
    let end_line = rect.end_line().min(galley.rows.len().saturating_sub(1));
    let start_col = rect.start_col();
    let end_col = rect.end_col();

    for line in start_line..=end_line {
        let Some(row) = galley.rows.get(line) else {
            continue;
        };
        let y_min = galley_pos.y + row.rect.min.y;
        let y_max = galley_pos.y + row.rect.max.y;

        if start_col < end_col {
            let x0 = col_to_screen_x(galley, galley_pos, line, start_col, char_width);
            let x1 = col_to_screen_x(galley, galley_pos, line, end_col, char_width);
            let sel_rect = egui::Rect::from_min_max(
                egui::pos2(x0.min(x1), y_min),
                egui::pos2(x0.max(x1), y_max),
            );
            painter.rect_filled(sel_rect, 0.0, fill_color);
        }

        let cx = col_to_screen_x(galley, galley_pos, line, rect.active.col, char_width);
        let caret_rect =
            egui::Rect::from_min_max(egui::pos2(cx, y_min), egui::pos2(cx + 2.0, y_max));
        painter.rect_filled(caret_rect, 0.0, caret_color);
    }
}
