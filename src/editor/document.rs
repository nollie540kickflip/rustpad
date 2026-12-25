use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::editor::encoding::{
    convert_line_endings, decode_bytes, detect_encoding, detect_line_ending, encode_text,
    LineEndingKind, TextEncoding,
};
use crate::editor::large_file::{is_large_content, LineIndex, LogFilterState};
use crate::editor::markdown::{parse_markdown, MarkdownBlock};
use crate::editor::rect_selection::RectSelection;
use crate::editor::table::{convert_text, Delimiter, TableData, TableFilterState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Text,
    Table,
    LargeFile,
}

#[derive(Debug, Clone)]
pub struct SaveOutcome {
    pub path: PathBuf,
    pub had_unmappable: bool,
}

#[derive(Debug, Clone)]
pub struct TableViewState {
    pub delimiter: Delimiter,
    pub has_header: bool,
    pub cache: Option<TableData>,
    pub filter: TableFilterState,
    filtered_rows_cache: Option<Vec<usize>>,
    pub active_cell: Option<(usize, usize)>,
    pub selected_columns: Vec<usize>,
    pub column_selection_anchor: Option<usize>,
}

impl TableViewState {
    pub fn new(delimiter: Delimiter) -> Self {
        Self {
            delimiter,
            has_header: true,
            cache: None,
            filter: TableFilterState::default(),
            filtered_rows_cache: None,
            active_cell: None,
            selected_columns: Vec::new(),
            column_selection_anchor: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MarkdownPreviewState {
    pub enabled: bool,
    pub cache: Option<Vec<MarkdownBlock>>,
}

#[derive(Debug, Clone, Default)]
pub struct LargeFileViewState {
    pub line_index: Option<LineIndex>,
    pub log_filter: LogFilterState,
    pub selected_line: Option<usize>,
    pub pending_scroll_to_line: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub content: String,
    pub saved_content: String,
    saved_content_synced: bool,
    pub encoding: TextEncoding,
    saved_encoding: TextEncoding,
    pub line_ending: LineEndingKind,
    pub line_ending_mixed: bool,
    cached_line_count: usize,
    pub language: String,
    pub cursor_char_index: usize,
    pub view_mode: ViewMode,
    pub rect_selection: Option<RectSelection>,
    pub rect_dragging: bool,
    pub table: TableViewState,
    pub markdown: MarkdownPreviewState,
    pub large_file: LargeFileViewState,
}

impl Document {
    pub fn new_untitled(id: u64) -> Self {
        Self {
            id,
            path: None,
            content: String::new(),
            saved_content: String::new(),
            saved_content_synced: true,
            encoding: TextEncoding::Utf8,
            saved_encoding: TextEncoding::Utf8,
            line_ending: LineEndingKind::Lf,
            line_ending_mixed: false,
            cached_line_count: 1,
            language: "txt".to_owned(),
            cursor_char_index: 0,
            view_mode: ViewMode::Text,
            rect_selection: None,
            rect_dragging: false,
            table: TableViewState::new(Delimiter::Comma),
            markdown: MarkdownPreviewState::default(),
            large_file: LargeFileViewState::default(),
        }
    }

    pub fn from_file(id: u64, path: PathBuf) -> io::Result<Self> {
        let bytes = fs::read(&path)?;
        let encoding = detect_encoding(&bytes);
        let (content, _) = decode_bytes(&bytes, encoding);
        Ok(Self::from_parts_with_encoding(
            id,
            Some(path),
            content,
            encoding,
        ))
    }

    #[cfg(test)]
    pub fn from_parts(id: u64, path: Option<PathBuf>, content: String) -> Self {
        Self::from_parts_with_encoding(id, path, content, TextEncoding::Utf8)
    }

    pub fn from_parts_with_encoding(
        id: u64,
        path: Option<PathBuf>,
        content: String,
        encoding: TextEncoding,
    ) -> Self {
        let language = detect_language(path.as_deref());
        let is_large = is_large_content(&content);
        let (line_ending, line_ending_mixed) = detect_line_ending(&content);

        let (
            view_mode,
            table_delimiter,
            markdown_preview,
            saved_content,
            saved_content_synced,
            line_index_cache,
            cached_line_count,
        ) = if is_large {
            let delim = Delimiter::from_language(&language).unwrap_or(Delimiter::Comma);
            let index = LineIndex::build(&content);
            let lines = index.line_count();
            (
                ViewMode::LargeFile,
                delim,
                false,
                String::new(),
                false,
                Some(index),
                lines,
            )
        } else {
            let (mode, delim) = match Delimiter::from_language(&language) {
                Some(d) => (ViewMode::Table, d),
                None => (ViewMode::Text, Delimiter::Comma),
            };
            let lines = count_lines(&content);
            (
                mode,
                delim,
                language == "md",
                content.clone(),
                true,
                None,
                lines,
            )
        };

        Self {
            id,
            path,
            saved_content,
            saved_content_synced,
            encoding,
            saved_encoding: encoding,
            line_ending,
            line_ending_mixed,
            cached_line_count,
            content,
            language,
            cursor_char_index: 0,
            view_mode,
            rect_selection: None,
            rect_dragging: false,
            table: TableViewState::new(table_delimiter),
            markdown: MarkdownPreviewState {
                enabled: markdown_preview,
                cache: None,
            },
            large_file: LargeFileViewState {
                line_index: line_index_cache,
                ..LargeFileViewState::default()
            },
        }
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "無題".to_owned())
    }

    pub fn is_dirty(&self) -> bool {
        if self.encoding != self.saved_encoding {
            return true;
        }
        if !self.saved_content_synced {
            return false;
        }
        self.content != self.saved_content
    }

    pub fn is_empty_untitled(&self) -> bool {
        self.path.is_none()
            && self.content.is_empty()
            && self.saved_content.is_empty()
            && self.encoding == self.saved_encoding
    }

    pub fn save_to_path(&mut self, path: PathBuf) -> io::Result<SaveOutcome> {
        let (bytes, had_unmappable) = encode_text(&self.content, self.encoding);
        fs::write(&path, &bytes)?;
        self.language = detect_language(Some(&path));
        if let Some(delim) = Delimiter::from_language(&self.language) {
            if self.table.delimiter != delim {
                self.table.delimiter = delim;
                self.table.cache = None;
                self.table.filtered_rows_cache = None;
            }
        }
        self.path = Some(path.clone());
        self.saved_encoding = self.encoding;
        if self.saved_content_synced {
            self.saved_content = self.content.clone();
        }
        Ok(SaveOutcome {
            path,
            had_unmappable,
        })
    }

    pub fn save(&mut self) -> io::Result<Option<SaveOutcome>> {
        if let Some(path) = self.path.clone() {
            let (bytes, had_unmappable) = encode_text(&self.content, self.encoding);
            fs::write(&path, &bytes)?;
            self.saved_encoding = self.encoding;
            if self.saved_content_synced {
                self.saved_content = self.content.clone();
            }
            Ok(Some(SaveOutcome {
                path,
                had_unmappable,
            }))
        } else {
            Ok(None)
        }
    }

    /// Changes the target encoding used on next save, marking the document dirty if changed.
    pub fn set_encoding(&mut self, encoding: TextEncoding) -> bool {
        if self.encoding == encoding {
            return false;
        }
        self.encoding = encoding;
        true
    }

    /// Reloads the file from disk using `encoding`.
    /// Returns `Ok(Some(had_decode_errors))` if reloaded, or `Ok(None)` if no file path is set.
    pub fn reopen_with_encoding(&mut self, encoding: TextEncoding) -> io::Result<Option<bool>> {
        let Some(path) = self.path.clone() else {
            return Ok(None);
        };
        let bytes = fs::read(&path)?;
        let (content, had_errors) = decode_bytes(&bytes, encoding);
        let reloaded = Self::from_parts_with_encoding(self.id, Some(path), content, encoding);
        *self = reloaded;
        Ok(Some(had_errors))
    }

    /// Converts all line endings in the document to `target`.
    /// Returns `false` if in read-only large-file mode or already uniformly `target`.
    pub fn convert_line_ending(&mut self, target: LineEndingKind) -> bool {
        if self.view_mode == ViewMode::LargeFile {
            return false;
        }
        if !self.line_ending_mixed && self.line_ending == target {
            return false;
        }
        if !self.saved_content_synced {
            self.saved_content = self.content.clone();
            self.saved_content_synced = true;
        }
        self.content = convert_line_endings(&self.content, target);
        self.line_ending = target;
        self.line_ending_mixed = false;
        self.table.cache = None;
        self.table.filtered_rows_cache = None;
        self.markdown.cache = None;
        self.large_file.line_index = None;
        self.cached_line_count = count_lines(&self.content);
        self.clear_rect_selection();
        self.table.active_cell = None;
        true
    }

    pub fn language_label(&self) -> &'static str {
        language_display_name(&self.language)
    }

    pub fn line_count(&self) -> usize {
        self.cached_line_count
    }

    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        cursor_line_col(&self.content, self.cursor_char_index)
    }

