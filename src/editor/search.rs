#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub byte_start: usize,
    pub byte_end: usize,
    pub char_start: usize,
    pub char_end: usize,
}

#[derive(Debug, Default)]
pub struct SearchState {
    pub is_open: bool,
    pub show_replace: bool,
    pub query: String,
    pub replace_with: String,
    pub case_sensitive: bool,
    pub matches: Vec<SearchMatch>,
    pub current: Option<usize>,
    pub focus_query_requested: bool,
    pub jump_to_match_requested: bool,
}

impl SearchState {
    pub fn open_find(&mut self) {
        self.is_open = true;
        self.focus_query_requested = true;
    }

    pub fn open_replace(&mut self) {
        self.is_open = true;
        self.show_replace = true;
        self.focus_query_requested = true;
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.matches.clear();
        self.current = None;
    }

    pub fn refresh_matches(&mut self, text: &str) {
        self.matches = find_matches(text, &self.query, self.case_sensitive);
        if self.matches.is_empty() {
            self.current = None;
        } else {
            self.current = Some(match self.current {
                Some(idx) if idx < self.matches.len() => idx,
                _ => 0,
            });
        }
    }

    pub fn next_match(&mut self) -> Option<&SearchMatch> {
        if self.matches.is_empty() {
            self.current = None;
            return None;
        }
        let next = match self.current {
            Some(idx) => (idx + 1) % self.matches.len(),
            None => 0,
        };
        self.current = Some(next);
        self.jump_to_match_requested = true;
        self.matches.get(next)
    }

    pub fn prev_match(&mut self) -> Option<&SearchMatch> {
        if self.matches.is_empty() {
            self.current = None;
            return None;
        }
        let prev = match self.current {
            Some(0) | None => self.matches.len() - 1,
            Some(idx) => idx - 1,
        };
        self.current = Some(prev);
        self.jump_to_match_requested = true;
        self.matches.get(prev)
    }

    pub fn current_match(&self) -> Option<&SearchMatch> {
        self.current.and_then(|idx| self.matches.get(idx))
    }

    pub fn replace_current(&mut self, text: &mut String) -> bool {
        let Some(idx) = self.current else {
            return false;
        };
        let Some(m) = self.matches.get(idx).cloned() else {
            return false;
        };
        if m.byte_end > text.len() || !text.is_char_boundary(m.byte_start) || !text.is_char_boundary(m.byte_end) {
            return false;
        }

        text.replace_range(m.byte_start..m.byte_end, &self.replace_with);
        self.refresh_matches(text);
        if !self.matches.is_empty() {
            let next_idx = idx.min(self.matches.len() - 1);
            self.current = Some(next_idx);
            self.jump_to_match_requested = true;
        }
        true
    }

    pub fn replace_all(&mut self, text: &mut String) -> usize {
        if self.query.is_empty() {
            return 0;
        }
        let matches = find_matches(text, &self.query, self.case_sensitive);
        let count = matches.len();
        if count == 0 {
            return 0;
        }

        let mut result = String::with_capacity(text.len());
        let mut last_end = 0usize;
        for m in matches {
            result.push_str(&text[last_end..m.byte_start]);
            result.push_str(&self.replace_with);
            last_end = m.byte_end;
        }
        result.push_str(&text[last_end..]);
        *text = result;

        self.refresh_matches(text);
        count
    }
}

/// テキスト内のすべての検索一致箇所を重複なしで抽出する（UTF-8 / 日本語対応、全文 Vec 確保なし）
pub fn find_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<SearchMatch> {
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }

    if case_sensitive {
        return find_matches_case_sensitive(text, query);
    }
    if query.is_ascii() {
        return find_matches_ascii_insensitive(text, query);
    }
    find_matches_unicode_insensitive(text, query)
}

fn find_matches_case_sensitive(text: &str, query: &str) -> Vec<SearchMatch> {
    let query_char_len = query.chars().count();
    let mut matches = Vec::new();
    let mut prev_byte = 0usize;
    let mut prev_char = 0usize;

    for (byte_start, _) in text.match_indices(query) {
        let char_start = prev_char + text[prev_byte..byte_start].chars().count();
        let byte_end = byte_start + query.len();
        let char_end = char_start + query_char_len;
        matches.push(SearchMatch {
            byte_start,
            byte_end,
            char_start,
            char_end,
        });
        prev_byte = byte_end;
        prev_char = char_end;
    }

    matches
}

