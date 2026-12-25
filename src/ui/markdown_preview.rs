use eframe::egui;
use eframe::egui::text::LayoutJob;
use egui_extras::syntax_highlighting::{self, CodeTheme};

use crate::editor::document::Document;
use crate::editor::markdown::{Inline, MarkdownBlock, TableAlign};
use crate::ui::mermaid_view::render_mermaid_block;
use crate::ui::theme::EditorTheme;

/// Renders the resizable right-side Markdown live preview panel.
pub fn show_markdown_preview(
    ctx: &egui::Context,
    doc: &mut Document,
    font_size: f32,
    dark_mode: bool,
) {
    let doc_id = doc.id;
    let mut close_requested = false;

    // Ensure AST cache is populated before borrowing for rendering.
    doc.ensure_markdown_cache();

    let header_bg = if dark_mode {
        egui::Color32::from_rgb(34, 37, 44)
    } else {
        egui::Color32::from_rgb(238, 241, 246)
    };

    egui::SidePanel::right("markdown_preview")
        .resizable(true)
        .default_width(480.0)
        .min_width(240.0)
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(0.0))
        .show(ctx, |ui| {
            // Header bar
            egui::Frame::NONE
                .fill(header_bg)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("👁 Markdown プレビュー")
                                .strong()
                                .size(13.0),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(egui::RichText::new("×").size(14.0)).frame(false))
                                .on_hover_text("プレビューを閉じる (Ctrl+Shift+M)")
                                .clicked()
                            {
                                close_requested = true;
                            }
                        });
                    });
                });

            ui.separator();

            // Scrollable preview body
            egui::ScrollArea::vertical()
                .id_salt(("md_preview_scroll", doc_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            if let Some(blocks) = doc.markdown.cache.as_deref() {
                                let mut block_counter = 0usize;
                                render_blocks(
                                    ui,
                                    blocks,
                                    doc_id,
                                    font_size,
                                    dark_mode,
                                    &mut block_counter,
                                );
                            }
                        });
                });
        });

    if close_requested {
        doc.markdown.enabled = false;
    }
}

fn render_blocks(
    ui: &mut egui::Ui,
    blocks: &[MarkdownBlock],
    doc_id: u64,
    font_size: f32,
    dark_mode: bool,
    block_counter: &mut usize,
) {
    for (idx, block) in blocks.iter().enumerate() {
        let unique_id = *block_counter;
        *block_counter += 1;
        match block {
            MarkdownBlock::Heading { level, inlines } => {
                if idx > 0 {
                    ui.add_space(6.0);
                }
                let scale = match level {
                    1 => 1.75,
                    2 => 1.45,
                    3 => 1.25,
                    4 => 1.12,
                    _ => 1.0,
                };
                render_inlines(ui, inlines, font_size * scale, true, dark_mode);
                if *level <= 2 {
                    ui.add_space(2.0);
                    ui.separator();
                }
                ui.add_space(4.0);
            }
            MarkdownBlock::Paragraph(inlines) => {
                render_inlines(ui, inlines, font_size, false, dark_mode);
                ui.add_space(8.0);
            }
            MarkdownBlock::CodeBlock { lang, code } => {
                render_code_block(ui, lang, code, doc_id, unique_id, font_size, dark_mode);
                ui.add_space(8.0);
            }
            MarkdownBlock::Mermaid { source, diagram } => {
                render_mermaid_block(ui, source, diagram, doc_id, unique_id, font_size, dark_mode);
                ui.add_space(8.0);
            }
            MarkdownBlock::BlockQuote(inner) => {
                render_blockquote(ui, inner, doc_id, font_size, dark_mode, block_counter);
                ui.add_space(8.0);
            }
            MarkdownBlock::List(items) => {
                for item in items {
                    ui.horizontal_top(|ui| {
                        let indent_px = item.indent as f32 * 18.0 + 4.0;
                        ui.add_space(indent_px);

                        if let Some(checked) = item.checked {
                            let (icon, color) = if checked {
                                ("☑", egui::Color32::from_rgb(80, 190, 120))
                            } else {
                                ("☐", ui.visuals().weak_text_color())
                            };
                            ui.label(egui::RichText::new(icon).size(font_size).color(color));
                        } else if item.ordered {
                            let num = item.number.unwrap_or(1);
                            ui.label(
                                egui::RichText::new(format!("{}.", num))
                                    .size(font_size)
                                    .strong(),
                            );
                        } else {
                            ui.label(egui::RichText::new("•").size(font_size).strong());
                        }

                        ui.vertical(|ui| {
                            render_inlines(ui, &item.inlines, font_size, false, dark_mode);
                        });
                    });
                    ui.add_space(2.0);
                }
                ui.add_space(6.0);
            }
            MarkdownBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                render_table(
                    ui,
                    headers,
                    alignments,
                    rows,
                    doc_id,
                    unique_id,
                    font_size,
                    dark_mode,
                );
                ui.add_space(10.0);
            }
            MarkdownBlock::ThematicBreak => {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);
            }
        }
    }
}