    pub fn ensure_table_cache(&mut self) -> &mut TableData {
        if self
            .table
            .cache
            .as_ref()
            .is_some_and(|cache| cache.delimiter != self.table.delimiter)
        {
            self.table.cache = None;
        }
        let content = &self.content;
        let delimiter = self.table.delimiter;
        self.table
            .cache
            .get_or_insert_with(|| TableData::parse(content, delimiter))
    }

    pub fn sync_content_from_table(&mut self) {
        if let Some(table) = &self.table.cache {
            self.content = table.serialize();
            self.table.filtered_rows_cache = None;
            self.markdown.cache = None;
            self.large_file.line_index = None;
            self.cached_line_count = count_lines(&self.content);
        }
    }

    pub fn ensure_markdown_cache(&mut self) -> &[MarkdownBlock] {
        let content = &self.content;
        self.markdown
            .cache
            .get_or_insert_with(|| parse_markdown(content))
            .as_slice()
    }

    pub fn invalidate_content_caches(&mut self) {
        self.table.cache = None;
        self.table.filtered_rows_cache = None;
        self.markdown.cache = None;
        self.large_file.line_index = None;
        self.cached_line_count = count_lines(&self.content);
        let (le, mixed) = detect_line_ending(&self.content);
        self.line_ending = le;
        self.line_ending_mixed = mixed;
    }

