pub mod cache;
pub mod config;
pub mod github;
pub mod http;
pub mod twitter;

/// Slice by Unicode scalar values, matching Python's string limits.
pub fn take_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}
