/// 0-based (line, char column) coordinate within a text document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPos {
    pub line: usize,
    pub col: usize,
}

impl GridPos {
    pub const fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// Rectangular (column/box) selection defined by an anchor and an active corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectSelection {
    pub anchor: GridPos,
    pub active: GridPos,
}

impl RectSelection {
    pub const fn new(anchor: GridPos, active: GridPos) -> Self {
        Self { anchor, active }
    }

    pub fn start_line(self) -> usize {
        self.anchor.line.min(self.active.line)
    }

    pub fn end_line(self) -> usize {
        self.anchor.line.max(self.active.line)
    }

    pub fn start_col(self) -> usize {
        self.anchor.col.min(self.active.col)
    }

    pub fn end_col(self) -> usize {
        self.anchor.col.max(self.active.col)
    }

    pub fn line_count(self) -> usize {
        self.end_line() - self.start_line() + 1
    }

    pub fn col_width(self) -> usize {
        self.end_col() - self.start_col()
    }

    pub fn is_zero_width(self) -> bool {
        self.anchor.col == self.active.col
    }

    /// Collapses the horizontal span to a zero-width multi-line caret at `col`.
    pub fn collapse_to_col(&mut self, col: usize) {
        self.anchor.col = col;
        self.active.col = col;
    }
}

/// Converts a 0-based character index in `content` to a 0-based `GridPos`.
pub fn char_index_to_grid_pos(content: &str, char_index: usize) -> GridPos {
    let mut line = 0usize;
    let mut col = 0usize;
    for (idx, ch) in content.chars().enumerate() {
        if idx >= char_index {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 0;
        } else if ch != '\r' {
            col += 1;
        }
    }
    GridPos::new(line, col)
}

/// Converts a 0-based `GridPos` to a 0-based character index in `content`
/// (clamped to the target line's length and document bounds).
pub fn grid_pos_to_char_index(content: &str, pos: GridPos) -> usize {
    let mut line = 0usize;
    let mut col = 0usize;
    let mut char_idx = 0usize;

    for ch in content.chars() {
        if line == pos.line && col == pos.col {
            return char_idx;
        }
        if ch == '\n' {
            if line == pos.line {
                return char_idx;
            }
            line += 1;
            col = 0;
        } else if ch != '\r' {
            col += 1;
        }
        char_idx += 1;
    }

    char_idx
}

/// Extracts the text inside `rect`, joining lines with `\n`.
/// Lines shorter than `start_col` yield an empty string.
pub fn extract_text(content: &str, rect: RectSelection) -> String {
    let (lines, _) = split_lines_preserving_empty(content);
    let start_line = rect.start_line();
    if start_line >= lines.len() {
        return String::new();
    }
    let end_line = rect.end_line().min(lines.len() - 1);
    let start_col = rect.start_col();
    let end_col = rect.end_col();

    let mut out = Vec::with_capacity(end_line.saturating_sub(start_line) + 1);
    for line in &lines[start_line..=end_line] {
        let len = line.chars().count();
        if start_col >= len || start_col == end_col {
            out.push(String::new());
        } else {
            let b_start = char_to_byte_idx(line, start_col);
            let b_end = char_to_byte_idx(line, end_col.min(len));
            out.push(line[b_start..b_end].to_owned());
        }
    }

    out.join("\n")
}

/// Deletes the rectangular selection.
/// - If `start_col < end_col`, deletes `[start_col..end_col)` on every selected line and collapses
///   the selection to a zero-width vertical caret at `start_col`.
/// - If zero-width, deletes 1 character at `start_col` on every selected line (forward `Delete`).
pub fn delete_selection(content: &mut String, rect: &mut RectSelection) -> bool {
    let (mut lines, line_ending) = split_lines_preserving_empty(content);
    let start_line = rect.start_line();
    if start_line >= lines.len() {
        return false;
    }
    let end_line = rect.end_line().min(lines.len() - 1);
    let start_col = rect.start_col();
    let end_col = rect.end_col();
    let mut changed = false;

    let delete_end = if start_col < end_col {
        end_col
    } else {
        start_col + 1
    };

    for line in &mut lines[start_line..=end_line] {
        let len = line.chars().count();
        if start_col < len {
            let b_start = char_to_byte_idx(line, start_col);
            let b_end = char_to_byte_idx(line, delete_end.min(len));
            if b_end > b_start {
                line.replace_range(b_start..b_end, "");
                changed = true;
            }
        }
    }

    if start_col < end_col {
        rect.collapse_to_col(start_col);
    }

    if changed {
        *content = lines.join(line_ending);
    }
    changed
}