    pub fn invalidate_table_filter_cache(&mut self) {
        self.table.filtered_rows_cache = None;
    }

    pub fn ensure_line_index(&mut self) -> &LineIndex {
        let content = &self.content;
        let index = self
            .large_file
            .line_index
            .get_or_insert_with(|| LineIndex::build(content));
        self.cached_line_count = index.line_count();
        index
    }

    pub fn toggle_markdown_preview(&mut self) {
        self.markdown.enabled = !self.markdown.enabled;
    }

    pub fn set_view_mode(&mut self, mode: ViewMode) {
        self.view_mode = mode;
        match mode {
            ViewMode::Table => {
                if !self.saved_content_synced {
                    self.saved_content = self.content.clone();
                    self.saved_content_synced = true;
                }
                self.clear_rect_selection();
                self.ensure_table_cache();
            }
            ViewMode::Text => {
                if !self.saved_content_synced {
                    self.saved_content = self.content.clone();
                    self.saved_content_synced = true;
                }
                self.clear_column_selection();
            }
            ViewMode::LargeFile => {
                self.clear_rect_selection();
                self.clear_column_selection();
                self.ensure_line_index();
            }
        }
    }

    pub fn clear_rect_selection(&mut self) {
        self.rect_selection = None;
        self.rect_dragging = false;
    }

    pub fn clear_column_selection(&mut self) {
        self.table.selected_columns.clear();
        self.table.column_selection_anchor = None;
    }

    pub fn select_column_single(&mut self, col: usize) {
        self.table.selected_columns.clear();
        self.table.selected_columns.push(col);
        self.table.column_selection_anchor = Some(col);
    }

