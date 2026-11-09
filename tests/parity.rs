//! Golden outputs captured from the Python implementation at 7720e42.
//! These fixtures keep compatibility tests independent of a Python runtime.
use klink::{github, twitter};
use serde_json::{Value, json};

fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/python-parity.json")).unwrap()
}

#[test]
fn github_references_match_python() {
    for case in fixtures()["github_parse"].as_array().unwrap() {
        let parsed = github::parse_url(case["url"].as_str().unwrap());
        let actual = parsed
            .map(|r| {
                json!({
                    "owner": r.owner, "repo": r.repo, "branch": r.branch, "path": r.path,
                    "start_line": r.start, "end_line": r.end,
                    "start_column": r.start_column, "end_column": r.end_column,
                })
            })
            .unwrap_or(Value::Null);
        assert_eq!(actual, case["expected"], "{}", case["url"]);
    }
}

#[test]
fn github_messages_and_languages_match_python() {
    let data = fixtures();
    for case in data["languages"].as_array().unwrap() {
        assert_eq!(
            github::language_for_path(case["path"].as_str().unwrap()),
            case["expected"].as_str().unwrap()
        );
    }
    for case in data["github_format"].as_array().unwrap() {
        let reference = github::parse_url("https://github.com/o/r/blob/main/app.py#L1-L2").unwrap();
        let snippet = github::Snippet {
            reference,
            text: case["body"].as_str().unwrap().into(),
            end: 2,
            truncated: case["truncated"].as_bool().unwrap(),
        };
        assert_eq!(
            github::format(&snippet, case["limit"].as_u64().unwrap() as usize),
            case["expected"].as_str().unwrap()
        );
    }
}

#[test]
fn twitter_messages_and_components_match_python() {
    let reference = twitter::parse_url("https://x.com/alice/status/123").unwrap();
    for case in fixtures()["twitter"].as_array().unwrap() {
        let post = twitter::Post::from_api(&case["data"], &reference).unwrap();
        assert_eq!(
            twitter::format(&post, 1500),
            case["expected_text"].as_str().unwrap()
        );
        assert_eq!(
            twitter::payload(&post, 42, 1500, true),
            case["expected_payload"]
        );
    }
}
