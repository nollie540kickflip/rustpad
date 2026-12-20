/// Classification of visible whitespace / special characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialCharKind {
    HalfSpace,
    FullSpace,
    Tab,
    LineFeed,
    CrLf,
    CarriageReturn,
    Invisible,
}

/// Position (0-based char column within the row) and kind of an inline special character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialCharSpan {
    pub col: usize,
    pub kind: SpecialCharKind,
}

/// Scans a single raw line (which may end with `\r\n`, `\n`, or `\r`) and returns
/// all inline special characters along with the line ending classification.
pub fn scan_line_specials(raw_line: &str) -> (Vec<SpecialCharSpan>, Option<SpecialCharKind>) {
    let (body, ending) = if let Some(stripped) = raw_line.strip_suffix("\r\n") {
        (stripped, Some(SpecialCharKind::CrLf))
    } else if let Some(stripped) = raw_line.strip_suffix('\n') {
        (stripped, Some(SpecialCharKind::LineFeed))
    } else if let Some(stripped) = raw_line.strip_suffix('\r') {
        (stripped, Some(SpecialCharKind::CarriageReturn))
    } else {
        (raw_line, None)
    };

    let mut spans = Vec::new();
    for (col, ch) in body.chars().enumerate() {
        let kind = match ch {
            ' ' => Some(SpecialCharKind::HalfSpace),
            '\u{3000}' => Some(SpecialCharKind::FullSpace),
            '\t' => Some(SpecialCharKind::Tab),
            '\u{00A0}' | '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' => {
                Some(SpecialCharKind::Invisible)
            }
            _ => None,
        };
        if let Some(kind) = kind {
            spans.push(SpecialCharSpan { col, kind });
        }
    }

    (spans, ending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_line_specials_should_detect_spaces_fullwidth_tabs_and_lf() {
        let line = "a \u{3000}\t日本語 \n";
        let (spans, ending) = scan_line_specials(line);

        assert_eq!(ending, Some(SpecialCharKind::LineFeed));
        assert_eq!(
            spans,
            vec![
                SpecialCharSpan {
                    col: 1,
                    kind: SpecialCharKind::HalfSpace,
                },
                SpecialCharSpan {
                    col: 2,
                    kind: SpecialCharKind::FullSpace,
                },
                SpecialCharSpan {
                    col: 3,
                    kind: SpecialCharKind::Tab,
                },
                SpecialCharSpan {
                    col: 7,
                    kind: SpecialCharKind::HalfSpace,
                },
            ]
        );
    }

    #[test]
    fn scan_line_specials_should_distinguish_crlf_and_no_ending() {
        let (_, crlf) = scan_line_specials("hello\r\n");
        assert_eq!(crlf, Some(SpecialCharKind::CrLf));

        let (_, none) = scan_line_specials("last line");
        assert_eq!(none, None);
    }

    #[test]
    fn scan_line_specials_should_detect_invisible_characters() {
        let line = "\u{FEFF}ab\u{00A0}c\u{200B}d";
        let (spans, ending) = scan_line_specials(line);

        assert_eq!(ending, None);
        assert_eq!(
            spans,
            vec![
                SpecialCharSpan {
                    col: 0,
                    kind: SpecialCharKind::Invisible,
                },
                SpecialCharSpan {
                    col: 3,
                    kind: SpecialCharKind::Invisible,
                },
                SpecialCharSpan {
                    col: 5,
                    kind: SpecialCharKind::Invisible,
                },
            ]
        );
    }
}