    pub fn select_column_range(&mut self, col: usize) {
        let anchor = self.table.column_selection_anchor.unwrap_or(col);
        let start = anchor.min(col);
        let end = anchor.max(col);
        self.table.selected_columns = (start..=end).collect();
        self.table.column_selection_anchor = Some(anchor);
    }

    pub fn toggle_column_selection(&mut self, col: usize) {
        if let Some(pos) = self.table.selected_columns.iter().position(|&c| c == col) {
            self.table.selected_columns.remove(pos);
        } else {
            self.table.selected_columns.push(col);
            self.table.selected_columns.sort_unstable();
        }
        self.table.column_selection_anchor = Some(col);
    }

    pub fn clamp_column_selection(&mut self, max_cols: usize) {
        self.table.selected_columns.retain(|&c| c < max_cols);
        if let Some(anchor) = self.table.column_selection_anchor {
            if anchor >= max_cols {
                self.table.column_selection_anchor = self.table.selected_columns.last().copied();
            }
        }
    }

    pub fn toggle_view_mode(&mut self) {
        let next = match self.view_mode {
            ViewMode::Text => ViewMode::Table,
            ViewMode::Table | ViewMode::LargeFile => ViewMode::Text,
        };
        self.set_view_mode(next);
    }

    pub fn set_table_delimiter(&mut self, delimiter: Delimiter) {
        if self.table.delimiter != delimiter {
            self.table.delimiter = delimiter;
            self.table.cache = None;
            self.table.filter.clear_all();
            self.table.filtered_rows_cache = None;
            self.table.active_cell = None;
            self.clear_column_selection();
        }
    }

    /// Converts the document's content in-place from `from` delimiter format to `to`.
    /// Returns `false` if the document is in read-only large-file mode or `from == to`.
    pub fn convert_delimiter_in_place(&mut self, from: Delimiter, to: Delimiter) -> bool {
        if self.view_mode == ViewMode::LargeFile || from == to {
            return false;
        }
        if !self.saved_content_synced {
            self.saved_content = self.content.clone();
            self.saved_content_synced = true;
        }

        let mut table = match self.table.cache.take() {
            Some(cached) if cached.delimiter == from => cached,
            _ => TableData::parse(&self.content, from),
        };
        table.delimiter = to;

        self.table.delimiter = to;
        self.language = to.extension().to_owned();
        self.table.cache = Some(table);
        self.sync_content_from_table();
        self.table.active_cell = None;
        self.clear_rect_selection();
        self.clear_column_selection();
        true
    }

    /// Produces converted CSV/TSV text without modifying the document.
    pub fn export_converted_text(&self, from: Delimiter, to: Delimiter) -> String {
        if let Some(cached) = self.table.cache.as_ref().filter(|t| t.delimiter == from) {
            cached.serialize_with_delimiter(to)
        } else {
            convert_text(&self.content, from, to)
        }
    }

    pub fn table_dimensions(&self) -> Option<(usize, usize)> {
        self.table
            .cache
            .as_ref()
            .map(|t| (t.rows.len(), t.column_count))
    }

    /// Ensures the cached list of filtered body row indices is up to date.
    /// Returns `None` when no column filters are active.
    pub fn ensure_table_filtered_rows(&mut self) -> Option<&[usize]> {
        if !self.table.filter.has_active_filters() {
            self.table.filtered_rows_cache = None;
            return None;
        }
        if self.table.filtered_rows_cache.is_none() {
            self.ensure_table_cache();
            if let Some(table) = self.table.cache.as_ref() {
                let start_row = usize::from(self.table.has_header && !table.rows.is_empty());
                self.table.filtered_rows_cache =
                    Some(table.filtered_row_indices(start_row, &self.table.filter));
            }
        }
        self.table.filtered_rows_cache.as_deref()
    }

