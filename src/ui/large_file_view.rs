use eframe::egui;
use eframe::egui::text::LayoutJob;

use crate::editor::document::{Document, ViewMode};
use crate::editor::large_file::LogFilterState;
use crate::editor::search::SearchState;

/// Renders the virtual-scrolled, read-only viewer optimized for large files (up to 1M+ lines).
/// Returns an optional status bar message when an action (e.g., line copy) completes.
pub fn show_large_file_view(
    ui: &mut egui::Ui,
    doc: &mut Document,
    search: &mut SearchState,
    font_size: f32,
    dark_mode: bool,
) -> Option<String> {
    let mut status_message: Option<String> = None;

    // Ensure the zero-copy line index exists before rendering.
    let total_lines = doc.ensure_line_index().line_count();
    let mut filter_dirty = false;
    let mut jump_to_actual_line: Option<usize> = None;
    let mut copy_line_idx: Option<usize> = None;
    let mut switch_to_text = false;

    let toolbar_bg = if dark_mode {
        egui::Color32::from_rgb(36, 39, 46)
    } else {
        egui::Color32::from_rgb(240, 242, 246)
    };

    // Handle Ctrl+C for copying the currently selected line when no TextEdit has focus.
    if doc.selected_log_line.is_some() && ui.ctx().memory(|m| m.focused()).is_none() {
        let mut copy_triggered = false;
        ui.ctx().input_mut(|input| {
            let events = std::mem::take(&mut input.events);
            let mut remaining = Vec::with_capacity(events.len());
            for ev in events {
                if matches!(ev, egui::Event::Copy) {
                    copy_triggered = true;
                } else {
                    remaining.push(ev);
                }
            }
            input.events = remaining;
        });
        if copy_triggered {
            copy_line_idx = doc.selected_log_line;
        }
    }

    // Top toolbar
    egui::Frame::NONE
        .fill(toolbar_bg)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("⚡ 高速閲覧 ({} 行)", total_lines))
                        .strong()
                        .small(),
                );

                ui.separator();
                ui.label("🔍 フィルタ:");
                let filter_resp = ui.add(
                    egui::TextEdit::singleline(&mut doc.log_filter.query)
                        .desired_width(180.0)
                        .hint_text("キーワードで絞り込み..."),
                );
                if filter_resp.changed() {
                    filter_dirty = true;
                }

                if ui
                    .selectable_label(doc.log_filter.case_sensitive, "Aa")
                    .on_hover_text("大文字・小文字を区別")
                    .clicked()
                {
                    doc.log_filter.case_sensitive = !doc.log_filter.case_sensitive;
                    filter_dirty = true;
                }

                ui.checkbox(&mut doc.log_filter.filter_only_matches, "一致行のみ");

                if !doc.log_filter.query.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {} 行",
                            doc.log_filter.matched_lines.len(),
                            total_lines
                        ))
                        .small(),
                    );
                    if ui
                        .small_button("×")
                        .on_hover_text("フィルタをクリア")
                        .clicked()
                    {
                        doc.log_filter.clear();
                    }
                }

                ui.separator();
                if ui.small_button("⏮ 先頭").clicked() {
                    doc.pending_scroll_to_line = Some(0);
                }
                if ui.small_button("⏭ 末尾").clicked() {
                    let visible_len = visible_row_count(doc, total_lines);
                    doc.pending_scroll_to_line = Some(visible_len.saturating_sub(1));
                }

                ui.label("行:");
                let jump_resp = ui.add(
                    egui::TextEdit::singleline(&mut doc.log_filter.jump_input)
                        .desired_width(68.0)
                        .hint_text("行番号"),
                );
                let jump_enter =
                    jump_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if jump_enter || ui.small_button("移動").clicked() {
                    if let Ok(line_no) = doc.log_filter.jump_input.trim().parse::<usize>() {
                        if line_no >= 1 {
                            let target = (line_no - 1).min(total_lines.saturating_sub(1));
                            jump_to_actual_line = Some(target);
                        }
                    }
                }

                ui.separator();
                let copy_btn = ui.add_enabled(
                    doc.selected_log_line.is_some(),
                    egui::Button::new("📋 選択行コピー").small(),
                );
                if copy_btn.clicked() {
                    copy_line_idx = doc.selected_log_line;
                }

                ui.separator();
                if ui
                    .small_button("📝 通常編集へ")
                    .on_hover_text("通常のテキスト編集モードへ切替（巨大ファイルでは重くなる場合があります）")
                    .clicked()
                {
                    switch_to_text = true;
                }
            });
        });

    ui.separator();

    if switch_to_text {
        doc.set_view_mode(ViewMode::Text);
        return Some("通常テキスト編集モードへ切り替えました".to_owned());
    }

    if filter_dirty {
        if let Some(index) = doc.line_index_cache.as_ref() {
            doc.log_filter.rebuild(&doc.content, index);
        }
        if doc.log_filter.filter_only_matches {
            doc.pending_scroll_to_line = Some(0);
        }
    }

    // Handle Ctrl+F search match jump in O(log N)
    if search.jump_to_match_requested {
        if let Some(m) = search.current_match() {
            if let Some(index) = doc.line_index_cache.as_ref() {
                jump_to_actual_line = Some(index.line_for_byte_offset(m.byte_start));
            }
        }
        search.jump_to_match_requested = false;
    }

    let is_filtering = doc.log_filter.filter_only_matches && !doc.log_filter.query.is_empty();

    if let Some(actual_line) = jump_to_actual_line {
        doc.selected_log_line = Some(actual_line);
        if is_filtering {
            if let Ok(pos) = doc.log_filter.matched_lines.binary_search(&actual_line) {
                doc.pending_scroll_to_line = Some(pos);
            } else {
                status_message = Some(format!(
                    "行 {} は現在のフィルタ条件に一致しません",
                    actual_line + 1
                ));
            }
        } else {
            doc.pending_scroll_to_line = Some(actual_line);
        }
    }

    let visible_total = visible_row_count(doc, total_lines);
    let row_height = (font_size + 5.0).max(18.0);
    let digits = total_lines.to_string().len().max(4);

    let gutter_fg = if dark_mode {
        egui::Color32::from_rgb(130, 140, 155)
    } else {
        egui::Color32::from_rgb(120, 128, 140)
    };
    let selected_bg = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(66, 140, 245, 70)
    } else {
        egui::Color32::from_rgba_unmultiplied(66, 140, 245, 45)
    };
    let highlight_bg = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(210, 160, 35, 130)
    } else {
        egui::Color32::from_rgba_unmultiplied(255, 225, 90, 190)
    };

    let active_highlight_query: Option<(&str, bool)> = if !doc.log_filter.query.is_empty() {
        Some((doc.log_filter.query.as_str(), doc.log_filter.case_sensitive))
    } else if search.is_open && !search.query.is_empty() {
        Some((search.query.as_str(), search.case_sensitive))
    } else {
        None
    };

    let mut scroll_area = egui::ScrollArea::both()
        .id_salt(("large_file_scroll", doc.id, is_filtering))
        .auto_shrink([false, false]);

    if let Some(target_row) = doc.pending_scroll_to_line.take() {
        let clamped = target_row.min(visible_total.saturating_sub(1));
        scroll_area = scroll_area.vertical_scroll_offset(clamped as f32 * row_height);
    }

    let mut newly_selected_line: Option<usize> = None;
    let selected_snapshot = doc.selected_log_line;

    if let Some(index) = doc.line_index_cache.as_ref() {
        scroll_area.show_rows(ui, row_height, visible_total, |ui, row_range| {
            ui.spacing_mut().item_spacing.y = 0.0;

            for visible_row in row_range {
                let actual_line = if is_filtering {
                    match doc.log_filter.matched_lines.get(visible_row) {
                        Some(&line_idx) => line_idx,
                        None => continue,
                    }
                } else {
                    visible_row
                };

                let line_text = index.line_str(&doc.content, actual_line);
                let is_selected = selected_snapshot == Some(actual_line);

                let row_resp = ui
                    .horizontal(|ui| {
                        ui.set_min_height(row_height);
                        if is_selected {
                            let rect = egui::Rect::from_min_size(
                                ui.cursor().min,
                                egui::vec2(ui.available_width().max(400.0), row_height),
                            );
                            ui.painter().rect_filled(rect, 0.0, selected_bg);
                        }

                        ui.label(
                            egui::RichText::new(format!(
                                "{:>width$} │ ",
                                actual_line + 1,
                                width = digits
                            ))
                            .font(egui::FontId::monospace(font_size))
                            .color(gutter_fg),
                        );

                        let base_color = log_level_color(line_text, ui.visuals().text_color(), dark_mode);
                        let job = build_visible_line_job(
                            line_text,
                            font_size,
                            base_color,
                            active_highlight_query,
                            highlight_bg,
                        );
                        ui.add(egui::Label::new(job).selectable(false).sense(egui::Sense::click()))
                    })
                    .inner;

                if row_resp.clicked() {
                    newly_selected_line = Some(actual_line);
                }
                row_resp.context_menu(|ui| {
                    if ui.button("この行をコピー").clicked() {
                        copy_line_idx = Some(actual_line);
                        newly_selected_line = Some(actual_line);
                        ui.close_menu();
                    }
                });
            }
        });
    }

    if let Some(sel) = newly_selected_line {
        doc.selected_log_line = Some(sel);
    }

    if let Some(line_idx) = copy_line_idx {
        if let Some(index) = doc.line_index_cache.as_ref() {
            let text = index.line_str(&doc.content, line_idx).to_owned();
            ui.ctx().copy_text(text);
            status_message = Some(format!("行 {} をコピーしました", line_idx + 1));
        }
    }

    status_message
}

