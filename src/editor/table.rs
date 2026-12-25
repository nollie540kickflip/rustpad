/// Supported field delimiters for tabular documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delimiter {
    Comma,
    Tab,
}

impl Delimiter {
    pub fn as_char(self) -> char {
        match self {
            Self::Comma => ',',
            Self::Tab => '\t',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Comma => "CSV (,)",
            Self::Tab => "TSV (Tab)",
        }
    }

    pub fn from_language(lang: &str) -> Option<Self> {
        match lang {
            "csv" => Some(Self::Comma),
            "tsv" => Some(Self::Tab),
            _ => None,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Comma => Self::Tab,
            Self::Tab => Self::Comma,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Comma => "csv",
            Self::Tab => "tsv",
        }
    }

    pub fn format_name(self) -> &'static str {
        match self {
            Self::Comma => "CSV",
            Self::Tab => "TSV",
        }
    }
}

/// Line ending style preserved across parse/serialize round-trips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// Matching mode for a single column filter in table view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnFilterMode {
    #[default]
    Contains,
    Equals,
    NotContains,
    IsEmpty,
    IsNotEmpty,
}

impl ColumnFilterMode {
    pub const ALL: [Self; 5] = [
        Self::Contains,
        Self::Equals,
        Self::NotContains,
        Self::IsEmpty,
        Self::IsNotEmpty,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Contains => "含",
            Self::Equals => "=",
            Self::NotContains => "除",
            Self::IsEmpty => "空",
            Self::IsNotEmpty => "有",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Contains => "含む（部分一致）",
            Self::Equals => "完全一致",
            Self::NotContains => "含まない",
            Self::IsEmpty => "空セル",
            Self::IsNotEmpty => "非空セル",
        }
    }

    pub fn needs_query(self) -> bool {
        !matches!(self, Self::IsEmpty | Self::IsNotEmpty)
    }
}

/// Filter condition applied to a single column.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColumnFilter {
    pub query: String,
    pub mode: ColumnFilterMode,
}

impl ColumnFilter {
    pub fn is_active(&self) -> bool {
        !self.mode.needs_query() || !self.query.is_empty()
    }

