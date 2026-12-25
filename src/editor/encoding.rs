use encoding_rs::{EUC_JP, SHIFT_JIS, UTF_16BE, UTF_16LE, UTF_8};

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: &[u8] = &[0xFF, 0xFE];
const UTF16BE_BOM: &[u8] = &[0xFE, 0xFF];
const DETECT_SAMPLE_LIMIT: usize = 64 * 1024;

/// Supported text character encodings for loading, converting, and saving files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    ShiftJis,
    EucJp,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub const ALL: [Self; 6] = [
        Self::Utf8,
        Self::Utf8Bom,
        Self::ShiftJis,
        Self::EucJp,
        Self::Utf16Le,
        Self::Utf16Be,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 (BOM)",
            Self::ShiftJis => "Shift_JIS",
            Self::EucJp => "EUC-JP",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }
}

/// Supported line ending formats for detection and conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEndingKind {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl LineEndingKind {
    pub const ALL: [Self; 3] = [Self::Lf, Self::CrLf, Self::Cr];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Lf => "LF (Unix / macOS)",
            Self::CrLf => "CRLF (Windows)",
            Self::Cr => "CR (旧 Mac)",
        }
    }
}

/// Heuristically detects the character encoding of raw file bytes.
/// Priority: BOM -> valid UTF-8 -> BOM-less UTF-16 -> Shift_JIS vs EUC-JP scoring.
pub fn detect_encoding(bytes: &[u8]) -> TextEncoding {
    if bytes.starts_with(UTF8_BOM) {
        return TextEncoding::Utf8Bom;
    }
    if bytes.starts_with(UTF16LE_BOM) {
        return TextEncoding::Utf16Le;
    }
    if bytes.starts_with(UTF16BE_BOM) {
        return TextEncoding::Utf16Be;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return TextEncoding::Utf8;
    }

    let sample = &bytes[..bytes.len().min(DETECT_SAMPLE_LIMIT)];
    if let Some(utf16) = detect_bomless_utf16(sample) {
        return utf16;
    }

    let (sjis_text, sjis_err) = SHIFT_JIS.decode_without_bom_handling(sample);
    let (euc_text, euc_err) = EUC_JP.decode_without_bom_handling(sample);

    match (sjis_err, euc_err) {
        (false, true) => TextEncoding::ShiftJis,
        (true, false) => TextEncoding::EucJp,
        _ => {
            let sjis_score = score_japanese_text(&sjis_text);
            let euc_score = score_japanese_text(&euc_text);
            if euc_score > sjis_score {
                TextEncoding::EucJp
            } else {
                TextEncoding::ShiftJis
            }
        }
    }
}

fn detect_bomless_utf16(sample: &[u8]) -> Option<TextEncoding> {
    let check_len = sample.len().min(4096);
    if check_len < 4 || !check_len.is_multiple_of(2) {
        return None;
    }
    let mut even_nuls = 0usize;
    let mut odd_nuls = 0usize;
    for (idx, &b) in sample[..check_len].iter().enumerate() {
        if b == 0 {
            if idx % 2 == 0 {
                even_nuls += 1;
            } else {
                odd_nuls += 1;
            }
        }
    }
    let pairs = check_len / 2;
    let threshold = (pairs / 4).max(2);
    if odd_nuls >= threshold && odd_nuls > even_nuls * 3 {
        Some(TextEncoding::Utf16Le)
    } else if even_nuls >= threshold && even_nuls > odd_nuls * 3 {
        Some(TextEncoding::Utf16Be)
    } else {
        None
    }
}

fn score_japanese_text(text: &str) -> i64 {
    let mut score = 0i64;
    for ch in text.chars() {
        match ch {
            '\u{FFFD}' => score -= 20,
            '\u{3040}'..='\u{309F}' => score += 4, // Hiragana
            '\u{30A0}'..='\u{30FF}' => score += 3, // Katakana
            '\u{4E00}'..='\u{9FFF}' => score += 2, // CJK Unified Ideographs
            '\u{3000}'..='\u{303F}' | '\u{FF01}'..='\u{FF5E}' => score += 2, // Fullwidth punctuation/ASCII
            '\n' | '\r' | '\t' | ' '..='~' => score += 1,
            c if c.is_control() => score -= 5,
            _ => {}
        }
    }
    score
}

/// Decodes raw bytes with the specified `TextEncoding`, stripping leading BOM when applicable.
/// Returns `(decoded_string, had_decode_errors)`.
pub fn decode_bytes(bytes: &[u8], encoding: TextEncoding) -> (String, bool) {
    match encoding {
        TextEncoding::Utf8 => {
            let (cow, had_errors) = UTF_8.decode_without_bom_handling(bytes);
            (cow.into_owned(), had_errors)
        }
        TextEncoding::Utf8Bom => {
            let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
            let (cow, had_errors) = UTF_8.decode_without_bom_handling(body);
            (cow.into_owned(), had_errors)
        }
        TextEncoding::ShiftJis => {
            let (cow, had_errors) = SHIFT_JIS.decode_without_bom_handling(bytes);
            (cow.into_owned(), had_errors)
        }
        TextEncoding::EucJp => {
            let (cow, had_errors) = EUC_JP.decode_without_bom_handling(bytes);
            (cow.into_owned(), had_errors)
        }
        TextEncoding::Utf16Le => {
            let body = bytes.strip_prefix(UTF16LE_BOM).unwrap_or(bytes);
            let (cow, had_errors) = UTF_16LE.decode_without_bom_handling(body);
            (cow.into_owned(), had_errors)
        }
        TextEncoding::Utf16Be => {
            let body = bytes.strip_prefix(UTF16BE_BOM).unwrap_or(bytes);
            let (cow, had_errors) = UTF_16BE.decode_without_bom_handling(body);
            (cow.into_owned(), had_errors)
        }
    }
}