    /// Returns `(matched_body_rows, total_body_rows)` when column filters are active.
    pub fn table_filtered_body_count(&self) -> Option<(usize, usize)> {
        if !self.table.filter.has_active_filters() {
            return None;
        }
        let table = self.table.cache.as_ref()?;
        let start_row = usize::from(self.table.has_header && !table.rows.is_empty());
        let total = table.rows.len().saturating_sub(start_row);
        let matched = if let Some(cached) = self.table.filtered_rows_cache.as_ref() {
            cached.len()
        } else {
            table
                .filtered_row_indices(start_row, &self.table.filter)
                .len()
        };
        Some((matched, total))
    }
}

#[derive(Debug)]
pub struct TabManager {
    pub tabs: Vec<Document>,
    pub active: usize,
    next_id: u64,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            tabs: vec![Document::new_untitled(1)],
            active: 0,
            next_id: 2,
        }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn active_doc(&self) -> &Document {
        &self.tabs[self.active]
    }

    pub fn active_doc_mut(&mut self) -> &mut Document {
        &mut self.tabs[self.active]
    }

    pub fn new_tab(&mut self) -> usize {
        let id = self.alloc_id();
        self.tabs.push(Document::new_untitled(id));
        self.active = self.tabs.len() - 1;
        self.active
    }

    pub fn open_file(&mut self, path: PathBuf) -> io::Result<usize> {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|doc| doc.path.as_ref() == Some(&path))
        {
            self.active = existing_idx;
            return Ok(existing_idx);
        }

        let id = self.alloc_id();
        let doc = Document::from_file(id, path)?;

        if self.tabs.len() == 1 && self.tabs[0].is_empty_untitled() {
            self.tabs[0] = doc;
            self.active = 0;
        } else {
            self.tabs.push(doc);
            self.active = self.tabs.len() - 1;
        }
        Ok(self.active)
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let id = self.alloc_id();
            self.tabs.push(Document::new_untitled(id));
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
    }

    pub fn has_any_dirty(&self) -> bool {
        self.tabs.iter().any(Document::is_dirty)
    }
}

pub fn detect_language(path: Option<&Path>) -> String {
    let ext = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    match ext.as_deref() {
        Some("rs") => "rs",
        Some("py") => "py",
        Some("js" | "mjs" | "cjs") => "js",
        Some("ts" | "mts" | "cts") => "ts",
        Some("jsx") => "jsx",
        Some("tsx") => "tsx",
        Some("json") => "json",
        Some("toml") => "toml",
        Some("yaml" | "yml") => "yaml",
        Some("md" | "markdown") => "md",
        Some("html" | "htm") => "html",
        Some("css") => "css",
        Some("c" | "h") => "c",
        Some("cpp" | "cc" | "cxx" | "hpp") => "cpp",
        Some("go") => "go",
        Some("java") => "java",
        Some("sh" | "bash" | "zsh") => "sh",
        Some("sql") => "sql",
        Some("xml") => "xml",
        Some("csv") => "csv",
        Some("tsv") => "tsv",
        Some("log") => "log",
        _ => "txt",
    }
    .to_owned()
}

pub fn language_display_name(ext: &str) -> &'static str {
    match ext {
        "rs" => "Rust",
        "py" => "Python",
        "js" => "JavaScript",
        "ts" => "TypeScript",
        "jsx" => "JSX",
        "tsx" => "TSX",
        "json" => "JSON",
        "toml" => "TOML",
        "yaml" => "YAML",
        "md" => "Markdown",
        "html" => "HTML",
        "css" => "CSS",
        "c" => "C",
        "cpp" => "C++",
        "go" => "Go",
        "java" => "Java",
        "sh" => "Shell",
        "sql" => "SQL",
        "xml" => "XML",
        "csv" => "CSV",
        "tsv" => "TSV",
        "log" => "Log",
        _ => "Plain Text",
    }
}

/// Builds a default file name with the target delimiter's extension (`.csv` / `.tsv`).
pub fn suggested_export_file_name(path: Option<&Path>, target: Delimiter) -> String {
    let ext = target.extension();
    let stem = path
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("untitled");
    format!("{}.{}", stem, ext)
}

pub fn count_lines(text: &str) -> usize {
    text.bytes().filter(|&b| b == b'\n').count() + 1
}