fn visible_row_count(doc: &Document, total_lines: usize) -> usize {
    if doc.log_filter.filter_only_matches && !doc.log_filter.query.is_empty() {
        doc.log_filter.matched_lines.len()
    } else {
        total_lines
    }
}

fn log_level_color(line: &str, default_color: egui::Color32, dark_mode: bool) -> egui::Color32 {
    if LogFilterState::contains_match(line, "ERROR", true)
        || LogFilterState::contains_match(line, "FATAL", true)
        || LogFilterState::contains_match(line, "CRITICAL", true)
    {
        if dark_mode {
            egui::Color32::from_rgb(245, 130, 130)
        } else {
            egui::Color32::from_rgb(195, 35, 35)
        }
    } else if LogFilterState::contains_match(line, "WARN", true) {
        if dark_mode {
            egui::Color32::from_rgb(240, 195, 95)
        } else {
            egui::Color32::from_rgb(175, 110, 10)
        }
    } else {
        default_color
    }
}

fn build_visible_line_job(
    line: &str,
    font_size: f32,
    text_color: egui::Color32,
    highlight_query: Option<(&str, bool)>,
    highlight_bg: egui::Color32,
) -> LayoutJob {
    let font_id = egui::FontId::monospace(font_size);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    let Some((query, case_sensitive)) = highlight_query else {
        job.append(line, 0.0, egui::TextFormat::simple(font_id, text_color));
        return job;
    };

    if query.is_empty() || !LogFilterState::contains_match(line, query, case_sensitive) {
        job.append(line, 0.0, egui::TextFormat::simple(font_id, text_color));
        return job;
    }

    let base_fmt = egui::TextFormat::simple(font_id.clone(), text_color);
    let mut hl_fmt = egui::TextFormat::simple(font_id, text_color);
    hl_fmt.background = highlight_bg;

    if case_sensitive {
        let mut cursor = 0usize;
        while let Some(pos) = line[cursor..].find(query) {
            let start = cursor + pos;
            let end = start + query.len();
            if start > cursor {
                job.append(&line[cursor..start], 0.0, base_fmt.clone());
            }
            job.append(&line[start..end], 0.0, hl_fmt.clone());
            cursor = end;
        }
        if cursor < line.len() {
            job.append(&line[cursor..], 0.0, base_fmt);
        }
    } else if query.is_ascii() {
        let q_bytes = query.as_bytes();
        let l_bytes = line.as_bytes();
        let mut cursor = 0usize;
        let mut i = 0usize;
        while i + q_bytes.len() <= l_bytes.len() {
            if l_bytes[i..i + q_bytes.len()].eq_ignore_ascii_case(q_bytes)
                && line.is_char_boundary(i)
                && line.is_char_boundary(i + q_bytes.len())
            {
                if i > cursor {
                    job.append(&line[cursor..i], 0.0, base_fmt.clone());
                }
                job.append(&line[i..i + q_bytes.len()], 0.0, hl_fmt.clone());
                i += q_bytes.len();
                cursor = i;
            } else {
                i += 1;
            }
        }
        if cursor < line.len() {
            job.append(&line[cursor..], 0.0, base_fmt);
        }
    } else {
        // Non-ASCII case-insensitive match: highlight whole line cleanly without unsafe slicing.
        job.append(line, 0.0, hl_fmt);
    }

    job
}