/// Encodes `text` into bytes using `encoding`.
/// Returns `(encoded_bytes, had_unmappable_characters)`.
pub fn encode_text(text: &str, encoding: TextEncoding) -> (Vec<u8>, bool) {
    match encoding {
        TextEncoding::Utf8 => (text.as_bytes().to_vec(), false),
        TextEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(UTF8_BOM.len() + text.len());
            out.extend_from_slice(UTF8_BOM);
            out.extend_from_slice(text.as_bytes());
            (out, false)
        }
        TextEncoding::ShiftJis => {
            let (cow, _, had_unmappable) = SHIFT_JIS.encode(text);
            (cow.into_owned(), had_unmappable)
        }
        TextEncoding::EucJp => {
            let (cow, _, had_unmappable) = EUC_JP.encode(text);
            (cow.into_owned(), had_unmappable)
        }
        TextEncoding::Utf16Le => {
            let mut out = Vec::with_capacity(UTF16LE_BOM.len() + text.len() * 2);
            out.extend_from_slice(UTF16LE_BOM);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            (out, false)
        }
        TextEncoding::Utf16Be => {
            let mut out = Vec::with_capacity(UTF16BE_BOM.len() + text.len() * 2);
            out.extend_from_slice(UTF16BE_BOM);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            (out, false)
        }
    }
}

/// Detects the dominant line ending in `text` and whether multiple line ending kinds are mixed.
pub fn detect_line_ending(text: &str) -> (LineEndingKind, bool) {
    let bytes = text.as_bytes();
    let mut lf = 0usize;
    let mut crlf = 0usize;
    let mut cr = 0usize;

    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    crlf += 1;
                    i += 2;
                } else {
                    cr += 1;
                    i += 1;
                }
            }
            b'\n' => {
                lf += 1;
                i += 1;
            }
            _ => i += 1,
        }
    }

    let kinds_present = usize::from(lf > 0) + usize::from(crlf > 0) + usize::from(cr > 0);
    if kinds_present == 0 {
        return (LineEndingKind::Lf, false);
    }

    let dominant = if crlf >= lf && crlf >= cr {
        LineEndingKind::CrLf
    } else if lf >= cr {
        LineEndingKind::Lf
    } else {
        LineEndingKind::Cr
    };
    (dominant, kinds_present > 1)
}

/// Converts all line endings (`\r\n`, `\n`, `\r`) in `text` to `target` in a single pass.
pub fn convert_line_endings(text: &str, target: LineEndingKind) -> String {
    let replacement = target.as_str();
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push_str(replacement);
        } else if ch == '\n' {
            out.push_str(replacement);
        } else {
            out.push(ch);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_and_round_trip_all_supported_encodings() {
        let sample = "こんにちは、Rustpad！\n日本語テキストの確認です。\nABC 123";

        for encoding in TextEncoding::ALL {
            let (bytes, had_unmappable) = encode_text(sample, encoding);
            assert!(!had_unmappable, "unexpected unmappable for {:?}", encoding);

            let detected = detect_encoding(&bytes);
            assert_eq!(detected, encoding, "detection mismatch for {:?}", encoding);

            let (decoded, had_errors) = decode_bytes(&bytes, detected);
            assert!(!had_errors, "decode error for {:?}", encoding);
            assert_eq!(decoded, sample, "round-trip mismatch for {:?}", encoding);
        }
    }

    #[test]
    fn encode_text_should_flag_unmappable_characters_for_shift_jis() {
        let (_, unmappable) = encode_text("Hello 🚀", TextEncoding::ShiftJis);
        assert!(unmappable);

        let (_, unmappable_utf8) = encode_text("Hello 🚀", TextEncoding::Utf8);
        assert!(!unmappable_utf8);
    }

    #[test]
    fn detect_line_ending_should_identify_single_and_mixed_endings() {
        assert_eq!(detect_line_ending("no newline"), (LineEndingKind::Lf, false));
        assert_eq!(detect_line_ending("a\nb\nc\n"), (LineEndingKind::Lf, false));
        assert_eq!(
            detect_line_ending("a\r\nb\r\n"),
            (LineEndingKind::CrLf, false)
        );
        assert_eq!(detect_line_ending("a\rb\r"), (LineEndingKind::Cr, false));
        assert_eq!(
            detect_line_ending("a\r\nb\r\nc\n"),
            (LineEndingKind::CrLf, true)
        );
    }

    #[test]
    fn convert_line_endings_should_normalize_mixed_endings_without_doubling() {
        let mixed = "line1\r\nline2\nline3\rline4";
        assert_eq!(
            convert_line_endings(mixed, LineEndingKind::Lf),
            "line1\nline2\nline3\nline4"
        );
        assert_eq!(
            convert_line_endings(mixed, LineEndingKind::CrLf),
            "line1\r\nline2\r\nline3\r\nline4"
        );
        assert_eq!(
            convert_line_endings(mixed, LineEndingKind::Cr),
            "line1\rline2\rline3\rline4"
        );
    }
}