    pub fn matches(&self, cell: &str, case_sensitive: bool) -> bool {
        if !self.is_active() {
            return true;
        }
        match self.mode {
            ColumnFilterMode::IsEmpty => cell.is_empty(),
            ColumnFilterMode::IsNotEmpty => !cell.is_empty(),
            ColumnFilterMode::Contains => {
                if case_sensitive {
                    cell.contains(&self.query)
                } else {
                    cell.to_lowercase().contains(&self.query.to_lowercase())
                }
            }
            ColumnFilterMode::Equals => {
                if case_sensitive {
                    cell == self.query
                } else {
                    cell.to_lowercase() == self.query.to_lowercase()
                }
            }
            ColumnFilterMode::NotContains => {
                if case_sensitive {
                    !cell.contains(&self.query)
                } else {
                    !cell.to_lowercase().contains(&self.query.to_lowercase())
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.mode = ColumnFilterMode::Contains;
    }
}

/// Per-document column filter state (AND-combined across active columns).
#[derive(Debug, Clone, Default)]
pub struct TableFilterState {
    pub visible: bool,
    pub case_sensitive: bool,
    pub columns: Vec<ColumnFilter>,
}

impl TableFilterState {
    pub fn ensure_len(&mut self, col_count: usize) {
        self.columns.resize_with(col_count, ColumnFilter::default);
    }

    pub fn has_active_filters(&self) -> bool {
        self.columns.iter().any(ColumnFilter::is_active)
    }

    pub fn active_filter_count(&self) -> usize {
        self.columns.iter().filter(|f| f.is_active()).count()
    }

    pub fn clear_all(&mut self) {
        for filter in &mut self.columns {
            filter.clear();
        }
    }

    pub fn remove_columns(&mut self, cols: &[usize]) {
        let valid = normalize_column_indices(cols, self.columns.len());
        for &col_idx in valid.iter().rev() {
            self.columns.remove(col_idx);
        }
    }

    pub fn insert_columns(&mut self, insert_at: usize, count: usize) {
        if count == 0 {
            return;
        }
        let pos = insert_at.min(self.columns.len());
        self.columns
            .splice(pos..pos, (0..count).map(|_| ColumnFilter::default()));
    }
}

/// Parsed representation of a CSV or TSV document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableData {
    pub delimiter: Delimiter,
    pub rows: Vec<Vec<String>>,
    pub column_count: usize,
    pub line_ending: LineEnding,
    pub has_trailing_newline: bool,
    pub has_bom: bool,
}

impl TableData {
    /// Parses RFC 4180-compatible CSV/TSV text while preserving line endings,
    /// trailing newline, and UTF-8 BOM metadata for clean round-trip serialization.
    pub fn parse(input: &str, delimiter: Delimiter) -> Self {
        let (has_bom, body) = match input.strip_prefix('\u{FEFF}') {
            Some(rest) => (true, rest),
            None => (false, input),
        };

        let line_ending = if body.contains("\r\n") {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };

        if body.is_empty() {
            return Self {
                delimiter,
                rows: Vec::new(),
                column_count: 0,
                line_ending,
                has_trailing_newline: false,
                has_bom,
            };
        }

        let delim_char = delimiter.as_char();
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut current_row: Vec<String> = Vec::new();
        let mut current_field = String::new();
        let mut in_quotes = false;
        let mut field_started = false;
        let mut has_trailing_newline = false;

        let mut chars = body.chars().peekable();
        while let Some(ch) = chars.next() {
            if in_quotes {
                if ch == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        current_field.push('"');
                    } else {
                        in_quotes = false;
                    }
                } else {
                    current_field.push(ch);
                }
                continue;
            }

            if ch == '"' && current_field.is_empty() {
                in_quotes = true;
                field_started = true;
            } else if ch == delim_char {
                current_row.push(std::mem::take(&mut current_field));
                field_started = true;
            } else if ch == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                current_row.push(std::mem::take(&mut current_field));
                rows.push(std::mem::take(&mut current_row));
                field_started = false;
                if chars.peek().is_none() {
                    has_trailing_newline = true;
                }
            } else if ch == '\n' {
                current_row.push(std::mem::take(&mut current_field));
                rows.push(std::mem::take(&mut current_row));
                field_started = false;
                if chars.peek().is_none() {
                    has_trailing_newline = true;
                }
            } else {
                current_field.push(ch);
                field_started = true;
            }
        }

        if field_started || !current_field.is_empty() || !current_row.is_empty() {
            current_row.push(current_field);
            rows.push(current_row);
        }