fn render_code_block(
    ui: &mut egui::Ui,
    lang: &str,
    code: &str,
    doc_id: u64,
    block_idx: usize,
    font_size: f32,
    dark_mode: bool,
) {
    let theme = EditorTheme::from_dark_mode(dark_mode);
    let code_bg = theme.code_bg;
    let border_color = theme.code_border;

    egui::Frame::NONE
        .fill(code_bg)
        .stroke(egui::Stroke::new(1.0_f32, border_color))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if !lang.is_empty() {
                ui.label(
                    egui::RichText::new(lang)
                        .monospace()
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                ui.add_space(4.0);
            }

            let code_font_size = (font_size * 0.92).max(11.0);
            let theme = if dark_mode {
                CodeTheme::dark(code_font_size)
            } else {
                CodeTheme::light(code_font_size)
            };
            let ext = normalize_code_lang(lang);
            let mut job = syntax_highlighting::highlight(ui.ctx(), ui.style(), &theme, code, ext);
            job.wrap.max_width = f32::INFINITY;

            egui::ScrollArea::horizontal()
                .id_salt(("md_code_scroll", doc_id, block_idx))
                .show(ui, |ui| {
                    ui.label(job);
                });
        });
}

fn render_blockquote(
    ui: &mut egui::Ui,
    inner: &[MarkdownBlock],
    doc_id: u64,
    font_size: f32,
    dark_mode: bool,
    block_counter: &mut usize,
) {
    let theme = EditorTheme::from_dark_mode(dark_mode);
    let bg = theme.blockquote_bg;
    let bar_color = theme.blockquote_bar;

    let resp = egui::Frame::NONE
        .fill(bg)
        .inner_margin(egui::Margin {
            left: 12,
            right: 10,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            render_blocks(ui, inner, doc_id, font_size, dark_mode, block_counter);
        });

    let rect = resp.response.rect;
    let bar_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + 3.0, rect.max.y));
    ui.painter().rect_filled(bar_rect, 0.0, bar_color);
}

#[expect(clippy::too_many_arguments)]
fn render_table(
    ui: &mut egui::Ui,
    headers: &[Vec<Inline>],
    alignments: &[TableAlign],
    rows: &[Vec<Vec<Inline>>],
    doc_id: u64,
    block_idx: usize,
    font_size: f32,
    dark_mode: bool,
) {
    let col_count = headers
        .len()
        .max(alignments.len())
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));

    egui::ScrollArea::horizontal()
        .id_salt(("md_table_scroll", doc_id, block_idx))
        .show(ui, |ui| {
            egui::Grid::new(("md_table_grid", doc_id, block_idx))
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for col_idx in 0..col_count {
                        let align = alignments
                            .get(col_idx)
                            .copied()
                            .unwrap_or(TableAlign::Left);
                        let cell = headers.get(col_idx).map(Vec::as_slice).unwrap_or(&[]);
                        render_aligned_cell(ui, cell, align, font_size, true, dark_mode);
                    }
                    ui.end_row();

                    for row in rows {
                        for col_idx in 0..col_count {
                            let align = alignments
                                .get(col_idx)
                                .copied()
                                .unwrap_or(TableAlign::Left);
                            let cell = row.get(col_idx).map(Vec::as_slice).unwrap_or(&[]);
                            render_aligned_cell(ui, cell, align, font_size, false, dark_mode);
                        }
                        ui.end_row();
                    }
                });
        });
}

fn render_aligned_cell(
    ui: &mut egui::Ui,
    inlines: &[Inline],
    align: TableAlign,
    font_size: f32,
    bold: bool,
    dark_mode: bool,
) {
    let layout = match align {
        TableAlign::Left => egui::Layout::left_to_right(egui::Align::Center),
        TableAlign::Center => egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        TableAlign::Right => egui::Layout::right_to_left(egui::Align::Center),
    };
    ui.with_layout(layout, |ui| {
        render_inlines(ui, inlines, font_size * 0.94, bold, dark_mode);
    });
}

fn contains_link_or_break(inlines: &[Inline]) -> bool {
    inlines.iter().any(|inline| match inline {
        Inline::Link { .. } | Inline::LineBreak => true,
        Inline::Bold(children)
        | Inline::Italic(children)
        | Inline::Strikethrough(children) => contains_link_or_break(children),
        Inline::Text(_) | Inline::Code(_) => false,
    })
}

fn render_inlines(
    ui: &mut egui::Ui,
    inlines: &[Inline],
    font_size: f32,
    default_bold: bool,
    dark_mode: bool,
) {
    if !contains_link_or_break(inlines) {
        let mut job = LayoutJob::default();
        append_inlines_to_job(
            &mut job,
            inlines,
            font_size,
            default_bold,
            false,
            false,
            ui.visuals().text_color(),
            dark_mode,
        );
        ui.label(job);
        return;
    }

    // Split by explicit LineBreak into stacked rows, and render links (including styled links)
    // as clickable hyperlinks.
    for line_slice in inlines.split(|i| matches!(i, Inline::LineBreak)) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut job = LayoutJob::default();
            let text_color = ui.visuals().text_color();

            render_inline_stream(
                ui,
                &mut job,
                line_slice,
                font_size,
                default_bold,
                false,
                false,
                text_color,
                dark_mode,
            );

            if !job.is_empty() {
                ui.label(job);
            }
        });
    }
}

