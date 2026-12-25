use crate::editor::mermaid::{parse_mermaid, MermaidDiagram};

/// Column alignment parsed from a GFM table separator row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

/// A single item inside a bulleted, numbered, or task list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub indent: usize,
    pub ordered: bool,
    pub number: Option<usize>,
    pub checked: Option<bool>,
    pub inlines: Vec<Inline>,
}

/// Block-level Markdown AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    CodeBlock {
        lang: String,
        code: String,
    },
    Mermaid {
        source: String,
        diagram: MermaidDiagram,
    },
    BlockQuote(Vec<MarkdownBlock>),
    List(Vec<ListItem>),
    Table {
        headers: Vec<Vec<Inline>>,
        alignments: Vec<TableAlign>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    ThematicBreak,
}

/// Inline-level Markdown AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link { label: String, url: String },
    LineBreak,
}

/// Parses a Markdown (GFM subset) document into a sequence of block nodes.
pub fn parse_markdown(input: &str) -> Vec<MarkdownBlock> {
    let lines: Vec<&str> = input
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    parse_blocks(&lines, 0)
}

const MAX_BLOCKQUOTE_DEPTH: usize = 32;

fn parse_blocks(lines: &[&str], depth: usize) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block (``` or ~~~)
        if let Some((fence_char, fence_len, lang)) = parse_fence_open(trimmed) {
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if is_fence_close(lines[i].trim(), fence_char, fence_len) {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            let code = code_lines.join("\n");
            if lang.eq_ignore_ascii_case("mermaid") {
                let diagram = parse_mermaid(&code);
                blocks.push(MarkdownBlock::Mermaid {
                    source: code,
                    diagram,
                });
            } else {
                blocks.push(MarkdownBlock::CodeBlock { lang, code });
            }
            continue;
        }

        // Heading (# .. ######)
        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(MarkdownBlock::Heading {
                level,
                inlines: parse_inlines(text),
            });
            i += 1;
            continue;
        }

        // Thematic break (---, ***, ___)
        if is_thematic_break(trimmed) {
            blocks.push(MarkdownBlock::ThematicBreak);
            i += 1;
            continue;
        }

        // Blockquote (> ...)
        if trimmed.starts_with('>') && depth < MAX_BLOCKQUOTE_DEPTH {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                if let Some(rest) = t.strip_prefix('>') {
                    quote_lines.push(rest.strip_prefix(' ').unwrap_or(rest));
                    i += 1;
                } else {
                    break;
                }
            }
            let inner = parse_blocks(&quote_lines, depth + 1);
            blocks.push(MarkdownBlock::BlockQuote(inner));
            continue;
        }

        // GFM pipe table (header row + separator row)
        if i + 1 < lines.len() && line.contains('|') {
            if let Some(alignments) = parse_table_separator(lines[i + 1]) {
                let headers = split_table_row(line)
                    .into_iter()
                    .map(|cell| parse_inlines(&cell))
                    .collect();
                i += 2;
                let mut rows = Vec::new();
                while i < lines.len() {
                    let row_trimmed = lines[i].trim();
                    if row_trimmed.is_empty() || !row_trimmed.contains('|') {
                        break;
                    }
                    let cells = split_table_row(lines[i])
                        .into_iter()
                        .map(|cell| parse_inlines(&cell))
                        .collect();
                    rows.push(cells);
                    i += 1;
                }
                blocks.push(MarkdownBlock::Table {
                    headers,
                    alignments,
                    rows,
                });
                continue;
            }
        }

        // List (unordered, ordered, task list)
        if parse_list_item(line).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some(item) = parse_list_item(lines[i]) {
                    items.push(item);
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MarkdownBlock::List(items));
            continue;
        }

        // Paragraph: collect contiguous plain lines until another block starts
        let mut para_lines = vec![trimmed];
        i += 1;
        while i < lines.len() {
            if starts_new_block(lines, i, depth) {
                break;
            }
            para_lines.push(lines[i].trim());
            i += 1;
        }
        let joined = para_lines.join(" ");
        blocks.push(MarkdownBlock::Paragraph(parse_inlines(&joined)));
    }

    blocks
}

fn starts_new_block(lines: &[&str], index: usize, depth: usize) -> bool {
    let line = lines[index];
    let trimmed = line.trim();
    trimmed.is_empty()
        || parse_fence_open(trimmed).is_some()
        || parse_heading(trimmed).is_some()
        || is_thematic_break(trimmed)
        || (trimmed.starts_with('>') && depth < MAX_BLOCKQUOTE_DEPTH)
        || parse_list_item(line).is_some()
        || (index + 1 < lines.len()
            && line.contains('|')
            && parse_table_separator(lines[index + 1]).is_some())
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, String)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return None;
    }
    let rest = trimmed[count..].trim();
    // Backtick info string cannot contain backticks (that's inline code).
    if first == '`' && rest.contains('`') {
        return None;
    }
    let lang = rest.split_whitespace().next().unwrap_or("").to_owned();
    Some((first, count, lang))
}

fn is_fence_close(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn parse_heading(trimmed: &str) -> Option<(u8, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if rest.is_empty() {
        return Some((hashes as u8, ""));
    }
    let text = rest.strip_prefix(' ')?;
    let cleaned = text.trim_end_matches('#').trim();
    Some((hashes as u8, cleaned))
}

fn is_thematic_break(trimmed: &str) -> bool {
    let mut marker: Option<char> = None;
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if ch == '-' || ch == '*' || ch == '_' {
            match marker {
                None => {
                    marker = Some(ch);
                    count = 1;
                }
                Some(m) if m == ch => count += 1,
                Some(_) => return false,
            }
        } else {
            return false;
        }
    }
    count >= 3
}

fn parse_list_item(line: &str) -> Option<ListItem> {
    let leading_spaces = line.chars().take_while(|&c| c == ' ' || c == '\t').count();
    let indent = leading_spaces / 2;
    let rest = line.trim_start();

    // Unordered list: -, *, +
    if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        let (checked, text) = if let Some(t) = after.strip_prefix("[ ] ") {
            (Some(false), t)
        } else if let Some(t) = after
            .strip_prefix("[x] ")
            .or_else(|| after.strip_prefix("[X] "))
        {
            (Some(true), t)
        } else {
            (None, after)
        };
        return Some(ListItem {
            indent,
            ordered: false,
            number: None,
            checked,
            inlines: parse_inlines(text.trim()),
        });
    }

    // Ordered list: 1. item
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len > 0 {
        let after_digits = &rest[digits_len..];
        if let Some(text) = after_digits.strip_prefix(". ") {
            let number = rest[..digits_len].parse::<usize>().ok();
            return Some(ListItem {
                indent,
                ordered: true,
                number,
                checked: None,
                inlines: parse_inlines(text.trim()),
            });
        }
    }

    None
}

fn parse_table_separator(line: &str) -> Option<Vec<TableAlign>> {
    let trimmed = line.trim();
    if !trimmed.contains('|') && !trimmed.contains('-') {
        return None;
    }
    let cells = split_table_row(trimmed);
    if cells.is_empty() {
        return None;
    }

    let mut alignments = Vec::with_capacity(cells.len());
    for cell in cells {
        let c = cell.trim();
        if c.is_empty() {
            return None;
        }
        let starts_colon = c.starts_with(':');
        let ends_colon = c.ends_with(':');
        let inner = c.trim_start_matches(':').trim_end_matches(':');
        if inner.len() < 3 || !inner.bytes().all(|b| b == b'-') {
            return None;
        }
        let align = match (starts_colon, ends_colon) {
            (true, true) => TableAlign::Center,
            (false, true) => TableAlign::Right,
            _ => TableAlign::Left,
        };
        alignments.push(align);
    }

    Some(alignments)
}

fn split_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix('|').unwrap_or(trimmed);

    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_code = false;
    let mut chars = trimmed.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            current.push('|');
            continue;
        }
        if ch == '`' {
            in_code = !in_code;
            current.push(ch);
            continue;
        }
        if ch == '|' && !in_code {
            cells.push(std::mem::take(&mut current).trim().to_owned());
        } else {
            current.push(ch);
        }
    }
    cells.push(current.trim().to_owned());
    cells
}

