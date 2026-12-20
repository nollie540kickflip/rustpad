use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui;

use crate::editor::mermaid::{
    EdgeStyle, FlowDirection, FlowchartDiagram, MermaidDiagram, NodeShape, SeqArrow,
    SequenceDiagram,
};

struct DiagramPalette {
    canvas_bg: egui::Color32,
    border: egui::Color32,
    node_fill: egui::Color32,
    node_stroke: egui::Color32,
    node_text: egui::Color32,
    edge_stroke: egui::Color32,
    edge_label_bg: egui::Color32,
    edge_label_text: egui::Color32,
    subgraph_fill: egui::Color32,
    subgraph_stroke: egui::Color32,
    lifeline: egui::Color32,
}

impl DiagramPalette {
    fn for_theme(dark_mode: bool) -> Self {
        if dark_mode {
            Self {
                canvas_bg: egui::Color32::from_rgb(24, 27, 34),
                border: egui::Color32::from_rgb(56, 62, 74),
                node_fill: egui::Color32::from_rgb(38, 46, 62),
                node_stroke: egui::Color32::from_rgb(100, 155, 235),
                node_text: egui::Color32::from_rgb(235, 240, 248),
                edge_stroke: egui::Color32::from_rgb(155, 170, 195),
                edge_label_bg: egui::Color32::from_rgb(32, 36, 46),
                edge_label_text: egui::Color32::from_rgb(215, 224, 238),
                subgraph_fill: egui::Color32::from_rgba_unmultiplied(65, 95, 145, 32),
                subgraph_stroke: egui::Color32::from_rgb(90, 125, 180),
                lifeline: egui::Color32::from_rgb(105, 115, 135),
            }
        } else {
            Self {
                canvas_bg: egui::Color32::from_rgb(249, 250, 253),
                border: egui::Color32::from_rgb(208, 214, 226),
                node_fill: egui::Color32::from_rgb(235, 243, 255),
                node_stroke: egui::Color32::from_rgb(55, 115, 215),
                node_text: egui::Color32::from_rgb(24, 30, 42),
                edge_stroke: egui::Color32::from_rgb(85, 98, 120),
                edge_label_bg: egui::Color32::from_rgb(255, 255, 255),
                edge_label_text: egui::Color32::from_rgb(45, 55, 72),
                subgraph_fill: egui::Color32::from_rgba_unmultiplied(70, 130, 230, 22),
                subgraph_stroke: egui::Color32::from_rgb(110, 150, 215),
                lifeline: egui::Color32::from_rgb(150, 160, 178),
            }
        }
    }
}

/// Renders a Mermaid block with a diagram/source toggle header.
pub fn render_mermaid_block(
    ui: &mut egui::Ui,
    source: &str,
    diagram: &MermaidDiagram,
    doc_id: u64,
    block_idx: usize,
    font_size: f32,
    dark_mode: bool,
) {
    let palette = DiagramPalette::for_theme(dark_mode);
    let toggle_id = egui::Id::new(("mermaid_show_source", doc_id, block_idx));
    let mut show_source = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(toggle_id))
        .unwrap_or(false);

    let (kind_label, is_supported) = match diagram {
        MermaidDiagram::Flowchart(_) => ("Mermaid (Flowchart)".to_owned(), true),
        MermaidDiagram::Sequence(_) => ("Mermaid (Sequence)".to_owned(), true),
        MermaidDiagram::Unsupported { kind } => (format!("Mermaid ({} — 未対応)", kind), false),
    };

    egui::Frame::NONE
        .fill(palette.canvas_bg)
        .stroke(egui::Stroke::new(1.0_f32, palette.border))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(kind_label)
                        .monospace()
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                if is_supported {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_text = if show_source {
                            "📊 図表示"
                        } else {
                            "📄 ソース"
                        };
                        if ui.small_button(btn_text).clicked() {
                            show_source = !show_source;
                            ui.ctx().data_mut(|d| d.insert_temp(toggle_id, show_source));
                        }
                    });
                }
            });
            ui.add_space(6.0);

            if !is_supported || show_source {
                egui::ScrollArea::horizontal()
                    .id_salt(("mermaid_src_scroll", doc_id, block_idx))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(source)
                                .monospace()
                                .size((font_size * 0.9).max(11.0)),
                        );
                    });
                return;
            }

            egui::ScrollArea::horizontal()
                .id_salt(("mermaid_canvas_scroll", doc_id, block_idx))
                .show(ui, |ui| match diagram {
                    MermaidDiagram::Flowchart(fc) => {
                        render_flowchart(ui, fc, font_size, &palette);
                    }
                    MermaidDiagram::Sequence(seq) => {
                        render_sequence(ui, seq, font_size, &palette);
                    }
                    MermaidDiagram::Unsupported { .. } => {}
                });
        });
}