/// Handles `Backspace` with a rectangular selection:
/// - If non-zero width, deletes the selected rectangle.
/// - If zero-width and `start_col > 0`, deletes 1 character before `start_col` on each selected
///   line and moves the vertical caret left by 1 column.
pub fn backspace(content: &mut String, rect: &mut RectSelection) -> bool {
    if !rect.is_zero_width() {
        return delete_selection(content, rect);
    }

    let col = rect.start_col();
    if col == 0 {
        return false;
    }

    let (mut lines, line_ending) = split_lines_preserving_empty(content);
    let start_line = rect.start_line();
    if start_line >= lines.len() {
        return false;
    }
    let end_line = rect.end_line().min(lines.len() - 1);
    let target_col = col - 1;
    let mut changed = false;

    for line in &mut lines[start_line..=end_line] {
        let len = line.chars().count();
        if target_col < len {
            let b_start = char_to_byte_idx(line, target_col);
            let b_end = char_to_byte_idx(line, col);
            line.replace_range(b_start..b_end, "");
            changed = true;
        }
    }

    rect.collapse_to_col(target_col);

    if changed {
        *content = lines.join(line_ending);
    }
    changed
}

/// Inserts `text` into every selected line, replacing `[start_col..end_col)`.
/// Lines shorter than `start_col` are padded with spaces so columns remain aligned.
pub fn insert_text(content: &mut String, rect: &mut RectSelection, text: &str) -> bool {
    if text.is_empty() && rect.is_zero_width() {
        return false;
    }

    let (mut lines, line_ending) = split_lines_preserving_empty(content);
    let start_line = rect.start_line();
    if start_line >= lines.len() {
        return false;
    }
    let end_line = rect.end_line().min(lines.len() - 1);
    let start_col = rect.start_col();
    let end_col = rect.end_col();

    for line in &mut lines[start_line..=end_line] {
        replace_line_span(line, start_col, end_col, text);
    }

    let inserted_chars = text.chars().count();
    rect.collapse_to_col(start_col + inserted_chars);
    *content = lines.join(line_ending);
    true
}

/// Pastes `pasted` into a rectangular selection:
/// - Single-line paste: inserts the same text on every selected line.
/// - Multi-line paste: pastes line-by-line starting from `start_line`, extending downward
///   (and appending new lines if needed) when `pasted` has more lines than the selection.
pub fn paste_text(content: &mut String, rect: &mut RectSelection, pasted: &str) -> bool {
    let normalized_lines: Vec<&str> = pasted
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    if normalized_lines.len() <= 1 {
        let single = normalized_lines.first().copied().unwrap_or("");
        return insert_text(content, rect, single);
    }

    let (mut lines, line_ending) = split_lines_preserving_empty(content);
    let start_line = rect.start_line();
    let sel_end_line = rect.end_line();
    let start_col = rect.start_col();
    let end_col = rect.end_col();

    let needed_end_line = start_line + normalized_lines.len() - 1;
    let final_end_line = sel_end_line.max(needed_end_line);
    if final_end_line >= lines.len() {
        lines.resize(final_end_line + 1, String::new());
    }

    for (offset, line_idx) in (start_line..=final_end_line).enumerate() {
        let replacement = normalized_lines.get(offset).copied().unwrap_or("");
        replace_line_span(&mut lines[line_idx], start_col, end_col, replacement);
    }

    let last_pasted_len = normalized_lines
        .last()
        .map(|s| s.chars().count())
        .unwrap_or(0);
    rect.anchor = GridPos::new(start_line, start_col + last_pasted_len);
    rect.active = GridPos::new(needed_end_line, start_col + last_pasted_len);

    *content = lines.join(line_ending);
    true
}

fn replace_line_span(line: &mut String, start_col: usize, end_col: usize, replacement: &str) {
    let len = line.chars().count();
    if len < start_col {
        line.extend(std::iter::repeat_n(' ', start_col - len));
        line.push_str(replacement);
    } else {
        let b_start = char_to_byte_idx(line, start_col);
        let b_end = char_to_byte_idx(line, end_col.min(len));
        line.replace_range(b_start..b_end, replacement);
    }
}

