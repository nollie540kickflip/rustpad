use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub content: String,
    pub saved_content: String,
    pub language: String,
    pub cursor_char_index: usize,
}

impl Document {
    pub fn new_untitled(id: u64) -> Self {
        Self {
            id,
            path: None,
            content: String::new(),
            saved_content: String::new(),
            language: "txt".to_owned(),
            cursor_char_index: 0,
        }
    }

    pub fn from_file(id: u64, path: PathBuf) -> io::Result<Self> {
        let content = fs::read_to_string(&path)?;
        let language = detect_language(Some(&path));
        Ok(Self {
            id,
            path: Some(path),
            saved_content: content.clone(),
            content,
            language,
            cursor_char_index: 0,
        })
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
        self.content != self.saved_content
    }

    pub fn is_empty_untitled(&self) -> bool {
        self.path.is_none() && self.content.is_empty() && self.saved_content.is_empty()
    }

    pub fn save_to_path(&mut self, path: PathBuf) -> io::Result<()> {
        fs::write(&path, &self.content)?;
        self.language = detect_language(Some(&path));
        self.path = Some(path);
        self.saved_content = self.content.clone();
        Ok(())
    }

    pub fn save(&mut self) -> io::Result<Option<PathBuf>> {
        if let Some(path) = self.path.clone() {
            fs::write(&path, &self.content)?;
            self.saved_content = self.content.clone();
            Ok(Some(path))
        } else {
            Ok(None)
        }
    }

    pub fn language_label(&self) -> &'static str {
        language_display_name(&self.language)
    }

    pub fn line_count(&self) -> usize {
        count_lines(&self.content)
    }

    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        cursor_line_col(&self.content, self.cursor_char_index)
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
        _ => "Plain Text",
    }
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
        assert_eq!(detect_language(Some(Path::new("notes.unknown"))), "txt");
        assert_eq!(detect_language(None), "txt");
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
}