/// 0-based の文字インデックスから 1-based の (行, 列) を計算する（UTF-8 / 日本語対応）
pub fn cursor_line_col(text: &str, char_index: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in text.chars().enumerate() {
        if idx >= char_index {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_language() {
        assert_eq!(detect_language(Some(Path::new("main.rs"))), "rs");
        assert_eq!(detect_language(Some(Path::new("Cargo.TOML"))), "toml");
        assert_eq!(detect_language(Some(Path::new("README.md"))), "md");
        assert_eq!(detect_language(Some(Path::new("data.csv"))), "csv");
        assert_eq!(detect_language(Some(Path::new("data.TSV"))), "tsv");
        assert_eq!(detect_language(Some(Path::new("notes.unknown"))), "txt");
        assert_eq!(detect_language(None), "txt");
    }

    #[test]
    fn from_parts_should_default_to_table_view_for_csv_and_tsv() {
        let csv_doc = Document::from_parts(
            1,
            Some(PathBuf::from("sample.csv")),
            "a,b\n1,2\n".to_owned(),
        );
        assert_eq!(csv_doc.view_mode, ViewMode::Table);
        assert_eq!(csv_doc.table.delimiter, Delimiter::Comma);
        assert!(csv_doc.table.has_header);
        assert!(!csv_doc.is_dirty());

        let tsv_doc = Document::from_parts(
            2,
            Some(PathBuf::from("sample.tsv")),
            "a\tb\n1\t2\n".to_owned(),
        );
        assert_eq!(tsv_doc.view_mode, ViewMode::Table);
        assert_eq!(tsv_doc.table.delimiter, Delimiter::Tab);
        assert!(!tsv_doc.is_dirty());

        let txt_doc = Document::from_parts(
            3,
            Some(PathBuf::from("notes.txt")),
            "hello".to_owned(),
        );
        assert_eq!(txt_doc.view_mode, ViewMode::Text);
    }

    #[test]
    fn ensure_table_cache_should_not_mark_document_dirty() {
        let mut doc = Document::from_parts(
            1,
            Some(PathBuf::from("items.csv")),
            "name,price\napple,100\n".to_owned(),
        );
        {
            let table = doc.ensure_table_cache();
            assert_eq!(table.rows.len(), 2);
            assert_eq!(table.cell(1, 0), "apple");
        }
        assert!(!doc.is_dirty());
    }

    #[test]
    fn column_selection_should_support_single_range_toggle_and_clamp() {
        let mut doc = Document::from_parts(
            1,
            Some(PathBuf::from("data.csv")),
            "a,b,c,d\n1,2,3,4".to_owned(),
        );
        doc.select_column_single(1);
        assert_eq!(doc.table.selected_columns, vec![1]);

        doc.select_column_range(3);
        assert_eq!(doc.table.selected_columns, vec![1, 2, 3]);

        doc.toggle_column_selection(2);
        assert_eq!(doc.table.selected_columns, vec![1, 3]);

        doc.clamp_column_selection(2);
        assert_eq!(doc.table.selected_columns, vec![1]);
    }

    #[test]
    fn from_parts_should_enable_markdown_preview_for_md_files() {
        let md_doc = Document::from_parts(
            1,
            Some(PathBuf::from("README.md")),
            "# Hello".to_owned(),
        );
        assert!(md_doc.markdown.enabled);
        assert_eq!(md_doc.view_mode, ViewMode::Text);

        let rs_doc = Document::from_parts(
            2,
            Some(PathBuf::from("main.rs")),
            "fn main() {}".to_owned(),
        );
        assert!(!rs_doc.markdown.enabled);
    }

    #[test]
    fn from_parts_should_open_large_log_in_fast_mode_without_duplicating_saved_content() {
        let big = "2026-12-20 INFO ok\n".repeat(25_000);
        let doc = Document::from_parts(1, Some(PathBuf::from("app.log")), big);
        assert_eq!(doc.view_mode, ViewMode::LargeFile);
        assert_eq!(doc.language, "log");
        assert!(doc.saved_content.is_empty());
        assert!(!doc.is_dirty());
        assert_eq!(doc.line_count(), 25_001);
    }

    #[test]
    fn test_cursor_line_col_multibyte() {
        let text = "こんにちは\nRust世界\nabc";
        assert_eq!(cursor_line_col(text, 0), (1, 1));
        assert_eq!(cursor_line_col(text, 5), (1, 6));
        assert_eq!(cursor_line_col(text, 6), (2, 1));
        assert_eq!(cursor_line_col(text, 10), (2, 5)); // "Rust" の直後
        assert_eq!(cursor_line_col(text, 12), (2, 7)); // "Rust世界" の直後
        assert_eq!(cursor_line_col(text, 13), (3, 1));
        assert_eq!(cursor_line_col(text, 999), (3, 4)); // 範囲外は末尾
    }

    #[test]
    fn test_count_lines() {
        assert_eq!(count_lines(""), 1);
        assert_eq!(count_lines("hello"), 1);
        assert_eq!(count_lines("a\nb"), 2);
        assert_eq!(count_lines("a\nb\n"), 3);
    }

    #[test]
    fn test_tab_manager_lifecycle() {
        let mut tm = TabManager::new();
        assert_eq!(tm.tabs.len(), 1);
        assert!(!tm.has_any_dirty());

        tm.active_doc_mut().content.push_str("edited");
        assert!(tm.has_any_dirty());

        let idx = tm.new_tab();
        assert_eq!(idx, 1);
        assert_eq!(tm.tabs.len(), 2);
        assert_eq!(tm.active, 1);

        tm.close_tab(1);
        assert_eq!(tm.tabs.len(), 1);
        assert_eq!(tm.active, 0);

        // 最後のタブを閉じると新しい無題タブが生成される
        tm.close_tab(0);
        assert_eq!(tm.tabs.len(), 1);
        assert!(!tm.has_any_dirty());
    }

    #[test]
    fn convert_delimiter_in_place_should_update_content_delimiter_language_and_dirty_state() {
        let mut doc = Document::from_parts(
            1,
            Some(PathBuf::from("data.csv")),
            "name,note\nAlice,\"a,b\"\n".to_owned(),
        );
        assert_eq!(doc.table.delimiter, Delimiter::Comma);
        assert!(!doc.is_dirty());

        assert!(doc.convert_delimiter_in_place(Delimiter::Comma, Delimiter::Tab));
        assert_eq!(doc.table.delimiter, Delimiter::Tab);
        assert_eq!(doc.language, "tsv");
        assert_eq!(doc.content, "name\tnote\nAlice\ta,b\n");
        assert!(doc.is_dirty());
        assert_eq!(doc.path, Some(PathBuf::from("data.csv")));

        // Converting back to CSV restores the original content
        assert!(doc.convert_delimiter_in_place(Delimiter::Tab, Delimiter::Comma));
        assert_eq!(doc.table.delimiter, Delimiter::Comma);
        assert_eq!(doc.language, "csv");
        assert_eq!(doc.content, "name,note\nAlice,\"a,b\"\n");
        assert!(!doc.is_dirty());
    }

    #[test]
    fn large_file_should_reject_in_place_conversion_but_allow_export() {
        let big = "a,b\n".repeat(25_000);
        let mut doc = Document::from_parts(1, Some(PathBuf::from("big.csv")), big);
        assert_eq!(doc.view_mode, ViewMode::LargeFile);

        assert!(!doc.convert_delimiter_in_place(Delimiter::Comma, Delimiter::Tab));
        let exported = doc.export_converted_text(Delimiter::Comma, Delimiter::Tab);
        assert!(exported.starts_with("a\tb\n"));
        assert!(!doc.is_dirty());
    }

    #[test]
    fn suggested_export_file_name_should_replace_extension_or_default_to_untitled() {
        assert_eq!(
            suggested_export_file_name(Some(Path::new("/tmp/sales.csv")), Delimiter::Tab),
            "sales.tsv"
        );
        assert_eq!(
            suggested_export_file_name(Some(Path::new("items.tsv")), Delimiter::Comma),
            "items.csv"
        );
        assert_eq!(
            suggested_export_file_name(Some(Path::new("report.txt")), Delimiter::Tab),
            "report.tsv"
        );
        assert_eq!(
            suggested_export_file_name(None, Delimiter::Tab),
            "untitled.tsv"
        );
        assert_eq!(
            suggested_export_file_name(None, Delimiter::Comma),
            "untitled.csv"
        );
    }

    #[test]
    fn table_filtered_body_count_and_delimiter_reset_should_be_consistent() {
        let mut doc = Document::from_parts(
            1,
            Some(PathBuf::from("users.csv")),
            "name,role\nAlice,admin\nBob,user\nCarol,admin\n".to_owned(),
        );
        doc.ensure_table_cache();
        assert_eq!(doc.table_filtered_body_count(), None);

        doc.table.filter.ensure_len(2);
        doc.table.filter.columns[1].query = "admin".to_owned();
        assert_eq!(doc.table_filtered_body_count(), Some((2, 3)));

        // Disabling header includes row 0 in total body count
        doc.table.has_header = false;
        assert_eq!(doc.table_filtered_body_count(), Some((2, 4)));

        // Changing delimiter clears active column filters
        doc.set_table_delimiter(Delimiter::Tab);
        assert!(!doc.table.filter.has_active_filters());
    }

    #[test]
    fn set_encoding_and_convert_line_ending_should_update_state_and_dirty_flag() {
        let mut doc = Document::from_parts(
            1,
            Some(PathBuf::from("memo.txt")),
            "line1\nline2\n".to_owned(),
        );
        assert_eq!(doc.encoding, TextEncoding::Utf8);
        assert_eq!(doc.line_ending, LineEndingKind::Lf);
        assert!(!doc.line_ending_mixed);
        assert!(!doc.is_dirty());

        assert!(doc.set_encoding(TextEncoding::ShiftJis));
        assert!(doc.is_dirty());
        assert!(doc.set_encoding(TextEncoding::Utf8));
        assert!(!doc.is_dirty());

        assert!(doc.convert_line_ending(LineEndingKind::CrLf));
        assert_eq!(doc.content, "line1\r\nline2\r\n");
        assert_eq!(doc.line_ending, LineEndingKind::CrLf);
        assert!(!doc.line_ending_mixed);
        assert!(doc.is_dirty());

        // Same line ending is a no-op
        assert!(!doc.convert_line_ending(LineEndingKind::CrLf));
    }

    #[test]
    fn save_and_reopen_with_encoding_should_round_trip_shift_jis_file() {
        let tmp_path = std::env::temp_dir().join(format!(
            "rustpad_encoding_test_{}.txt",
            std::process::id()
        ));
        let mut doc = Document::new_untitled(1);
        doc.content = "日本語テスト\r\n2行目".to_owned();
        doc.set_encoding(TextEncoding::ShiftJis);

        let outcome = doc.save_to_path(tmp_path.clone()).expect("save shift_jis");
        assert!(!outcome.had_unmappable);
        assert!(!doc.is_dirty());

        let loaded = Document::from_file(2, tmp_path.clone()).expect("load shift_jis");
        assert_eq!(loaded.encoding, TextEncoding::ShiftJis);
        assert_eq!(loaded.content, "日本語テスト\r\n2行目");
        assert_eq!(loaded.line_ending, LineEndingKind::CrLf);

        // Reopen with UTF-8 succeeds (with decode errors) and then back with Shift_JIS restores cleanly
        let mut reopened = loaded;
        let had_err_utf8 = reopened
            .reopen_with_encoding(TextEncoding::Utf8)
            .expect("reopen utf8");
        assert_eq!(had_err_utf8, Some(true));

        let had_err_sjis = reopened
            .reopen_with_encoding(TextEncoding::ShiftJis)
            .expect("reopen sjis");
        assert_eq!(had_err_sjis, Some(false));
        assert_eq!(reopened.content, "日本語テスト\r\n2行目");

        let _ = fs::remove_file(&tmp_path);
    }
}
