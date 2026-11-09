use crate::{http::Fetcher, take_chars};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};
use url::Url;

static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^L([0-9]+)(?:C([0-9]+))?(?:-L([0-9]+)(?:C([0-9]+))?)?$").unwrap()
});
static URLS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)https?://(?:www\.)?github\.com/[^\s<>"'`]+"#).unwrap());
pub const TRAILING: &str = ".,;:!?)]}'\"";
const TRUNCATED: &str = "\n*Snippet truncated.*";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub owner: String,
    pub repo: String,
    pub branch: String,
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub start_column: Option<usize>,
    pub end_column: Option<usize>,
}

impl Reference {
    pub fn location(&self) -> String {
        format!("{}/{}", self.branch, self.path)
    }
    pub fn raw_url(&self) -> Option<Url> {
        let mut url = Url::parse("https://raw.githubusercontent.com/").ok()?;
        // Encode each segment, so user input cannot change the host, query or fragment.
        url.path_segments_mut()
            .ok()?
            .clear()
            .push(&self.owner)
            .push(&self.repo)
            .extend(self.location().split('/'));
        Some(url)
    }
}

pub fn parse_url(input: &str) -> Option<Reference> {
    let url = Url::parse(input).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(url.host_str()?, "github.com" | "www.github.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let parts: Vec<String> = url
        .path()
        .trim_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .map(percent_decode)
        .collect();
    if parts.len() < 5 || parts[2] != "blob" {
        return None;
    }
    let mut rest = &parts[3..];
    if rest.len() >= 4 && rest[0] == "refs" && rest[1] == "heads" {
        rest = &rest[2..];
    }
    let captures = LINE.captures(url.fragment()?)?;
    let mut start = captures[1].parse::<usize>().ok()?;
    let mut end = captures
        .get(3)
        .map(|m| m.as_str())
        .unwrap_or(&captures[1])
        .parse::<usize>()
        .ok()?;
    if start == 0 || end == 0 {
        return None;
    }
    if end < start {
        std::mem::swap(&mut start, &mut end);
    }
    Some(Reference {
        owner: parts[0].clone(),
        repo: parts[1].clone(),
        branch: rest[0].clone(),
        path: rest[1..].join("/"),
        start,
        end,
        start_column: captures.get(2).and_then(|m| m.as_str().parse().ok()),
        end_column: captures.get(4).and_then(|m| m.as_str().parse().ok()),
    })
}

fn percent_decode(input: &str) -> String {
    percent_encoding::percent_decode_str(input)
        .decode_utf8_lossy()
        .into_owned()
}

pub fn extract_urls(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    URLS.find_iter(text)
        .map(|m| {
            m.as_str()
                .trim_end_matches(|c| TRAILING.contains(c))
                .to_owned()
        })
        .filter(|url| seen.insert(url.clone()))
        .collect()
}

pub fn language_for_path(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    match name.as_str() {
        "dockerfile" | "containerfile" => return "dockerfile",
        "makefile" | "gnumakefile" => return "makefile",
        _ => (),
    }
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default()
    {
        "bash" | "sh" | "zsh" => "bash",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" => "cpp",
        "cfg" | "ini" => "ini",
        "cs" => "csharp",
        "ex" | "exs" => "elixir",
        "htm" | "html" => "html",
        "js" | "mjs" => "javascript",
        "kt" | "kts" => "kotlin",
        "md" => "markdown",
        "pl" => "perl",
        "py" => "python",
        "rb" => "ruby",
        "rs" => "rust",
        "ts" => "typescript",
        "txt" => "text",
        "yaml" | "yml" => "yaml",
        "css" => "css",
        "dart" => "dart",
        "diff" => "diff",
        "go" => "go",
        "java" => "java",
        "json" => "json",
        "jsx" => "jsx",
        "lua" => "lua",
        "nix" => "nix",
        "php" => "php",
        "scss" => "scss",
        "sql" => "sql",
        "svelte" => "svelte",
        "swift" => "swift",
        "toml" => "toml",
        "tsx" => "tsx",
        "vue" => "vue",
        "xml" => "xml",
        _ => "",
    }
}

pub struct Snippet {
    pub reference: Reference,
    pub text: String,
    pub end: usize,
    pub truncated: bool,
}

pub fn select(
    reference: Reference,
    text: &str,
    max_lines: usize,
    max_chars: usize,
) -> Option<Snippet> {
    let lines = crate::split_lines(text);
    if reference.start == 0
        || reference.end < reference.start
        || reference.start > lines.len()
        || max_lines == 0
    {
        return None;
    }
    let end = reference
        .end
        .min(lines.len())
        .min(reference.start.saturating_add(max_lines - 1));
    let selected = lines[reference.start - 1..end].join("\n");
    let truncated = end < reference.end || selected.chars().count() > max_chars;
    let body = if selected.chars().count() > max_chars {
        take_chars(&selected, max_chars).trim_end().to_owned()
    } else {
        selected
    };
    Some(Snippet {
        reference,
        text: body,
        end,
        truncated,
    })
}

pub async fn fetch(
    reference: Reference,
    http: &Fetcher,
    token: Option<&str>,
    max_lines: usize,
    max_chars: usize,
) -> Option<Snippet> {
    let text = http.text(reference.raw_url()?, token).await?;
    select(reference, &text, max_lines, max_chars)
}

pub fn format(snippet: &Snippet, max_chars: usize) -> String {
    let r = &snippet.reference;
    let mut header = format!(
        "**{}/{}** `{}` (L{}-L{})",
        r.owner,
        r.repo,
        r.location().replace('`', "'"),
        r.start,
        snippet.end
    );
    if header.chars().count() > 300 {
        header = format!("{}...", take_chars(&header, 297).trim_end());
    }
    let longest = snippet
        .text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    // Extremely long runs must not make the delimiters themselves exceed Discord's limit.
    let fence = "`".repeat((longest + 1).clamp(3, (max_chars / 8).max(3)));
    let body_source = if longest + 1 > fence.len() {
        snippet.text.replace('`', "`\u{200b}")
    } else {
        snippet.text.clone()
    };
    let language = language_for_path(&r.path);
    let mut suffix = if snippet.truncated { TRUNCATED } else { "" };
    // Leave room for delimiters even for adversarially long URL headers.
    let reserve = 3 + fence.len() * 2 + language.len() + TRUNCATED.chars().count();
    if header.chars().count() + reserve > max_chars {
        header = take_chars(&header, max_chars.saturating_sub(reserve));
    }
    let overhead = header.chars().count() + 3 + fence.len() * 2 + language.len();
    let mut budget = max_chars.saturating_sub(overhead + suffix.chars().count());
    let body = if body_source.chars().count() > budget {
        suffix = TRUNCATED;
        budget = max_chars.saturating_sub(overhead + suffix.chars().count());
        if budget > 1 {
            format!("{}…", take_chars(&body_source, budget - 1).trim_end())
        } else {
            String::new()
        }
    } else {
        body_source
    };
    format!("{header}\n{fence}{language}\n{body}\n{fence}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_ranges_columns_slashes_and_encoded_paths() {
        let r =
            parse_url("https://github.com/o/r/blob/feat/thing/a.py?plain=1#L20C1-L10C5").unwrap();
        assert_eq!(
            (r.start, r.end, r.start_column, r.end_column),
            (10, 20, Some(1), Some(5))
        );
        assert_eq!(r.location(), "feat/thing/a.py");
        let r = parse_url("https://github.com/o/r/blob/refs/heads/main/a%20b%2B.py#L1").unwrap();
        assert_eq!(r.branch, "main");
        assert_eq!(r.path, "a b+.py");
        assert_eq!(
            r.raw_url().unwrap().as_str(),
            "https://raw.githubusercontent.com/o/r/main/a%20b+.py"
        );
        for url in [
            "https://gitlab.com/o/r/blob/main/a#L1",
            "https://github.com/o/r/blob/main/a",
            "https://github.com/o/r/blob/main/a#L0",
            "https://github.com/o/r/blob/main/a#L1-L0",
            "https://github.com/o/r/tree/main/a#L1",
            "https://github.com/o/r/blob/main/a#L9999999999999999999999999",
        ] {
            assert!(parse_url(url).is_none(), "{url}");
        }
    }
    #[test]
    fn extraction_and_selection() {
        assert_eq!(
            extract_urls(
                "(https://github.com/o/r/blob/main/a#L1), https://github.com/o/r/blob/main/a#L1."
            ),
            vec!["https://github.com/o/r/blob/main/a#L1"]
        );
        let r = parse_url("https://github.com/o/r/blob/main/a.py#L2-L9").unwrap();
        let snippet = select(r.clone(), "one\ntwo\nthree\n", 400, 1800).unwrap();
        assert_eq!(snippet.text, "two\nthree");
        assert_eq!(snippet.end, 3);
        assert!(snippet.truncated);
        assert!(select(r, "one", 400, 1800).is_none());
    }
    #[test]
    fn formatting_unicode_fences_and_limits() {
        let r = parse_url("https://github.com/o/r/blob/main/a.py#L1-L100").unwrap();
        let snippet = select(r.clone(), "```\nhello", 400, 1800).unwrap();
        assert!(format(&snippet, 1900).contains("````python"));
        for text in ["á😀".repeat(300), "`".repeat(8000)] {
            let snippet = select(r.clone(), &text, 400, 1800).unwrap();
            let output = format(&snippet, 200);
            assert!(output.chars().count() <= 200);
            assert!(output.contains("truncated"));
        }
        assert_eq!(language_for_path("Containerfile"), "dockerfile");
        assert_eq!(language_for_path("a.yml"), "yaml");
    }
}