/// Parses inline Markdown syntax (code, bold, italic, strikethrough, links, `<br>`).
pub fn parse_inlines(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut pos = 0usize;

    while pos < input.len() {
        let rest = &input[pos..];

        // HTML <br> / <br/>
        if let Some(br_len) = match_br_tag(rest) {
            flush_plain(&mut plain, &mut out);
            out.push(Inline::LineBreak);
            pos += br_len;
            continue;
        }

        // Backslash escape for ASCII punctuation
        if rest.starts_with('\\') && rest.len() > 1 {
            let next_ch = rest[1..].chars().next();
            if let Some(ch) = next_ch {
                if ch.is_ascii_punctuation() {
                    plain.push(ch);
                    pos += 1 + ch.len_utf8();
                    continue;
                }
            }
        }

        // Inline code: `...`
        if let Some(after_tick) = rest.strip_prefix('`') {
            if let Some(end) = after_tick.find('`') {
                flush_plain(&mut plain, &mut out);
                out.push(Inline::Code(after_tick[..end].to_owned()));
                pos += 2 + end;
                continue;
            }
        }

        // Link: [label](url)
        if rest.starts_with('[') {
            if let Some((label, url, consumed)) = parse_link(rest) {
                flush_plain(&mut plain, &mut out);
                out.push(Inline::Link { label, url });
                pos += consumed;
                continue;
            }
        }

        // Bold: **...** or __...__
        if let Some(delim) = rest
            .starts_with("**")
            .then_some("**")
            .or_else(|| rest.starts_with("__").then_some("__"))
        {
            if let Some(end) = rest[2..].find(delim) {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    let inner = &rest[2..2 + end];
                    out.push(Inline::Bold(parse_inlines(inner)));
                    pos += 4 + end;
                    continue;
                }
            }
        }

        // Strikethrough: ~~...~~
        if let Some(after_tilde) = rest.strip_prefix("~~") {
            if let Some(end) = after_tilde.find("~~") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    let inner = &after_tilde[..end];
                    out.push(Inline::Strikethrough(parse_inlines(inner)));
                    pos += 4 + end;
                    continue;
                }
            }
        }

        // Italic: *...*
        if rest.starts_with('*') && !rest.starts_with("**") {
            if let Some(end) = rest[1..].find('*') {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    let inner = &rest[1..1 + end];
                    out.push(Inline::Italic(parse_inlines(inner)));
                    pos += 2 + end;
                    continue;
                }
            }
        }

        // Consume one UTF-8 character safely
        if let Some(ch) = rest.chars().next() {
            plain.push(ch);
            pos += ch.len_utf8();
        } else {
            break;
        }
    }

    flush_plain(&mut plain, &mut out);
    out
}