        let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);

        Self {
            delimiter,
            rows,
            column_count,
            line_ending,
            has_trailing_newline,
            has_bom,
        }
    }

    /// Serializes the table back into CSV/TSV text using the stored delimiter,
    /// line ending, trailing newline, and BOM settings.
    pub fn serialize(&self) -> String {
        self.serialize_with_delimiter(self.delimiter)
    }

    /// Serializes the table into CSV/TSV text using the specified delimiter while
    /// preserving line ending, trailing newline, and BOM settings.
    pub fn serialize_with_delimiter(&self, delimiter: Delimiter) -> String {
        let mut out = String::new();
        if self.has_bom {
            out.push('\u{FEFF}');
        }

        let delim_char = delimiter.as_char();
        let newline = self.line_ending.as_str();

        for (row_idx, row) in self.rows.iter().enumerate() {
            if row_idx > 0 {
                out.push_str(newline);
            }
            for (col_idx, cell) in row.iter().enumerate() {
                if col_idx > 0 {
                    out.push(delim_char);
                }
                write_escaped_field(&mut out, cell, delim_char);
            }
        }

        if self.has_trailing_newline && !self.rows.is_empty() {
            out.push_str(newline);
        }

        out
    }

    /// Returns the text of the cell at `(row, col)`, or an empty string if out of bounds.
    pub fn cell(&self, row: usize, col: usize) -> &str {
        self.rows
            .get(row)
            .and_then(|r| r.get(col))
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Updates the cell at `(row, col)` and returns `true` if the value changed.
    /// Automatically pads ragged rows up to `col`.
    pub fn set_cell(&mut self, row: usize, col: usize, value: String) -> bool {
        if row >= self.rows.len() {
            return false;
        }
        let target_row = &mut self.rows[row];
        if col < target_row.len() {
            if target_row[col] == value {
                return false;
            }
            target_row[col] = value;
        } else {
            if value.is_empty() {
                return false;
            }
            target_row.resize(col + 1, String::new());
            target_row[col] = value;
            if col + 1 > self.column_count {
                self.column_count = col + 1;
            }
        }
        true
    }

    /// Appends a new empty row matching the current column count (at least 1 column).
    pub fn add_row(&mut self) {
        let cols = self.column_count.max(1);
        self.rows.push(vec![String::new(); cols]);
        self.column_count = cols;
    }

    /// Removes the row at `row` if in bounds and returns `true` when deleted.
    pub fn delete_row(&mut self, row: usize) -> bool {
        if row >= self.rows.len() {
            return false;
        }
        self.rows.remove(row);
        self.recompute_column_count();
        true
    }

    /// Appends a new empty column to every row (creating a 1x1 table if currently empty).
    pub fn add_column(&mut self) {
        if self.rows.is_empty() {
            self.rows.push(vec![String::new()]);
            self.column_count = 1;
            return;
        }
        let new_cols = self.column_count + 1;
        for row in &mut self.rows {
            row.resize(new_cols, String::new());
        }
        self.column_count = new_cols;
    }

    pub fn recompute_column_count(&mut self) {
        self.column_count = self.rows.iter().map(Vec::len).max().unwrap_or(0);
    }

    /// Returns the 0-based row indices from `start_row..self.rows.len()` that satisfy
    /// all active column filters in `filter` (AND-combined).
    pub fn filtered_row_indices(
        &self,
        start_row: usize,
        filter: &TableFilterState,
    ) -> Vec<usize> {
        let active_filters: Vec<(usize, &ColumnFilter)> = filter
            .columns
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_active())
            .collect();

        if active_filters.is_empty() {
            return (start_row..self.rows.len()).collect();
        }

        (start_row..self.rows.len())
            .filter(|&row_idx| {
                active_filters
                    .iter()
                    .all(|&(col_idx, col_filter)| {
                        col_filter.matches(self.cell(row_idx, col_idx), filter.case_sensitive)
                    })
            })
            .collect()
    }

    /// Returns whether the cell at `(row, col)` matches `query`.
    pub fn cell_matches(&self, row: usize, col: usize, query: &str, case_sensitive: bool) -> bool {
        if query.is_empty() {
            return false;
        }
        let text = self.cell(row, col);
        if case_sensitive {
            text.contains(query)
        } else {
            text.to_lowercase().contains(&query.to_lowercase())
        }
    }

    /// Extracts the specified columns across all rows using the table's delimiter and line ending.
    pub fn extract_columns(&self, cols: &[usize]) -> String {
        let valid_cols = normalize_column_indices(cols, self.column_count);
        if valid_cols.is_empty() || self.rows.is_empty() {
            return String::new();
        }

        let delim_char = self.delimiter.as_char();
        let newline = self.line_ending.as_str();
        let mut out = String::new();

        for (row_idx, row) in self.rows.iter().enumerate() {
            if row_idx > 0 {
                out.push_str(newline);
            }
            for (pos, &col_idx) in valid_cols.iter().enumerate() {
                if pos > 0 {
                    out.push(delim_char);
                }
                let cell = row.get(col_idx).map(String::as_str).unwrap_or("");
                write_escaped_field(&mut out, cell, delim_char);
            }
        }

        out
    }

    /// Removes the specified columns from every row and returns `true` if any column was deleted.
    pub fn delete_columns(&mut self, cols: &[usize]) -> bool {
        let valid_cols = normalize_column_indices(cols, self.column_count);
        if valid_cols.is_empty() {
            return false;
        }

        for row in &mut self.rows {
            for &col_idx in valid_cols.iter().rev() {
                if col_idx < row.len() {
                    row.remove(col_idx);
                }
            }
        }

        self.recompute_column_count();
        true
    }

    /// Extracts and deletes the specified columns, returning the extracted text if non-empty.
    pub fn cut_columns(&mut self, cols: &[usize]) -> Option<String> {
        let valid_cols = normalize_column_indices(cols, self.column_count);
        if valid_cols.is_empty() {
            return None;
        }
        let extracted = self.extract_columns(&valid_cols);
        self.delete_columns(&valid_cols);
        Some(extracted)
    }

    /// Parses `text` with the current delimiter and inserts its columns at `insert_at`.
    /// Returns the number of inserted columns.
    pub fn insert_columns_from_text(&mut self, insert_at: usize, text: &str) -> usize {
        let parsed = Self::parse(text, self.delimiter);
        if parsed.rows.is_empty() || parsed.column_count == 0 {
            return 0;
        }

        let insert_cols = parsed.column_count;
        let pos = insert_at.min(self.column_count);

        if parsed.rows.len() > self.rows.len() {
            let base_cols = self.column_count;
            self.rows
                .resize_with(parsed.rows.len(), || vec![String::new(); base_cols]);
        }

        for (row_idx, row) in self.rows.iter_mut().enumerate() {
            if row.len() < pos {
                row.resize(pos, String::new());
            }
            let new_cells = (0..insert_cols).map(|c| {
                parsed
                    .rows
                    .get(row_idx)
                    .and_then(|r| r.get(c))
                    .cloned()
                    .unwrap_or_default()
            });
            row.splice(pos..pos, new_cells);
        }

        self.recompute_column_count();
        insert_cols
    }
}

