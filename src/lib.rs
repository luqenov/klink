pub mod cache;
pub mod config;

/// Slice by Unicode scalar values, matching Python's string limits.
pub fn take_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}
