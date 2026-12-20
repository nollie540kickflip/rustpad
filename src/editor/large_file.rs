/// Byte size threshold above which files open in fast virtual-scroll mode (2 MiB).
pub const LARGE_FILE_BYTES_THRESHOLD: usize = 2 * 1024 * 1024;

/// Line count threshold above which files open in fast virtual-scroll mode (20,000 lines).
pub const LARGE_FILE_LINES_THRESHOLD: usize = 20_000;

/// Returns `true` if `content` exceeds the byte-size or line-count threshold.
pub fn is_large_content(content: &str) -> bool {
    if content.len() > LARGE_FILE_BYTES_THRESHOLD {
        return true;
    }
    let mut newlines = 0usize;
    for &b in content.as_bytes() {
        if b == b'\n' {
            newlines += 1;
            if newlines >= LARGE_FILE_LINES_THRESHOLD {
                return true;
            }
        }
    }
    false
}

/// Zero-copy byte-offset index for O(1) line lookup and O(log N) byte-to-line mapping.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    /// Builds a line offset index in a single pass over `content`.
    pub fn build(content: &str) -> Self {
        let mut line_starts = Vec::with_capacity((content.len() / 64).max(16));
        line_starts.push(0);
        for (idx, &b) in content.as_bytes().iter().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Returns a zero-copy slice for the 0-based `line_idx` without trailing `\r`/`\n`.
    pub fn line_str<'a>(&self, content: &'a str, line_idx: usize) -> &'a str {
        let Some(&start) = self.line_starts.get(line_idx) else {
            return "";
        };
        let end = self
            .line_starts
            .get(line_idx + 1)
            .copied()
            .unwrap_or(content.len());
        let raw = content.get(start..end).unwrap_or("");
        raw.strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .unwrap_or(raw)
    }

    /// Maps a byte offset in `content` to its 0-based line index in O(log N).
    pub fn line_for_byte_offset(&self, byte_offset: usize) -> usize {
        let pos = self.line_starts.partition_point(|&start| start <= byte_offset);
        pos.saturating_sub(1)
    }
}

/// Cached log-filter state for fast matching-line narrowing in `ViewMode::LargeFile`.
#[derive(Debug, Clone, Default)]
pub struct LogFilterState {
    pub query: String,
    pub case_sensitive: bool,
    pub filter_only_matches: bool,
    pub matched_lines: Vec<usize>,
    pub jump_input: String,
}

impl LogFilterState {
    /// Recomputes `matched_lines` across all indexed lines.
    pub fn rebuild(&mut self, content: &str, index: &LineIndex) {
        self.matched_lines.clear();
        if self.query.is_empty() {
            return;
        }

        let query = self.query.as_str();
        let ascii_case_insensitive = !self.case_sensitive && query.is_ascii();
        let lowered_non_ascii = if !self.case_sensitive && !query.is_ascii() {
            Some(query.to_lowercase())
        } else {
            None
        };

        for line_idx in 0..index.line_count() {
            let line = index.line_str(content, line_idx);
            let matched = if self.case_sensitive {
                line.contains(query)
            } else if ascii_case_insensitive {
                contains_ascii_case_insensitive(line, query)
            } else if let Some(q) = &lowered_non_ascii {
                line.to_lowercase().contains(q)
            } else {
                false
            };

            if matched {
                self.matched_lines.push(line_idx);
            }
        }
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.matched_lines.clear();
        self.filter_only_matches = false;
    }

    /// Returns whether `haystack` contains `query` under `case_sensitive`.
    pub fn contains_match(haystack: &str, query: &str, case_sensitive: bool) -> bool {
        if query.is_empty() {
            return false;
        }
        if case_sensitive {
            haystack.contains(query)
        } else if query.is_ascii() {
            contains_ascii_case_insensitive(haystack, query)
        } else {
            haystack.to_lowercase().contains(&query.to_lowercase())
        }
    }
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let n_bytes = needle.as_bytes();
    if n_bytes.is_empty() {
        return true;
    }
    let h_bytes = haystack.as_bytes();
    if h_bytes.len() < n_bytes.len() {
        return false;
    }
    h_bytes
        .windows(n_bytes.len())
        .any(|w| w.eq_ignore_ascii_case(n_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_should_slice_lf_crlf_and_multibyte_lines() {
        let text = "INFO 起動完了\r\nWARN メモリ注意\n\nERROR 接続失敗";
        let index = LineIndex::build(text);

        assert_eq!(index.line_count(), 4);
        assert_eq!(index.line_str(text, 0), "INFO 起動完了");
        assert_eq!(index.line_str(text, 1), "WARN メモリ注意");
        assert_eq!(index.line_str(text, 2), "");
        assert_eq!(index.line_str(text, 3), "ERROR 接続失敗");

        let err_offset = text.find("接続失敗").unwrap_or(0);
        assert_eq!(index.line_for_byte_offset(err_offset), 3);
    }

    #[test]
    fn log_filter_should_match_ascii_and_japanese_with_case_options() {
        let text = "info: start\nERROR: failed\nerror: retry\n警告: タイムアウト";
        let index = LineIndex::build(text);
        let mut filter = LogFilterState {
            query: "error".to_owned(),
            case_sensitive: false,
            ..Default::default()
        };
        filter.rebuild(text, &index);
        assert_eq!(filter.matched_lines, vec![1, 2]);

        filter.case_sensitive = true;
        filter.rebuild(text, &index);
        assert_eq!(filter.matched_lines, vec![2]);

        filter.query = "警告".to_owned();
        filter.case_sensitive = false;
        filter.rebuild(text, &index);
        assert_eq!(filter.matched_lines, vec![3]);
    }

    #[test]
    fn is_large_content_should_detect_line_threshold() {
        assert!(!is_large_content("short\nfile\n"));
        let many_lines = "x\n".repeat(LARGE_FILE_LINES_THRESHOLD);
        assert!(is_large_content(&many_lines));
    }

    #[test]
    fn line_index_and_filter_should_handle_100k_lines_cleanly() {
        let mut buf = String::with_capacity(100_000 * 32);
        for i in 0..100_000 {
            if i % 10_000 == 0 {
                buf.push_str("2026-12-20 ERROR something failed\n");
            } else {
                buf.push_str("2026-12-20 INFO normal request ok\n");
            }
        }
        let index = LineIndex::build(&buf);
        assert_eq!(index.line_count(), 100_001);

        let mut filter = LogFilterState {
            query: "error".to_owned(),
            case_sensitive: false,
            filter_only_matches: true,
            ..Default::default()
        };
        filter.rebuild(&buf, &index);
        assert_eq!(filter.matched_lines.len(), 10);
        assert_eq!(filter.matched_lines[0], 0);
        assert_eq!(filter.matched_lines[9], 90_000);
    }
}