/// Converts tabular text from one delimiter format (CSV/TSV) to another,
/// re-quoting fields as needed while preserving line endings, trailing newline, and BOM.
pub fn convert_text(input: &str, from: Delimiter, to: Delimiter) -> String {
    TableData::parse(input, from).serialize_with_delimiter(to)
}

/// Converts a 0-based column index to spreadsheet-style letters (`0 -> "A"`, `26 -> "AA"`).
pub fn column_letter(mut col_idx: usize) -> String {
    let mut chars = Vec::new();
    loop {
        let rem = (col_idx % 26) as u8;
        chars.push((b'A' + rem) as char);
        if col_idx < 26 {
            break;
        }
        col_idx = col_idx / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

fn normalize_column_indices(cols: &[usize], column_count: usize) -> Vec<usize> {
    let mut valid: Vec<usize> = cols
        .iter()
        .copied()
        .filter(|&c| c < column_count)
        .collect();
    valid.sort_unstable();
    valid.dedup();
    valid
}

/// Maps a byte offset in raw CSV/TSV content to the 0-based logical record (row) index,
/// ignoring newlines inside double-quoted fields.
pub fn logical_row_for_byte_offset(input: &str, byte_offset: usize, delimiter: Delimiter) -> usize {
    let body = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let bom_len = input.len() - body.len();
    let target = byte_offset.saturating_sub(bom_len).min(body.len());
    let delim_char = delimiter.as_char();

    let mut row = 0usize;
    let mut in_quotes = false;
    let mut field_is_empty = true;
    let mut iter = body.char_indices().peekable();

    while let Some((idx, ch)) = iter.next() {
        if idx >= target {
            break;
        }
        if in_quotes {
            if ch == '"' {
                if iter.peek().is_some_and(|&(_, next)| next == '"') {
                    iter.next();
                } else {
                    in_quotes = false;
                }
            }
            continue;
        }

        if ch == '"' && field_is_empty {
            in_quotes = true;
            field_is_empty = false;
        } else if ch == '\r' {
            if iter.peek().is_some_and(|&(_, next)| next == '\n') {
                iter.next();
            }
            row += 1;
            field_is_empty = true;
        } else if ch == '\n' {
            row += 1;
            field_is_empty = true;
        } else {
            field_is_empty = ch == delim_char;
        }
    }

    row
}

fn write_escaped_field(out: &mut String, cell: &str, delim_char: char) {
    let needs_quote = cell
        .chars()
        .any(|c| c == delim_char || c == '"' || c == '\n' || c == '\r');
    if !needs_quote {
        out.push_str(cell);
        return;
    }

    out.push('"');
    for ch in cell.chars() {
        if ch == '"' {
            out.push_str("\"\"");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_serialize_should_round_trip_basic_csv() {
        let input = "name,age,city\nAlice,30,Tokyo\nBob,25,Osaka\n";
        let table = TableData::parse(input, Delimiter::Comma);

        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.column_count, 3);
        assert_eq!(table.cell(0, 0), "name");
        assert_eq!(table.cell(2, 2), "Osaka");
        assert_eq!(table.serialize(), input);
    }

    #[test]
    fn parse_and_serialize_should_round_trip_tsv() {
        let input = "id\tタイトル\tメモ\n1\tRustpad\t軽量エディタ";
        let table = TableData::parse(input, Delimiter::Tab);

        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.column_count, 3);
        assert_eq!(table.cell(1, 1), "Rustpad");
        assert_eq!(table.cell(1, 2), "軽量エディタ");
        assert_eq!(table.serialize(), input);
    }

    #[test]
    fn parse_and_serialize_should_handle_quotes_escapes_and_multiline_cells() {
        let input = "col1,col2\n\"a,b\",\"say \"\"hi\"\"\"\n\"line1\nline2\",plain";
        let table = TableData::parse(input, Delimiter::Comma);

        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.cell(1, 0), "a,b");
        assert_eq!(table.cell(1, 1), "say \"hi\"");
        assert_eq!(table.cell(2, 0), "line1\nline2");
        assert_eq!(table.cell(2, 1), "plain");
        assert_eq!(table.serialize(), input);
    }

    #[test]
    fn parse_and_serialize_should_preserve_crlf_and_bom() {
        let input = "\u{FEFF}a,b\r\n1,2\r\n";
        let table = TableData::parse(input, Delimiter::Comma);

        assert!(table.has_bom);
        assert_eq!(table.line_ending, LineEnding::CrLf);
        assert!(table.has_trailing_newline);
        assert_eq!(table.serialize(), input);
    }

    #[test]
    fn set_cell_should_pad_ragged_rows_and_quote_when_needed() {
        let mut table = TableData::parse("a,b,c\n1", Delimiter::Comma);
        assert_eq!(table.column_count, 3);

        assert!(table.set_cell(1, 2, "x,y".to_owned()));
        assert_eq!(table.rows[1], vec!["1", "", "x,y"]);
        assert_eq!(table.serialize(), "a,b,c\n1,,\"x,y\"");
    }

    #[test]
    fn add_and_delete_rows_and_columns_should_maintain_consistency() {
        let mut table = TableData::parse("a,b\n1,2", Delimiter::Comma);
        table.add_row();
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[2], vec!["", ""]);

        table.add_column();
        assert_eq!(table.column_count, 3);
        assert_eq!(table.rows[0].len(), 3);
        assert_eq!(table.rows[2].len(), 3);

        assert!(table.delete_row(1));
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.cell(1, 0), "");
    }

    #[test]
    fn cell_matches_should_respect_case_sensitivity() {
        let table = TableData::parse("Name,Lang\nAlice,Rust\nBob,rust", Delimiter::Comma);

        assert!(table.cell_matches(1, 1, "rust", false));
        assert!(table.cell_matches(2, 1, "rust", false));
        assert!(table.cell_matches(1, 1, "Rust", true));
        assert!(!table.cell_matches(2, 1, "Rust", true));
    }

    #[test]
    fn logical_row_for_byte_offset_should_ignore_quoted_newlines() {
        let input = "a,b\n\"x\ny\",z\nlast,row";
        let last_offset = input.find("last").unwrap_or(0);
        assert_eq!(
            logical_row_for_byte_offset(input, last_offset, Delimiter::Comma),
            2
        );
    }

    #[test]
    fn column_letter_should_format_spreadsheet_labels() {
        assert_eq!(column_letter(0), "A");
        assert_eq!(column_letter(25), "Z");
        assert_eq!(column_letter(26), "AA");
        assert_eq!(column_letter(27), "AB");
    }

    #[test]
    fn extract_and_delete_columns_should_support_multiple_and_quoted_columns() {
        let mut table = TableData::parse(
            "id,name,note,price\n1,\"Alice, Jr.\",ok,100\n2,Bob,good,200",
            Delimiter::Comma,
        );

        let extracted = table.extract_columns(&[3, 1]);
        assert_eq!(extracted, "name,price\n\"Alice, Jr.\",100\nBob,200");

        assert!(table.delete_columns(&[1, 3]));
        assert_eq!(table.column_count, 2);
        assert_eq!(table.serialize(), "id,note\n1,ok\n2,good");
    }

    #[test]
    fn cut_and_insert_columns_should_move_column_cleanly() {
        let mut table = TableData::parse("a,b,c\n1,2,3\n4,5,6", Delimiter::Comma);
        let cut = table.cut_columns(&[2]).unwrap_or_default();
        assert_eq!(cut, "c\n3\n6");
        assert_eq!(table.serialize(), "a,b\n1,2\n4,5");

        let inserted = table.insert_columns_from_text(0, &cut);
        assert_eq!(inserted, 1);
        assert_eq!(table.serialize(), "c,a,b\n3,1,2\n6,4,5");
    }

    #[test]
    fn insert_columns_from_text_should_expand_rows_when_pasted_has_more_rows() {
        let mut table = TableData::parse("a\n1", Delimiter::Comma);
        let inserted = table.insert_columns_from_text(1, "b\n2\n3");
        assert_eq!(inserted, 1);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.serialize(), "a,b\n1,2\n,3");
    }

    #[test]
    fn convert_text_should_convert_between_csv_and_tsv_with_requoting() {
        let csv = "name,note,desc\n\"Alice, Jr.\",\"say \"\"hi\"\"\",\"line1\nline2\"\nBob,\"a\tb\",plain\n";
        let tsv = convert_text(csv, Delimiter::Comma, Delimiter::Tab);

        assert_eq!(
            tsv,
            "name\tnote\tdesc\nAlice, Jr.\t\"say \"\"hi\"\"\"\t\"line1\nline2\"\nBob\t\"a\tb\"\tplain\n"
        );

        let round_trip = convert_text(&tsv, Delimiter::Tab, Delimiter::Comma);
        assert_eq!(
            round_trip,
            "name,note,desc\n\"Alice, Jr.\",\"say \"\"hi\"\"\",\"line1\nline2\"\nBob,a\tb,plain\n"
        );
    }

    #[test]
    fn convert_text_should_preserve_bom_crlf_trailing_newline_and_japanese() {
        let csv = "\u{FEFF}名前,備考\r\n山田,\"東京, 日本\"\r\n";
        let tsv = convert_text(csv, Delimiter::Comma, Delimiter::Tab);
        assert_eq!(tsv, "\u{FEFF}名前\t備考\r\n山田\t東京, 日本\r\n");

        let back_to_csv = convert_text(&tsv, Delimiter::Tab, Delimiter::Comma);
        assert_eq!(back_to_csv, csv);
    }

    #[test]
    fn convert_text_should_handle_empty_input() {
        assert_eq!(convert_text("", Delimiter::Comma, Delimiter::Tab), "");
        assert_eq!(convert_text("", Delimiter::Tab, Delimiter::Comma), "");
    }

    #[test]
    fn column_filter_should_match_all_modes_and_case_sensitivity() {
        let contains = ColumnFilter {
            query: "rust".to_owned(),
            mode: ColumnFilterMode::Contains,
        };
        assert!(contains.matches("Rustpad", false));
        assert!(!contains.matches("Rustpad", true));

        let equals = ColumnFilter {
            query: "東京".to_owned(),
            mode: ColumnFilterMode::Equals,
        };
        assert!(equals.matches("東京", false));
        assert!(!equals.matches("東京都", false));

        let not_contains = ColumnFilter {
            query: "err".to_owned(),
            mode: ColumnFilterMode::NotContains,
        };
        assert!(not_contains.matches("INFO ok", false));
        assert!(!not_contains.matches("ERROR fail", false));
        assert!(not_contains.matches("ERROR fail", true));

        let is_empty = ColumnFilter {
            query: String::new(),
            mode: ColumnFilterMode::IsEmpty,
        };
        assert!(is_empty.is_active());
        assert!(is_empty.matches("", false));
        assert!(!is_empty.matches("x", false));

        let is_not_empty = ColumnFilter {
            query: String::new(),
            mode: ColumnFilterMode::IsNotEmpty,
        };
        assert!(is_not_empty.is_active());
        assert!(is_not_empty.matches("x", false));
        assert!(!is_not_empty.matches("", false));
    }

    #[test]
    fn filtered_row_indices_should_combine_multiple_columns_with_and_and_handle_ragged_rows() {
        let table = TableData::parse(
            "name,dept,status\nAlice,Sales,Open\nBob,Eng,Open\nCarol,Sales,Closed\nDave,Sales",
            Delimiter::Comma,
        );
        let mut filter = TableFilterState::default();
        filter.ensure_len(3);
        filter.columns[1] = ColumnFilter {
            query: "sales".to_owned(),
            mode: ColumnFilterMode::Equals,
        };
        filter.columns[2] = ColumnFilter {
            query: String::new(),
            mode: ColumnFilterMode::IsEmpty,
        };

        // Row 4 ("Dave,Sales") has missing 3rd column -> treated as empty string
        assert_eq!(table.filtered_row_indices(1, &filter), vec![4]);

        filter.columns[2] = ColumnFilter {
            query: "open".to_owned(),
            mode: ColumnFilterMode::Contains,
        };
        assert_eq!(table.filtered_row_indices(1, &filter), vec![1]);

        // Without header skip, row 0 is also evaluated (doesn't match dept == "sales")
        assert_eq!(table.filtered_row_indices(0, &filter), vec![1]);
    }

    #[test]
    fn table_filter_state_should_keep_alignment_on_column_remove_and_insert() {
        let mut filter = TableFilterState::default();
        filter.ensure_len(3);
        filter.columns[0].query = "a".to_owned();
        filter.columns[1].query = "b".to_owned();
        filter.columns[2].query = "c".to_owned();

        filter.remove_columns(&[1]);
        assert_eq!(filter.columns.len(), 2);
        assert_eq!(filter.columns[0].query, "a");
        assert_eq!(filter.columns[1].query, "c");

        filter.insert_columns(1, 2);
        assert_eq!(filter.columns.len(), 4);
        assert_eq!(filter.columns[0].query, "a");
        assert_eq!(filter.columns[1].query, "");
        assert_eq!(filter.columns[2].query, "");
        assert_eq!(filter.columns[3].query, "c");
    }
}