#[expect(clippy::too_many_arguments)]
fn render_inline_stream(
    ui: &mut egui::Ui,
    job: &mut LayoutJob,
    inlines: &[Inline],
    font_size: f32,
    bold: bool,
    italic: bool,
    strike: bool,
    text_color: egui::Color32,
    dark_mode: bool,
) {
    for item in inlines {
        match item {
            Inline::Link { label, url } => {
                if !job.is_empty() {
                    ui.label(std::mem::take(job));
                }
                let mut rich = egui::RichText::new(label).size(font_size);
                if bold {
                    rich = rich.strong();
                }
                if italic {
                    rich = rich.italics();
                }
                if strike {
                    rich = rich.strikethrough();
                }
                if url.starts_with("http://") || url.starts_with("https://") {
                    ui.hyperlink_to(rich, url);
                } else {
                    let link_color = EditorTheme::from_dark_mode(dark_mode).link;
                    ui.label(rich.color(link_color).underline())
                        .on_hover_text(url);
                }
            }
            Inline::Bold(children) if contains_link_or_break(children) => {
                render_inline_stream(
                    ui, job, children, font_size, true, italic, strike, text_color, dark_mode,
                );
            }
            Inline::Italic(children) if contains_link_or_break(children) => {
                render_inline_stream(
                    ui, job, children, font_size, bold, true, strike, text_color, dark_mode,
                );
            }
            Inline::Strikethrough(children) if contains_link_or_break(children) => {
                render_inline_stream(
                    ui, job, children, font_size, bold, italic, true, text_color, dark_mode,
                );
            }
            other => {
                append_inlines_to_job(
                    job,
                    std::slice::from_ref(other),
                    font_size,
                    bold,
                    italic,
                    strike,
                    text_color,
                    dark_mode,
                );
            }
        }
    }
}

#[expect(clippy::too_many_arguments)]
fn append_inlines_to_job(
    job: &mut LayoutJob,
    inlines: &[Inline],
    font_size: f32,
    bold: bool,
    italic: bool,
    strike: bool,
    base_color: egui::Color32,
    dark_mode: bool,
) {
    let theme = EditorTheme::from_dark_mode(dark_mode);
    let code_bg = theme.inline_code_bg;
    let code_fg = theme.inline_code_fg;

    for inline in inlines {
        match inline {
            Inline::Text(text) => {
                let mut fmt = egui::TextFormat {
                    font_id: egui::FontId::proportional(font_size),
                    color: base_color,
                    italics: italic,
                    ..Default::default()
                };
                if bold {
                    fmt.color = theme.bold_text;
                }
                if strike {
                    fmt.strikethrough = egui::Stroke::new(1.0_f32, base_color);
                }
                job.append(text, 0.0, fmt);
            }
            Inline::Code(code) => {
                let fmt = egui::TextFormat {
                    font_id: egui::FontId::monospace((font_size * 0.92).max(11.0)),
                    color: code_fg,
                    background: code_bg,
                    ..Default::default()
                };
                job.append(&format!(" {} ", code), 0.0, fmt);
            }
            Inline::Bold(children) => {
                append_inlines_to_job(
                    job, children, font_size, true, italic, strike, base_color, dark_mode,
                );
            }
            Inline::Italic(children) => {
                append_inlines_to_job(
                    job, children, font_size, bold, true, strike, base_color, dark_mode,
                );
            }
            Inline::Strikethrough(children) => {
                append_inlines_to_job(
                    job, children, font_size, bold, italic, true, base_color, dark_mode,
                );
            }
            Inline::Link { label, .. } => {
                let link_color = theme.link;
                let fmt = egui::TextFormat {
                    font_id: egui::FontId::proportional(font_size),
                    color: link_color,
                    underline: egui::Stroke::new(1.0_f32, link_color),
                    ..Default::default()
                };
                job.append(label, 0.0, fmt);
            }
            Inline::LineBreak => {
                job.append(
                    "\n",
                    0.0,
                    egui::TextFormat::simple(egui::FontId::proportional(font_size), base_color),
                );
            }
        }
    }
}

fn normalize_code_lang(lang: &str) -> &str {
    match lang.to_ascii_lowercase().as_str() {
        "rust" | "rs" => "rs",
        "python" | "py" => "py",
        "javascript" | "js" => "js",
        "typescript" | "ts" => "ts",
        "bash" | "sh" | "zsh" | "shell" => "sh",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "html" => "html",
        "css" => "css",
        "sql" => "sql",
        "xml" => "xml",
        "go" => "go",
        "c" => "c",
        "cpp" | "c++" => "cpp",
        "java" => "java",
        "markdown" | "md" => "md",
        _ => "txt",
    }
}