fn render_flowchart(
    ui: &mut egui::Ui,
    fc: &FlowchartDiagram,
    font_size: f32,
    palette: &DiagramPalette,
) {
    if fc.nodes.is_empty() {
        ui.label("（ノードがありません）");
        return;
    }

    let diag_font = egui::FontId::proportional((font_size * 0.88).max(11.0));
    let edge_font = egui::FontId::proportional((font_size * 0.8).max(10.5));

    let node_count = fc.nodes.len();
    let id_to_idx: HashMap<&str, usize> = fc
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();

    // Assign layers via longest-path DAG relaxation with a cycle guard.
    let mut layers = vec![0usize; node_count];
    for _ in 0..node_count {
        let mut updated = false;
        for edge in &fc.edges {
            if let (Some(&u), Some(&v)) = (
                id_to_idx.get(edge.from.as_str()),
                id_to_idx.get(edge.to.as_str()),
            ) {
                if u != v && layers[v] <= layers[u] {
                    layers[v] = layers[u] + 1;
                    updated = true;
                }
            }
        }
        if !updated {
            break;
        }
    }

    let max_layer = layers.iter().copied().max().unwrap_or(0);
    let mut layer_groups: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
    for (idx, &layer) in layers.iter().enumerate() {
        layer_groups[layer].push(idx);
    }

    if matches!(
        fc.direction,
        FlowDirection::BottomTop | FlowDirection::RightLeft
    ) {
        layer_groups.reverse();
    }

    // Measure each node galley & size.
    let galleys: Vec<Arc<egui::Galley>> = fc
        .nodes
        .iter()
        .map(|n| layout_centered_multiline(ui, &n.label, diag_font.clone(), palette.node_text))
        .collect();

    let node_sizes: Vec<egui::Vec2> = fc
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let text_sz = galleys[i].size();
            match n.shape {
                NodeShape::Diamond => egui::vec2(
                    (text_sz.x * 1.55 + 32.0).max(86.0),
                    (text_sz.y * 1.65 + 26.0).max(56.0),
                ),
                NodeShape::Circle => {
                    let d = (text_sz.x.max(text_sz.y) + 28.0).max(58.0);
                    egui::vec2(d, d)
                }
                _ => egui::vec2((text_sz.x + 28.0).max(76.0), (text_sz.y + 18.0).max(34.0)),
            }
        })
        .collect();

    let horizontal = matches!(
        fc.direction,
        FlowDirection::LeftRight | FlowDirection::RightLeft
    );
    let primary_gap = if horizontal { 58.0_f32 } else { 46.0_f32 };
    let cross_gap = 28.0_f32;
    let margin = 24.0_f32;
    let subgraph_top_pad = if fc.subgraphs.is_empty() {
        0.0_f32
    } else {
        26.0_f32
    };

    // Compute per-layer primary depth and cross span.
    let mut layer_primary_sizes = Vec::with_capacity(layer_groups.len());
    let mut layer_cross_sizes = Vec::with_capacity(layer_groups.len());
    for group in &layer_groups {
        let mut max_p = 0.0_f32;
        let mut sum_c = 0.0_f32;
        for (pos, &idx) in group.iter().enumerate() {
            let sz = node_sizes[idx];
            if horizontal {
                max_p = max_p.max(sz.x);
                sum_c += sz.y;
            } else {
                max_p = max_p.max(sz.y);
                sum_c += sz.x;
            }
            if pos > 0 {
                sum_c += cross_gap;
            }
        }
        layer_primary_sizes.push(max_p);
        layer_cross_sizes.push(sum_c);
    }

    let max_cross = layer_cross_sizes
        .iter()
        .copied()
        .fold(0.0_f32, f32::max);
    let total_primary: f32 = layer_primary_sizes.iter().sum::<f32>()
        + primary_gap * layer_groups.len().saturating_sub(1) as f32;

    let canvas_size = if horizontal {
        egui::vec2(
            total_primary + margin * 2.0,
            max_cross + margin * 2.0 + subgraph_top_pad,
        )
    } else {
        egui::vec2(
            max_cross + margin * 2.0,
            total_primary + margin * 2.0 + subgraph_top_pad,
        )
    };

    let (response, painter) = ui.allocate_painter(canvas_size, egui::Sense::hover());
    let origin = response.rect.min;

    // Position nodes in screen coordinates.
    let mut node_rects = vec![egui::Rect::NOTHING; node_count];
    let mut p_cursor = margin + if horizontal { 0.0 } else { subgraph_top_pad };

    for (layer_idx, group) in layer_groups.iter().enumerate() {
        let p_size = layer_primary_sizes[layer_idx];
        let c_span = layer_cross_sizes[layer_idx];
        let mut c_cursor =
            margin + (max_cross - c_span) * 0.5 + if horizontal { subgraph_top_pad } else { 0.0 };

        for &idx in group {
            let sz = node_sizes[idx];
            let center = if horizontal {
                egui::pos2(origin.x + p_cursor + p_size * 0.5, origin.y + c_cursor + sz.y * 0.5)
            } else {
                egui::pos2(origin.x + c_cursor + sz.x * 0.5, origin.y + p_cursor + p_size * 0.5)
            };
            node_rects[idx] = egui::Rect::from_center_size(center, sz);
            c_cursor += if horizontal { sz.y } else { sz.x } + cross_gap;
        }
        p_cursor += p_size + primary_gap;
    }

    // 1. Draw subgraphs behind edges and nodes.
    for sg in &fc.subgraphs {
        let mut bbox: Option<egui::Rect> = None;
        for id in &sg.node_ids {
            if let Some(&idx) = id_to_idx.get(id.as_str()) {
                let r = node_rects[idx];
                bbox = Some(match bbox {
                    Some(existing) => existing.union(r),
                    None => r,
                });
            }
        }
        if let Some(rect) = bbox {
            let sg_rect = egui::Rect::from_min_max(
                egui::pos2(rect.min.x - 14.0, rect.min.y - 26.0),
                egui::pos2(rect.max.x + 14.0, rect.max.y + 12.0),
            );
            painter.rect(
                sg_rect,
                egui::CornerRadius::same(8),
                palette.subgraph_fill,
                egui::Stroke::new(1.2_f32, palette.subgraph_stroke),
                egui::StrokeKind::Outside,
            );
            painter.text(
                egui::pos2(sg_rect.min.x + 8.0, sg_rect.min.y + 5.0),
                egui::Align2::LEFT_TOP,
                &sg.title,
                edge_font.clone(),
                palette.subgraph_stroke,
            );
        }
    }

    // 2. Draw edges with clipped endpoints, arrowheads, and optional labels.
    for edge in &fc.edges {
        let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) else {
            continue;
        };
        if u == v {
            continue;
        }

        let from_rect = node_rects[u];
        let to_rect = node_rects[v];
        let start = clip_line_to_rect_border(from_rect, to_rect.center());
        let end = clip_line_to_rect_border(to_rect, from_rect.center());

        let stroke_width = match edge.style {
            EdgeStyle::ThickArrow => 2.6_f32,
            _ => 1.5_f32,
        };
        let stroke = egui::Stroke::new(stroke_width, palette.edge_stroke);

        match edge.style {
            EdgeStyle::DottedArrow => draw_dashed_line(&painter, start, end, stroke, 5.0, 4.0),
            _ => {
                painter.line_segment([start, end], stroke);
            }
        }

        if edge.style != EdgeStyle::SolidLine {
            draw_arrowhead(&painter, start, end, palette.edge_stroke, 8.5);
        }

        if let Some(label) = &edge.label {
            let mid = egui::pos2((start.x + end.x) * 0.5, (start.y + end.y) * 0.5);
            let label_galley =
                layout_centered_multiline(ui, label, edge_font.clone(), palette.edge_label_text);
            let pill_rect =
                egui::Rect::from_center_size(mid, label_galley.size() + egui::vec2(10.0, 4.0));
            painter.rect(
                pill_rect,
                egui::CornerRadius::same(4),
                palette.edge_label_bg,
                egui::Stroke::new(0.8_f32, palette.border),
                egui::StrokeKind::Outside,
            );
            painter.galley(
                pill_rect.center() - label_galley.size() * 0.5,
                label_galley,
                palette.edge_label_text,
            );
        }
    }

    // 3. Draw nodes on top.
    let node_stroke = egui::Stroke::new(1.5_f32, palette.node_stroke);
    for (idx, node) in fc.nodes.iter().enumerate() {
        let rect = node_rects[idx];
        match node.shape {
            NodeShape::Rect => {
                painter.rect(
                    rect,
                    egui::CornerRadius::same(3),
                    palette.node_fill,
                    node_stroke,
                    egui::StrokeKind::Outside,
                );
            }
            NodeShape::Rounded => {
                painter.rect(
                    rect,
                    egui::CornerRadius::same(10),
                    palette.node_fill,
                    node_stroke,
                    egui::StrokeKind::Outside,
                );
            }
            NodeShape::Stadium => {
                let radius = (rect.height() * 0.5).min(255.0) as u8;
                painter.rect(
                    rect,
                    egui::CornerRadius::same(radius),
                    palette.node_fill,
                    node_stroke,
                    egui::StrokeKind::Outside,
                );
            }
            NodeShape::Diamond => {
                let c = rect.center();
                let points = vec![
                    egui::pos2(c.x, rect.min.y),
                    egui::pos2(rect.max.x, c.y),
                    egui::pos2(c.x, rect.max.y),
                    egui::pos2(rect.min.x, c.y),
                ];
                painter.add(egui::Shape::convex_polygon(
                    points,
                    palette.node_fill,
                    node_stroke,
                ));
            }
            NodeShape::Circle => {
                painter.circle(
                    rect.center(),
                    rect.width().min(rect.height()) * 0.5,
                    palette.node_fill,
                    node_stroke,
                );
            }
        }

        let galley = Arc::clone(&galleys[idx]);
        let text_pos = rect.center() - galley.size() * 0.5;
        painter.galley(text_pos, galley, palette.node_text);
    }
}