fn split_lines_preserving_empty(content: &str) -> (Vec<String>, &'static str) {
    let line_ending = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let lines = content
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .collect();
    (lines, line_ending)
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_text_should_slice_rectangle_and_handle_short_lines_and_japanese() {
        let content = "あいうえお\n短\n12345";
        let rect = RectSelection::new(GridPos::new(0, 1), GridPos::new(2, 4));
        assert_eq!(extract_text(content, rect), "いうえ\n\n234");
    }

    #[test]
    fn delete_selection_should_remove_box_and_collapse_caret() {
        let mut content = "abcdef\n123456\nxyz789".to_owned();
        let mut rect = RectSelection::new(GridPos::new(0, 2), GridPos::new(2, 4));

        assert!(delete_selection(&mut content, &mut rect));
        assert_eq!(content, "abef\n1256\nxy89");
        assert!(rect.is_zero_width());
        assert_eq!(rect.start_col(), 2);

        // Zero-width Delete removes 1 char at col 2 on every selected line
        assert!(delete_selection(&mut content, &mut rect));
        assert_eq!(content, "abf\n126\nxy9");
    }

    #[test]
    fn backspace_should_delete_previous_char_when_zero_width() {
        let mut content = "foo\nbar\nbaz".to_owned();
        let mut rect = RectSelection::new(GridPos::new(0, 2), GridPos::new(2, 2));

        assert!(backspace(&mut content, &mut rect));
        assert_eq!(content, "fo\nbr\nbz");
        assert_eq!(rect.start_col(), 1);
    }

    #[test]
    fn insert_text_should_pad_short_lines_and_advance_column() {
        let mut content = "hello\nhi\nworld".to_owned();
        let mut rect = RectSelection::new(GridPos::new(0, 4), GridPos::new(2, 4));

        assert!(insert_text(&mut content, &mut rect, "★"));
        assert_eq!(content, "hell★o\nhi  ★\nworl★d");
        assert_eq!(rect.start_col(), 5);
        assert!(rect.is_zero_width());
    }

    #[test]
    fn paste_text_should_broadcast_single_line_and_align_multiline() {
        let mut content = "a = 1\nb = 2\nc = 3".to_owned();
        let mut rect = RectSelection::new(GridPos::new(0, 0), GridPos::new(2, 0));
        assert!(paste_text(&mut content, &mut rect, "let "));
        assert_eq!(content, "let a = 1\nlet b = 2\nlet c = 3");

        let mut content2 = "a\nb".to_owned();
        let mut rect2 = RectSelection::new(GridPos::new(0, 1), GridPos::new(1, 1));
        assert!(paste_text(&mut content2, &mut rect2, "1\n2\n3"));
        assert_eq!(content2, "a1\nb2\n 3");
    }

    #[test]
    fn operations_should_preserve_crlf_line_endings() {
        let mut content = "abc\r\ndef\r\n".to_owned();
        let mut rect = RectSelection::new(GridPos::new(0, 0), GridPos::new(1, 0));

        assert!(insert_text(&mut content, &mut rect, "// "));
        assert_eq!(content, "// abc\r\n// def\r\n");
    }

    #[test]
    fn grid_pos_and_char_index_should_round_trip_multibyte() {
        let content = "日本語\n\nRust";
        let pos = char_index_to_grid_pos(content, 6); // 'u' in "Rust"
        assert_eq!(pos, GridPos::new(2, 1));
        assert_eq!(grid_pos_to_char_index(content, pos), 6);
    }

    #[test]
    fn out_of_bounds_start_line_should_not_panic() {
        let mut content = "only one line".to_owned();
        let mut rect = RectSelection::new(GridPos::new(5, 0), GridPos::new(7, 3));

        assert_eq!(extract_text(&content, rect), "");
        assert!(!delete_selection(&mut content, &mut rect));
        assert!(!insert_text(&mut content, &mut rect, "x"));

        let mut caret = RectSelection::new(GridPos::new(5, 2), GridPos::new(7, 2));
        assert!(!backspace(&mut content, &mut caret));
        assert_eq!(content, "only one line");
    }
}
