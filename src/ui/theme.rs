use eframe::egui::Color32;

/// Centralized color palette for dark and light modes across all UI views.
#[derive(Debug, Clone, Copy)]
pub struct EditorTheme {
    pub toolbar_bg: Color32,
    pub gutter_bg: Color32,
    pub gutter_fg: Color32,
    pub match_bg: Color32,
    pub selected_row_bg: Color32,
    pub selected_col_bg: Color32,
    pub selected_header_bg: Color32,
    pub unselected_header_bg: Color32,
    pub rect_selection_fill: Color32,
    pub rect_selection_caret: Color32,
    pub half_space: Color32,
    pub full_space: Color32,
    pub tab_char: Color32,
    pub lf_eol: Color32,
    pub crlf_eol: Color32,
    pub invisible_char: Color32,
    pub link: Color32,
    pub active_accent: Color32,
    pub code_bg: Color32,
    pub code_border: Color32,
    pub inline_code_bg: Color32,
    pub inline_code_fg: Color32,
    pub blockquote_bg: Color32,
    pub blockquote_bar: Color32,
    pub bold_text: Color32,
}

impl EditorTheme {
    pub fn from_dark_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self {
                toolbar_bg: Color32::from_rgb(36, 39, 46),
                gutter_bg: Color32::from_rgb(30, 32, 38),
                gutter_fg: Color32::from_rgb(130, 140, 155),
                match_bg: Color32::from_rgb(110, 88, 25),
                selected_row_bg: Color32::from_rgba_unmultiplied(60, 120, 210, 55),
                selected_col_bg: Color32::from_rgba_unmultiplied(60, 120, 210, 55),
                selected_header_bg: Color32::from_rgb(52, 108, 192),
                unselected_header_bg: Color32::from_rgb(44, 48, 58),
                rect_selection_fill: Color32::from_rgba_unmultiplied(66, 150, 250, 95),
                rect_selection_caret: Color32::from_rgb(130, 195, 255),
                half_space: Color32::from_rgba_unmultiplied(150, 165, 190, 115),
                full_space: Color32::from_rgba_unmultiplied(245, 175, 70, 200),
                tab_char: Color32::from_rgba_unmultiplied(110, 185, 220, 150),
                lf_eol: Color32::from_rgba_unmultiplied(130, 150, 180, 130),
                crlf_eol: Color32::from_rgba_unmultiplied(175, 145, 230, 170),
                invisible_char: Color32::from_rgba_unmultiplied(245, 95, 160, 215),
                link: Color32::from_rgb(120, 180, 255),
                active_accent: Color32::from_rgb(100, 175, 255),
                code_bg: Color32::from_rgb(24, 26, 32),
                code_border: Color32::from_rgb(56, 60, 72),
                inline_code_bg: Color32::from_rgb(48, 52, 64),
                inline_code_fg: Color32::from_rgb(235, 180, 120),
                blockquote_bg: Color32::from_rgb(32, 36, 44),
                blockquote_bar: Color32::from_rgb(90, 145, 225),
                bold_text: Color32::from_rgb(245, 247, 252),
            }
        } else {
            Self {
                toolbar_bg: Color32::from_rgb(240, 242, 246),
                gutter_bg: Color32::from_rgb(240, 242, 246),
                gutter_fg: Color32::from_rgb(120, 128, 140),
                match_bg: Color32::from_rgb(255, 238, 150),
                selected_row_bg: Color32::from_rgba_unmultiplied(66, 140, 245, 45),
                selected_col_bg: Color32::from_rgba_unmultiplied(66, 140, 245, 45),
                selected_header_bg: Color32::from_rgb(66, 133, 244),
                unselected_header_bg: Color32::from_rgb(228, 232, 240),
                rect_selection_fill: Color32::from_rgba_unmultiplied(50, 130, 240, 80),
                rect_selection_caret: Color32::from_rgb(20, 95, 210),
                half_space: Color32::from_rgba_unmultiplied(120, 135, 160, 135),
                full_space: Color32::from_rgba_unmultiplied(215, 120, 15, 210),
                tab_char: Color32::from_rgba_unmultiplied(50, 135, 185, 165),
                lf_eol: Color32::from_rgba_unmultiplied(110, 130, 160, 150),
                crlf_eol: Color32::from_rgba_unmultiplied(125, 80, 195, 180),
                invisible_char: Color32::from_rgba_unmultiplied(210, 35, 110, 215),
                link: Color32::from_rgb(20, 100, 210),
                active_accent: Color32::from_rgb(30, 100, 210),
                code_bg: Color32::from_rgb(244, 246, 250),
                code_border: Color32::from_rgb(210, 216, 226),
                inline_code_bg: Color32::from_rgb(232, 236, 244),
                inline_code_fg: Color32::from_rgb(180, 50, 75),
                blockquote_bg: Color32::from_rgb(242, 245, 250),
                blockquote_bar: Color32::from_rgb(66, 133, 244),
                bold_text: Color32::from_rgb(18, 22, 30),
            }
        }
    }
}
