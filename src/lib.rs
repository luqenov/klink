pub mod bot;
pub mod cache;
pub mod config;
pub mod github;
pub mod http;
pub mod twitter;

/// Slice by Unicode scalar values, matching Python's string limits.
pub fn take_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// Match Python str.splitlines(), including lone CR and Unicode line separators.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if matches!(
            ch,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            lines.push(&text[start..index]);
            start = index + ch.len_utf8();
            if ch == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
                chars.next();
                start += 1;
            }
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

#[cfg(test)]
mod tests {
    #[test]
    fn python_line_boundaries_and_unicode_slicing() {
        assert_eq!(
            super::split_lines("a\r\nb\rc\nd\u{85}e\u{2028}f\u{2029}"),
            vec!["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(super::split_lines("\n\n"), vec!["", ""]);
        assert!(super::split_lines("").is_empty());
        assert_eq!(super::take_chars("😀漢á", 2), "😀漢");
    }
}