fn match_br_tag(rest: &str) -> Option<usize> {
    for tag in ["<br>", "<br/>", "<br />", "<BR>", "<BR/>", "<BR />"] {
        if rest.starts_with(tag) {
            return Some(tag.len());
        }
    }
    None
}

fn parse_link(rest: &str) -> Option<(String, String, usize)> {
    let close_bracket = rest[1..].find(']')?;
    let after_bracket = &rest[1 + close_bracket + 1..];
    if !after_bracket.starts_with('(') {
        return None;
    }
    let close_paren = after_bracket[1..].find(')')?;
    let label = rest[1..1 + close_bracket].to_owned();
    let url = after_bracket[1..1 + close_paren].trim().to_owned();
    let consumed = 1 + close_bracket + 1 + 1 + close_paren + 1;
    Some((label, url, consumed))
}

fn flush_plain(plain: &mut String, out: &mut Vec<Inline>) {
    if !plain.is_empty() {
        out.push(Inline::Text(std::mem::take(plain)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_markdown_should_parse_headings_paragraphs_and_rules() {
        let md = "# タイトル\n\n## セクション\n\n本文テキスト\n\n---";
        let blocks = parse_markdown(md);

        assert_eq!(blocks.len(), 4);
        assert_eq!(
            blocks[0],
            MarkdownBlock::Heading {
                level: 1,
                inlines: vec![Inline::Text("タイトル".to_owned())],
            }
        );
        assert_eq!(
            blocks[1],
            MarkdownBlock::Heading {
                level: 2,
                inlines: vec![Inline::Text("セクション".to_owned())],
            }
        );
        assert_eq!(
            blocks[2],
            MarkdownBlock::Paragraph(vec![Inline::Text("本文テキスト".to_owned())])
        );
        assert_eq!(blocks[3], MarkdownBlock::ThematicBreak);
    }

    #[test]
    fn parse_inlines_should_parse_bold_italic_strike_code_and_link() {
        let inlines = parse_inlines("**太字** と *斜体* と ~~取消~~ と `code` と [Rust](https://www.rust-lang.org)");
        assert_eq!(
            inlines,
            vec![
                Inline::Bold(vec![Inline::Text("太字".to_owned())]),
                Inline::Text(" と ".to_owned()),
                Inline::Italic(vec![Inline::Text("斜体".to_owned())]),
                Inline::Text(" と ".to_owned()),
                Inline::Strikethrough(vec![Inline::Text("取消".to_owned())]),
                Inline::Text(" と ".to_owned()),
                Inline::Code("code".to_owned()),
                Inline::Text(" と ".to_owned()),
                Inline::Link {
                    label: "Rust".to_owned(),
                    url: "https://www.rust-lang.org".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn parse_markdown_should_parse_fenced_code_blocks_verbatim() {
        let md = "```rust\n# not a heading\nfn main() {}\n```";
        let blocks = parse_markdown(md);

        assert_eq!(
            blocks,
            vec![MarkdownBlock::CodeBlock {
                lang: "rust".to_owned(),
                code: "# not a heading\nfn main() {}".to_owned(),
            }]
        );
    }

    #[test]
    fn parse_markdown_should_parse_lists_and_task_lists() {
        let md = "- [ ] 未完了\n- [x] 完了\n1. 最初\n2. 次";
        let blocks = parse_markdown(md);

        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            MarkdownBlock::List(items) => {
                assert_eq!(items.len(), 4);
                assert_eq!(items[0].checked, Some(false));
                assert_eq!(items[1].checked, Some(true));
                assert!(items[2].ordered);
                assert_eq!(items[2].number, Some(1));
                assert_eq!(items[3].number, Some(2));
            }
            other => panic!("expected list, got {:?}", other),
        }
    }

    #[test]
    fn parse_markdown_should_parse_blockquotes_and_gfm_tables() {
        let md = "> 引用文\n\n| 名前 | 値 |\n| :--- | ---: |\n| A | 100 |";
        let blocks = parse_markdown(md);

        assert_eq!(blocks.len(), 2);
        assert!(matches!(blocks[0], MarkdownBlock::BlockQuote(_)));
        match &blocks[1] {
            MarkdownBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(alignments, &vec![TableAlign::Left, TableAlign::Right]);
                assert_eq!(rows.len(), 1);
            }
            other => panic!("expected table, got {:?}", other),
        }
    }

    #[test]
    fn parse_markdown_should_emit_mermaid_block() {
        let md = "```mermaid\nflowchart TD\n  A --> B\n```";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        assert!(matches!(
            blocks[0],
            MarkdownBlock::Mermaid {
                diagram: MermaidDiagram::Flowchart(_),
                ..
            }
        ));
    }
}
