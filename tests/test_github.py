from __future__ import annotations

import pytest

from utils.github import (
    GitHubReference,
    Snippet,
    extract_github_urls,
    fetch_snippet,
    format_snippet,
    language_for_path,
    parse_url,
)


class FakeResponse:
    def __init__(self, status: int, text: str = "") -> None:
        self.status = status
        self._text = text

    async def __aenter__(self) -> FakeResponse:
        return self

    async def __aexit__(self, *args: object) -> None:
        return None

    async def text(self) -> str:
        return self._text


class FakeSession:
    def __init__(self, responses: list[FakeResponse]) -> None:
        self.responses = list(responses)
        self.urls: list[str] = []

    def get(self, url: str, **kwargs: object) -> FakeResponse:
        self.urls.append(url)
        return self.responses.pop(0)


def test_parse_simple_url() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/main/src/app.py#L10")

    assert reference == GitHubReference(
        owner="owner",
        repo="repo",
        branch="main",
        path="src/app.py",
        start_line=10,
        end_line=10,
    )


def test_parse_line_range_and_columns() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/main/src/app.py#L10C1-L20C5")

    assert reference is not None
    assert reference.start_line == 10
    assert reference.end_line == 20
    assert reference.start_column == 1
    assert reference.end_column == 5


def test_parse_query_and_fragment() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/main/src/app.py?plain=1#L3-L4")

    assert reference is not None
    assert reference.start_line == 3
    assert reference.end_line == 4


def test_parse_reversed_range() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/main/app.py#L20-L10")

    assert reference is not None
    assert reference.start_line == 10
    assert reference.end_line == 20


def test_parse_branch_with_slash() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/feat/thing/src/app.py#L1-L2")

    assert reference is not None
    assert reference.branch == "feat"
    assert reference.path == "thing/src/app.py"
    assert reference.location == "feat/thing/src/app.py"


def test_parse_refs_heads() -> None:
    reference = parse_url("https://github.com/owner/repo/blob/refs/heads/main/src/app.py#L2")

    assert reference is not None
    assert reference.branch == "main"
    assert reference.path == "src/app.py"


@pytest.mark.parametrize(
    "url",
    [
        "https://github.com/owner/repo",
        "https://github.com/owner/repo/tree/main/src",
        "https://github.com/owner/repo/blob/main/src/app.py",
        "https://gitlab.com/owner/repo/blob/main/src/app.py#L1",
        "https://github.com/owner/repo/blob/main/app.py#L0",
        "https://github.com/owner/repo/blob/main/app.py#L10-L0",
    ],
)
def test_parse_invalid_urls(url: str) -> None:
    assert parse_url(url) is None


def test_extract_github_urls_strips_punctuation_and_deduplicates() -> None:
    text = (
        "See https://github.com/o/r/blob/main/a.py#L1-L2, "
        "and (https://github.com/o/r/blob/main/a.py#L1-L2)."
    )

    assert extract_github_urls(text) == ["https://github.com/o/r/blob/main/a.py#L1-L2"]


def test_extract_github_urls_preserves_order() -> None:
    text = "https://github.com/o/r/blob/main/a.py#L1 https://github.com/o/r/blob/main/b.py#L2"

    assert extract_github_urls(text) == [
        "https://github.com/o/r/blob/main/a.py#L1",
        "https://github.com/o/r/blob/main/b.py#L2",
    ]


@pytest.mark.parametrize(
    ("path", "language"),
    [
        ("src/app.py", "python"),
        ("src/app.ts", "typescript"),
        ("src/app.tsx", "tsx"),
        ("src/app.rs", "rust"),
        ("src/app.yml", "yaml"),
        ("Dockerfile", "dockerfile"),
        ("Makefile", "makefile"),
        ("src/unknown.zzz", ""),
    ],
)
def test_language_for_path(path: str, language: str) -> None:
    assert language_for_path(path) == language


def _snippet(text: str, *, truncated: bool = False) -> Snippet:
    reference = parse_url("https://github.com/o/r/blob/main/app.py#L1-L2")
    assert reference is not None
    return Snippet(
        reference=reference,
        text=text,
        language="python",
        start_line=1,
        end_line=2,
        truncated=truncated,
    )


def test_format_snippet_uses_language_and_fence() -> None:
    formatted = format_snippet(_snippet("print('hi')"))

    assert "```python" in formatted
    assert "print('hi')" in formatted
    assert "o/r" in formatted
    assert "main/app.py" in formatted


def test_format_snippet_escapes_inner_fences() -> None:
    formatted = format_snippet(_snippet("```"))

    assert "````python" in formatted


def test_format_snippet_marks_truncation() -> None:
    formatted = format_snippet(_snippet("x" * 500, truncated=True))

    assert "truncated" in formatted.lower()


def test_format_snippet_respects_max_chars() -> None:
    formatted = format_snippet(_snippet("x" * 500), max_chars=200)

    assert len(formatted) <= 200
    assert "truncated" in formatted.lower()


async def test_fetch_snippet_returns_requested_lines() -> None:
    reference = parse_url("https://github.com/o/r/blob/main/app.py#L2-L3")
    assert reference is not None
    session = FakeSession([FakeResponse(200, "one\ntwo\nthree\n")])

    snippet = await fetch_snippet(reference, session, retries=0, request_timeout=1)  # type: ignore[arg-type]

    assert snippet is not None
    assert snippet.text == "two\nthree"
    assert snippet.language == "python"
    assert snippet.start_line == 2
    assert snippet.end_line == 3
    assert snippet.truncated is False
    assert session.urls == ["https://raw.githubusercontent.com/o/r/main/app.py"]


async def test_fetch_snippet_returns_none_for_missing_file() -> None:
    reference = parse_url("https://github.com/o/r/blob/main/app.py#L1")
    assert reference is not None
    session = FakeSession([FakeResponse(404)])

    snippet = await fetch_snippet(reference, session, retries=0, request_timeout=1)  # type: ignore[arg-type]

    assert snippet is None


async def test_fetch_snippet_truncates_lines() -> None:
    reference = parse_url("https://github.com/o/r/blob/main/app.py#L1-L100")
    assert reference is not None
    session = FakeSession([FakeResponse(200, "\n".join(str(i) for i in range(100)))])

    snippet = await fetch_snippet(
        reference,
        session,
        retries=0,
        request_timeout=1,
        max_lines=5,
    )  # type: ignore[arg-type]

    assert snippet is not None
    assert snippet.end_line == 5
    assert snippet.truncated is True
    assert snippet.text.splitlines() == ["0", "1", "2", "3", "4"]


async def test_fetch_snippet_returns_none_when_line_is_out_of_range() -> None:
    reference = parse_url("https://github.com/o/r/blob/main/app.py#L10")
    assert reference is not None
    session = FakeSession([FakeResponse(200, "one\ntwo\n")])

    snippet = await fetch_snippet(reference, session, retries=0, request_timeout=1)  # type: ignore[arg-type]

    assert snippet is None
