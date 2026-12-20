use eframe::egui;
use eframe::egui::text::{LayoutJob, LayoutSection};
use egui_extras::syntax_highlighting::{self, CodeTheme};

use crate::editor::search::SearchMatch;

pub struct HighlightOptions<'a> {
    pub language: &'a str,
    pub font_size: f32,
    pub dark_mode: bool,
    pub search_matches: &'a [SearchMatch],
    pub current_match: Option<usize>,
}

pub fn build_layout_job(
    ctx: &egui::Context,
    style: &egui::Style,
    text: &str,
    opts: &HighlightOptions<'_>,
) -> LayoutJob {
    let theme = if opts.dark_mode {
        CodeTheme::dark(opts.font_size)
    } else {
        CodeTheme::light(opts.font_size)
    };

    let mut job = syntax_highlighting::highlight(ctx, style, &theme, text, opts.language);
    // 行番号ガターと完全に縦位置を同期させるため折り返しなし
    job.wrap.max_width = f32::INFINITY;

    if !opts.search_matches.is_empty() {
        apply_search_highlights(&mut job, opts.search_matches, opts.current_match, opts.dark_mode);
    }

    job
}

/// 既存の LayoutJob の各セクションに対して検索一致箇所の背景色を重ねる
pub fn apply_search_highlights(
    job: &mut LayoutJob,
    matches: &[SearchMatch],
    current_match: Option<usize>,
    dark_mode: bool,
) {
    if matches.is_empty() {
        return;
    }

    let match_bg = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(180, 140, 30, 120)
    } else {
        egui::Color32::from_rgba_unmultiplied(255, 225, 90, 180)
    };
    let current_bg = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(235, 130, 30, 200)
    } else {
        egui::Color32::from_rgba_unmultiplied(255, 150, 50, 220)
    };

    let mut new_sections = Vec::with_capacity(job.sections.len() + matches.len() * 2);
    let mut match_idx = 0usize;

    for section in &job.sections {
        let mut cursor = section.byte_range.start;
        let sec_end = section.byte_range.end;

        while match_idx < matches.len() && matches[match_idx].byte_end <= cursor {
            match_idx += 1;
        }

        let mut scan_idx = match_idx;
        while scan_idx < matches.len() && matches[scan_idx].byte_start < sec_end {
            let m = &matches[scan_idx];
            let hl_start = cursor.max(m.byte_start);
            let hl_end = sec_end.min(m.byte_end);

            if hl_start > cursor {
                new_sections.push(LayoutSection {
                    leading_space: if cursor == section.byte_range.start {
                        section.leading_space
                    } else {
                        0.0
                    },
                    byte_range: cursor..hl_start,
                    format: section.format.clone(),
                });
            }

            if hl_end > hl_start {
                let mut fmt = section.format.clone();
                fmt.background = if Some(scan_idx) == current_match {
                    current_bg
                } else {
                    match_bg
                };
                new_sections.push(LayoutSection {
                    leading_space: if hl_start == section.byte_range.start {
                        section.leading_space
                    } else {
                        0.0
                    },
                    byte_range: hl_start..hl_end,
                    format: fmt,
                });
                cursor = hl_end;
            }

            if m.byte_end <= sec_end {
                scan_idx += 1;
            } else {
                break;
            }
        }

        if cursor < sec_end {
            new_sections.push(LayoutSection {
                leading_space: if cursor == section.byte_range.start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: cursor..sec_end,
                format: section.format.clone(),
            });
        }
    }

    job.sections = new_sections;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::search::find_matches;

    #[test]
    fn test_apply_search_highlights_splits_sections() {
        let text = "fn main() { println!(\"hello\"); }";
        let mut job = LayoutJob::single_section(text.to_owned(), egui::TextFormat::default());
        let matches = find_matches(text, "hello", true);
        assert_eq!(matches.len(), 1);

        apply_search_highlights(&mut job, &matches, Some(0), true);
        assert_eq!(job.sections.len(), 3);
        assert_eq!(job.sections[0].byte_range, 0..matches[0].byte_start);
        assert_eq!(
            job.sections[1].byte_range,
            matches[0].byte_start..matches[0].byte_end
        );
        assert_ne!(job.sections[1].format.background, egui::Color32::TRANSPARENT);
        assert_eq!(job.sections[2].byte_range, matches[0].byte_end..text.len());
    }
}