fn render_sequence(
    ui: &mut egui::Ui,
    seq: &SequenceDiagram,
    font_size: f32,
    palette: &DiagramPalette,
) {
    if seq.participants.is_empty() {
        ui.label("（参加者がありません）");
        return;
    }

    let header_font = egui::FontId::proportional((font_size * 0.9).max(11.0));
    let msg_font = egui::FontId::proportional((font_size * 0.84).max(10.5));

    let p_count = seq.participants.len();
    let p_index: HashMap<&str, usize> = seq
        .participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();

    let header_galleys: Vec<Arc<egui::Galley>> = seq
        .participants
        .iter()
        .map(|p| {
            let text = if p.is_actor {
                format!("👤 {}", p.label)
            } else {
                p.label.clone()
            };
            layout_centered_multiline(ui, &text, header_font.clone(), palette.node_text)
        })
        .collect();

    let max_box_w = header_galleys
        .iter()
        .map(|g| g.size().x + 24.0)
        .fold(100.0_f32, f32::max);
    let box_h = header_galleys
        .iter()
        .map(|g| g.size().y + 14.0)
        .fold(32.0_f32, f32::max);

    let col_spacing = (max_box_w + 48.0).max(150.0);
    let margin_x = 24.0_f32;
    let margin_y = 18.0_f32;
    let msg_step_y = (font_size + 26.0).max(40.0);
    let lifeline_top_pad = 22.0_f32;
    let lifeline_bottom_pad = 20.0_f32;

    let messages_h = seq.messages.len().max(1) as f32 * msg_step_y;
    let total_w = margin_x * 2.0 + col_spacing * p_count.saturating_sub(1) as f32 + max_box_w + 40.0;
    let total_h = margin_y * 2.0 + box_h * 2.0 + lifeline_top_pad + messages_h + lifeline_bottom_pad;

    let (response, painter) = ui.allocate_painter(egui::vec2(total_w, total_h), egui::Sense::hover());
    let origin = response.rect.min;

    let col_x = |idx: usize| -> f32 { origin.x + margin_x + max_box_w * 0.5 + idx as f32 * col_spacing };
    let top_box_y = origin.y + margin_y;
    let lifeline_start_y = top_box_y + box_h;
    let lifeline_end_y = lifeline_start_y + lifeline_top_pad + messages_h + lifeline_bottom_pad;
    let bottom_box_y = lifeline_end_y;

    let box_stroke = egui::Stroke::new(1.5_f32, palette.node_stroke);
    let lifeline_stroke = egui::Stroke::new(1.2_f32, palette.lifeline);

    // 1. Draw lifelines & participant boxes (top and bottom).
    for (idx, p) in seq.participants.iter().enumerate() {
        let cx = col_x(idx);
        draw_dashed_line(
            &painter,
            egui::pos2(cx, lifeline_start_y),
            egui::pos2(cx, lifeline_end_y),
            lifeline_stroke,
            5.0,
            4.0,
        );

        let corner = if p.is_actor {
            egui::CornerRadius::same(14)
        } else {
            egui::CornerRadius::same(5)
        };

        for box_y in [top_box_y, bottom_box_y] {
            let rect = egui::Rect::from_center_size(
                egui::pos2(cx, box_y + box_h * 0.5),
                egui::vec2(max_box_w, box_h),
            );
            painter.rect(
                rect,
                corner,
                palette.node_fill,
                box_stroke,
                egui::StrokeKind::Outside,
            );
            let galley = Arc::clone(&header_galleys[idx]);
            painter.galley(rect.center() - galley.size() * 0.5, galley, palette.node_text);
        }
    }

    // 2. Draw messages.
    let msg_stroke = egui::Stroke::new(1.6_f32, palette.edge_stroke);
    for (msg_idx, msg) in seq.messages.iter().enumerate() {
        let (Some(&from_i), Some(&to_i)) = (
            p_index.get(msg.from.as_str()),
            p_index.get(msg.to.as_str()),
        ) else {
            continue;
        };
        let y = lifeline_start_y + lifeline_top_pad + (msg_idx as f32 + 0.5) * msg_step_y;
        let x1 = col_x(from_i);
        let x2 = col_x(to_i);

        if from_i == to_i {
            // Self-message loop to the right
            let loop_w = 34.0_f32;
            let loop_h = 18.0_f32;
            let p0 = egui::pos2(x1, y - loop_h * 0.4);
            let p1 = egui::pos2(x1 + loop_w, y - loop_h * 0.4);
            let p2 = egui::pos2(x1 + loop_w, y + loop_h * 0.6);
            let p3 = egui::pos2(x1, y + loop_h * 0.6);
            match msg.arrow {
                SeqArrow::DashedArrow => {
                    draw_dashed_line(&painter, p0, p1, msg_stroke, 5.0, 4.0);
                    draw_dashed_line(&painter, p1, p2, msg_stroke, 5.0, 4.0);
                    draw_dashed_line(&painter, p2, p3, msg_stroke, 5.0, 4.0);
                }
                SeqArrow::SolidArrow => {
                    painter.line_segment([p0, p1], msg_stroke);
                    painter.line_segment([p1, p2], msg_stroke);
                    painter.line_segment([p2, p3], msg_stroke);
                }
            }
            draw_arrowhead(&painter, p2, p3, palette.edge_stroke, 7.5);
            if !msg.label.is_empty() {
                painter.text(
                    egui::pos2(x1 + loop_w + 6.0, y),
                    egui::Align2::LEFT_CENTER,
                    &msg.label,
                    msg_font.clone(),
                    palette.edge_label_text,
                );
            }
        } else {
            let start = egui::pos2(x1, y);
            let end = egui::pos2(x2, y);
            match msg.arrow {
                SeqArrow::DashedArrow => draw_dashed_line(&painter, start, end, msg_stroke, 6.0, 4.0),
                SeqArrow::SolidArrow => {
                    painter.line_segment([start, end], msg_stroke);
                }
            }
            draw_arrowhead(&painter, start, end, palette.edge_stroke, 8.0);
            if !msg.label.is_empty() {
                let mid_x = (x1 + x2) * 0.5;
                painter.text(
                    egui::pos2(mid_x, y - 6.0),
                    egui::Align2::CENTER_BOTTOM,
                    &msg.label,
                    msg_font.clone(),
                    palette.edge_label_text,
                );
            }
        }
    }
}

