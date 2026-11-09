use crate::{github::TRAILING, http::Fetcher, take_chars};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::HashSet, sync::LazyLock};
use url::Url;

static URLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>"'`]+"#).unwrap());
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^/([A-Za-z0-9_]{1,15})/status(?:es)?/([0-9]+)").unwrap());
static MENTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@(everyone|here|[!&]?[0-9]{17,20})").unwrap());
static MARKDOWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)(?P<url><[^: >]+:\/[^ >]+>|(?:https?|steam):\/\/[^\s<]+[^<.,:;"'\]\s])|(?P<markdown>[_\\~|*`]|^>(?:>>)?\s|\[.+\]\(.+\)|^#{1,3}|^\s*-)"#
).unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub username: String,
    pub id: String,
    pub url: String,
}

pub fn parse_url(input: &str) -> Option<Reference> {
    let url = Url::parse(input).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    if ![
        "twitter.com",
        "www.twitter.com",
        "mobile.twitter.com",
        "x.com",
        "www.x.com",
        "mobile.x.com",
        "fxtwitter.com",
        "www.fxtwitter.com",
        "vxtwitter.com",
        "www.vxtwitter.com",
    ]
    .contains(&url.host_str()?)
    {
        return None;
    }
    let captures = PATH.captures(url.path())?;
    let username = captures[1].to_owned();
    let id = captures[2].to_owned();
    Some(Reference {
        url: format!("https://x.com/{username}/status/{id}"),
        username,
        id,
    })
}

pub fn extract_urls(text: &str) -> Vec<Reference> {
    let mut seen = HashSet::new();
    URLS.find_iter(text)
        .filter_map(|m| parse_url(m.as_str().trim_end_matches(|c| TRAILING.contains(c))))
        .filter(|r| seen.insert((r.username.to_lowercase(), r.id.clone())))
        .collect()
}

pub struct Post {
    pub url: String,
    pub author: String,
    pub username: String,
    pub text: String,
    pub replying_to: String,
    pub quote_author: String,
    pub quote_username: String,
    pub quote_text: String,
    pub media: Vec<String>,
    pub stats: Vec<(String, &'static str)>,
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn media_urls(value: &Value) -> Vec<String> {
    ["photos", "videos"]
        .into_iter()
        .flat_map(|kind| value[kind].as_array().into_iter().flatten())
        .filter_map(|item| item["url"].as_str())
        .filter(|url| !url.is_empty())
        .map(str::to_owned)
        .collect()
}

fn stat(value: &Value) -> Option<String> {
    if value.is_i64() || value.is_u64() {
        return Some(value.to_string());
    }
    value
        .as_str()
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
}

impl Post {
    pub fn from_api(data: &Value, reference: &Reference) -> Option<Self> {
        let tweet = &data["tweet"];
        if !tweet.is_object() {
            return None;
        }
        let mut seen = HashSet::new();
        let media: Vec<_> = media_urls(&tweet["media"])
            .into_iter()
            .chain(media_urls(&tweet["quote"]["media"]))
            .filter(|url| seen.insert(url.clone()))
            .collect();
        let body = text(&tweet["text"]);
        let quote_text = text(&tweet["quote"]["text"]);
        if body.is_empty() && quote_text.is_empty() && media.is_empty() {
            return None;
        }
        let fallback = |v: &Value, default: &str| {
            let value = text(v);
            if value.is_empty() {
                default.to_owned()
            } else {
                value
            }
        };
        Some(Self {
            url: fallback(&tweet["url"], &reference.url),
            author: fallback(&tweet["author"]["name"], &reference.username),
            username: fallback(&tweet["author"]["screen_name"], &reference.username),
            text: body,
            replying_to: text(&tweet["replying_to"]),
            quote_author: text(&tweet["quote"]["author"]["name"]),
            quote_username: text(&tweet["quote"]["author"]["screen_name"]),
            quote_text,
            media,
            stats: [
                ("likes", "likes"),
                ("retweets", "reposts"),
                ("replies", "replies"),
                ("views", "views"),
            ]
            .into_iter()
            .filter_map(|(key, label)| stat(&tweet[key]).map(|v| (v, label)))
            .collect(),
        })
    }
}

pub async fn fetch(reference: &Reference, http: &Fetcher) -> Option<Post> {
    let url = Url::parse(&format!(
        "https://api.fxtwitter.com/{}/status/{}",
        reference.username, reference.id
    ))
    .ok()?;
    let data: Value = serde_json::from_str(&http.text(url, None).await?).ok()?;
    if data["code"] != 200 {
        return None;
    }
    Post::from_api(&data, reference)
}

fn escape_markdown(text: &str) -> String {
    MARKDOWN
        .replace_all(text, |captures: &regex::Captures<'_>| {
            if let Some(url) = captures.name("url") {
                url.as_str().to_owned()
            } else {
                format!("\\{}", &captures["markdown"])
            }
        })
        .into_owned()
}

fn escape_mentions(text: &str) -> String {
    MENTION.replace_all(text, "@\u{200b}$1").into_owned()
}

fn comma_number(number: &str) -> String {
    let (sign, digits) = if let Some(digits) = number.strip_prefix('-') {
        ("-", digits)
    } else {
        ("", number)
    };
    let mut output = sign.to_owned();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            output.push(',');
        }
        output.push(c);
    }
    output
}

