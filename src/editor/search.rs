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

/// テキスト内のすべての検索一致箇所を重複なしで抽出する（UTF-8 / 日本語対応）
pub fn find_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<SearchMatch> {
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }

    let text_chars: Vec<(usize, char)> = text.char_indices().collect();
    let query_chars: Vec<char> = if case_sensitive {
        query.chars().collect()
    } else {
        query.chars().flat_map(char::to_lowercase).collect()
    };

    if query_chars.is_empty() || text_chars.len() < query_chars.len() {
        return Vec::new();
    }

    let mut matches = Vec::new();
    let mut i = 0usize;
    while i + query_chars.len() <= text_chars.len() {
        let mut matched = true;
        let mut j = 0usize;
        let mut t_pos = i;

        while j < query_chars.len() {
            if t_pos >= text_chars.len() {
                matched = false;
                break;
            }
            let ch = text_chars[t_pos].1;
            if case_sensitive {
                if ch != query_chars[j] {
                    matched = false;
                    break;
                }
                j += 1;
                t_pos += 1;
            } else {
                let mut lower_iter = ch.to_lowercase();
                let mut sub_ok = true;
                for lower_ch in &mut lower_iter {
                    if j >= query_chars.len() || lower_ch != query_chars[j] {
                        sub_ok = false;
                        break;
                    }
                    j += 1;
                }
                if !sub_ok {
                    matched = false;
                    break;
                }
                t_pos += 1;
            }
        }

        if matched {
            let byte_start = text_chars[i].0;
            let byte_end = if t_pos < text_chars.len() {
                text_chars[t_pos].0
            } else {
                text.len()
            };
            matches.push(SearchMatch {
                byte_start,
                byte_end,
                char_start: i,
                char_end: t_pos,
            });
            i = t_pos.max(i + 1);
        } else {
            i += 1;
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