fn layout_centered_multiline(
    ui: &egui::Ui,
    text: &str,
    font_id: egui::FontId,
    color: egui::Color32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font_id, color),
    );
    job.halign = egui::Align::Center;
    ui.fonts(|f| f.layout_job(job))
}

fn clip_line_to_rect_border(rect: egui::Rect, target: egui::Pos2) -> egui::Pos2 {
    let center = rect.center();
    let delta = target - center;
    if delta.length_sq() < 1e-4 {
        return center;
    }
    let half_w = rect.width() * 0.5;
    let half_h = rect.height() * 0.5;

    let tx = if delta.x.abs() > 1e-4 {
        half_w / delta.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if delta.y.abs() > 1e-4 {
        half_h / delta.y.abs()
    } else {
        f32::INFINITY
    };
    let t = tx.min(ty).min(1.0);
    center + delta * t
}

fn draw_arrowhead(
    painter: &egui::Painter,
    from: egui::Pos2,
    tip: egui::Pos2,
    color: egui::Color32,
    size: f32,
) {
    let dir = (tip - from).normalized();
    if dir.length_sq() < 1e-4 {
        return;
    }
    let perp = egui::vec2(-dir.y, dir.x);
    let base = tip - dir * size;
    let left = base + perp * (size * 0.48);
    let right = base - perp * (size * 0.48);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, left, right],
        color,
        egui::Stroke::NONE,
    ));
}

fn draw_dashed_line(
    painter: &egui::Painter,
    start: egui::Pos2,
    end: egui::Pos2,
    stroke: egui::Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let delta = end - start;
    let total = delta.length();
    if total < 1e-3 {
        return;
    }
    let dir = delta / total;
    let step = dash_len + gap_len;
    let mut dist = 0.0_f32;
    while dist < total {
        let seg_end = (dist + dash_len).min(total);
        painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
        dist += step;
    }
}