pub fn format(post: &Post, max_chars: usize) -> String {
    let mut parts = vec![format!(
        "**{}** (@{})",
        escape_markdown(&post.author),
        escape_markdown(&post.username)
    )];
    if !post.replying_to.is_empty() {
        parts.push(format!(
            "Replying to @{}",
            escape_markdown(&post.replying_to)
        ));
    }
    if !post.text.is_empty() {
        parts.push(escape_mentions(&post.text));
    }
    if !post.quote_text.is_empty()
        && !post.quote_author.is_empty()
        && !post.quote_username.is_empty()
    {
        let quote = escape_mentions(&post.quote_text)
            .lines()
            .collect::<Vec<_>>()
            .join("\n> ");
        parts.push(format!(
            "> **{}** (@{})\n> {quote}",
            escape_markdown(&post.quote_author),
            escape_markdown(&post.quote_username)
        ));
    }
    if !post.stats.is_empty() {
        parts.push(
            post.stats
                .iter()
                .map(|(n, label)| format!("{} {label}", comma_number(n)))
                .collect::<Vec<_>>()
                .join(" · "),
        );
    }
    parts.push(format!("[View on X]({})", post.url));
    let text = parts.join("\n");
    if text.chars().count() > max_chars {
        if max_chars == 0 {
            String::new()
        } else {
            format!("{}…", take_chars(&text, max_chars - 1).trim_end())
        }
    } else {
        text
    }
}

pub fn payload(post: &Post, message_id: u64, max_chars: usize, reply: bool) -> Value {
    let mut components = vec![json!({"type": 10, "content": format(post, max_chars)})];
    if !post.media.is_empty() {
        components.push(json!({"type": 12, "items": post.media.iter().take(10).map(|url| json!({"media": {"url": url}})).collect::<Vec<_>>() }));
    }
    let mut payload = json!({
        "components": [{"type": 17, "accent_color": 0x1DA1F2, "components": components}],
        "allowed_mentions": {"parse": []}, "flags": 32768
    });
    if reply {
        payload["message_reference"] =
            json!({"message_id": message_id.to_string(), "fail_if_not_exists": false});
    }
    payload
}

pub fn fallback(post: &Post, max_chars: usize) -> String {
    // Discord's plain content limit applies to text and media URLs together.
    let media = post
        .media
        .iter()
        .take(5)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    let budget = 2000usize.saturating_sub(media.chars().count() + usize::from(!media.is_empty()));
    let mut content = format(post, max_chars.min(budget));
    if !media.is_empty() {
        content.push('\n');
        content.push_str(&media);
    }
    take_chars(&content, 2000)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reference() -> Reference {
        parse_url("https://x.com/alice/status/123").unwrap()
    }
    fn fixture() -> Value {
        json!({"code":200, "tweet": {
            "text":"@everyone hello", "author":{"name":"Alice", "screen_name":"alice"}, "replying_to":"bob",
            "media":{"photos":[{"url":"https://example.com/p.jpg"}], "videos":[{"url":"https://example.com/v.mp4"}]},
            "quote":{"text":"quoted text", "author":{"name":"Bob", "screen_name":"bob"}, "media":{"photos":[{"url":"https://example.com/p.jpg"}]}},
            "likes":10, "replies":"2", "retweets":3, "views":1000
        }})
    }
    #[test]
    fn variants_and_deduplication() {
        for url in [
            "https://twitter.com/alice/status/123",
            "https://mobile.twitter.com/alice/status/123",
            "https://www.x.com/alice/statuses/123?s=20",
            "https://fxtwitter.com/alice/status/123",
            "https://vxtwitter.com/alice/status/123",
            "https://x.com/alice/status/123/photo/1",
        ] {
            assert_eq!(parse_url(url), Some(reference()));
        }
        for url in [
            "https://x.com/alice",
            "https://x.com/alice/status/abc",
            "https://example.com/alice/status/123",
            "https://x.com.evil.test/alice/status/123",
        ] {
            assert!(parse_url(url).is_none());
        }
        assert_eq!(
            extract_urls("https://x.com/alice/status/123 https://twitter.com/ALICE/status/123.")
                .len(),
            1
        );
    }
    #[test]
    fn parsing_and_formatting() {
        let post = Post::from_api(&fixture(), &reference()).unwrap();
        assert_eq!(post.media.len(), 2);
        let text = format(&post, 1500);
        assert!(!text.contains("@everyone"));
        assert!(text.contains("> **Bob** (@bob)"));
        assert!(text.contains("1,000 views"));
        assert!(text.contains("Replying to @bob"));
        assert!(format(&post, 20).chars().count() <= 20);
        assert!(format(&post, 20).ends_with('…'));
        assert!(Post::from_api(&json!({"tweet":{}}), &reference()).is_none());
        assert!(Post::from_api(&json!({"tweet":{"text":"hello"}}), &reference()).is_some());
        assert!(
            Post::from_api(
                &json!({"tweet":{"media":{"photos":[{"url":"https://example.com/a"}]}}}),
                &reference()
            )
            .is_some()
        );
        assert_eq!(stat(&json!(true)), None);
    }
    #[test]
    fn card_and_fallback_limits() {
        let mut post = Post::from_api(&fixture(), &reference()).unwrap();
        let payload = payload(&post, 42, 1500, true);
        assert_eq!(payload["flags"], 32768);
        assert_eq!(payload["message_reference"]["message_id"], "42");
        assert_eq!(payload["allowed_mentions"]["parse"], json!([]));
        assert_eq!(
            payload["components"][0]["components"][1]["items"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        post.text = "😀".repeat(5000);
        assert!(fallback(&post, 4000).chars().count() <= 2000);
        post.media.clear();
        let payload = super::payload(&post, 42, 1500, false);
        assert_eq!(
            payload["components"][0]["components"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(payload.get("message_reference").is_none());
    }
}