fn find_matches_ascii_insensitive(text: &str, query: &str) -> Vec<SearchMatch> {
    let q_bytes = query.as_bytes();
    let q_len = q_bytes.len();
    let t_bytes = text.as_bytes();
    if t_bytes.len() < q_len {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut next_allowed_byte = 0usize;

    for (char_idx, (byte_start, _)) in text.char_indices().enumerate() {
        if byte_start < next_allowed_byte {
            continue;
        }
        let Some(slice) = t_bytes.get(byte_start..byte_start + q_len) else {
            break;
        };
        if slice.eq_ignore_ascii_case(q_bytes) {
            let byte_end = byte_start + q_len;
            matches.push(SearchMatch {
                byte_start,
                byte_end,
                char_start: char_idx,
                char_end: char_idx + q_len,
            });
            next_allowed_byte = byte_end;
        }
    }

    matches
}

fn find_matches_unicode_insensitive(text: &str, query: &str) -> Vec<SearchMatch> {
    let query_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if query_chars.is_empty() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut iter = text.char_indices().enumerate();
    let mut next_allowed_char = 0usize;

    while let Some((char_start, (byte_start, first_ch))) = iter.next() {
        if char_start < next_allowed_char {
            continue;
        }

        let mut j = 0usize;
        let mut matched = true;
        for lower_ch in first_ch.to_lowercase() {
            if j >= query_chars.len() || lower_ch != query_chars[j] {
                matched = false;
                break;
            }
            j += 1;
        }
        if !matched {
            continue;
        }

        let mut lookahead = iter.clone();
        let mut char_end = char_start + 1;
        let mut byte_end = byte_start + first_ch.len_utf8();

        while j < query_chars.len() {
            let Some((next_char_idx, (next_byte_idx, next_ch))) = lookahead.next() else {
                matched = false;
                break;
            };
            for lower_ch in next_ch.to_lowercase() {
                if j >= query_chars.len() || lower_ch != query_chars[j] {
                    matched = false;
                    break;
                }
                j += 1;
            }
            if !matched {
                break;
            }
            char_end = next_char_idx + 1;
            byte_end = next_byte_idx + next_ch.len_utf8();
        }

        if matched {
            matches.push(SearchMatch {
                byte_start,
                byte_end,
                char_start,
                char_end,
            });
            next_allowed_char = char_end;
        }
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_matches_case_insensitive_and_sensitive() {
        let text = "Rust rust RUST";
        let insensitive = find_matches(text, "rust", false);
        assert_eq!(insensitive.len(), 3);
        assert_eq!(insensitive[0].byte_start, 0);
        assert_eq!(insensitive[0].byte_end, 4);

        let sensitive = find_matches(text, "Rust", true);
        assert_eq!(sensitive.len(), 1);
        assert_eq!(sensitive[0].char_start, 0);
        assert_eq!(sensitive[0].char_end, 4);
    }

    #[test]
    fn test_find_matches_japanese() {
        let text = "こんにちは世界、世界は広い";
        let matches = find_matches(text, "世界", true);
        assert_eq!(matches.len(), 2);
        assert_eq!(&text[matches[0].byte_start..matches[0].byte_end], "世界");
        assert_eq!(matches[0].char_start, 5);
        assert_eq!(matches[0].char_end, 7);
        assert_eq!(&text[matches[1].byte_start..matches[1].byte_end], "世界");
    }

    #[test]
    fn test_next_prev_wrap_around() {
        let mut state = SearchState {
            query: "a".to_owned(),
            ..Default::default()
        };
        state.refresh_matches("a b a c a");
        assert_eq!(state.current, Some(0));

        state.next_match();
        assert_eq!(state.current, Some(1));
        state.next_match();
        assert_eq!(state.current, Some(2));
        state.next_match();
        assert_eq!(state.current, Some(0));

        state.prev_match();
        assert_eq!(state.current, Some(2));
    }

    #[test]
    fn test_replace_all_no_infinite_loop() {
        let mut text = "foo bar foo".to_owned();
        let mut state = SearchState {
            query: "foo".to_owned(),
            replace_with: "foobar".to_owned(),
            ..Default::default()
        };

        let replaced = state.replace_all(&mut text);
        assert_eq!(replaced, 2);
        assert_eq!(text, "foobar bar foobar");
    }

    #[test]
    fn test_replace_current() {
        let mut text = "hello world hello".to_owned();
        let mut state = SearchState {
            query: "hello".to_owned(),
            replace_with: "hi".to_owned(),
            ..Default::default()
        };
        state.refresh_matches(&text);

        assert!(state.replace_current(&mut text));
        assert_eq!(text, "hi world hello");
        assert_eq!(state.matches.len(), 1);
    }
}
