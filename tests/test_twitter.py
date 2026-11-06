from __future__ import annotations

import asyncio
from typing import Any

import pytest

from utils.twitter import (
    FxTwitterClient,
    TweetReference,
    TwitterPost,
    build_tweet_payload,
    extract_tweet_urls,
    format_tweet_text,
    parse_url,
)


class FakeResponse:
    def __init__(self, status: int, data: Any = None) -> None:
        self.status = status
        self._data = data

    async def __aenter__(self) -> FakeResponse:
        return self

    async def __aexit__(self, *args: object) -> None:
        return None

    async def json(self, content_type: str | None = None) -> Any:
        if isinstance(self._data, Exception):
            raise self._data
        return self._data


class FakeSession:
    def __init__(self, responses: list[FakeResponse]) -> None:
        self.responses = list(responses)
        self.urls: list[str] = []

    def get(self, url: str, **kwargs: object) -> FakeResponse:
        self.urls.append(url)
        return self.responses.pop(0)


def _reference() -> TweetReference:
    return TweetReference(
        username="alice",
        tweet_id="123",
        url="https://x.com/alice/status/123",
    )


def _post(**overrides: Any) -> TwitterPost:
    data = {
        "tweet_id": "123",
        "url": "https://x.com/alice/status/123",
        "author_name": "Alice",
        "author_username": "alice",
        "text": "hello",
    }
    data.update(overrides)
    return TwitterPost(**data)


@pytest.mark.parametrize(
    "url",
    [
        "https://x.com/alice/status/123",
        "https://twitter.com/alice/status/123",
        "https://mobile.twitter.com/alice/status/123",
        "https://www.x.com/alice/statuses/123?s=20",
        "https://fxtwitter.com/alice/status/123",
        "https://vxtwitter.com/alice/status/123",
        "https://x.com/alice/status/123/photo/1",
    ],
)
def test_parse_url_variants(url: str) -> None:
    reference = parse_url(url)

    assert reference is not None
    assert reference.username == "alice"
    assert reference.tweet_id == "123"
    assert reference.url == "https://x.com/alice/status/123"


@pytest.mark.parametrize(
    "url",
    [
        "https://x.com/alice",
        "https://x.com/alice/status/not-a-number",
        "https://example.com/alice/status/123",
    ],
)
def test_parse_invalid_urls(url: str) -> None:
    assert parse_url(url) is None


def test_extract_tweet_urls_deduplicates() -> None:
    text = "https://x.com/alice/status/123 and https://twitter.com/alice/status/123."

    references = extract_tweet_urls(text)

    assert len(references) == 1
    assert references[0].tweet_id == "123"


def test_from_api_reads_text_media_and_quote() -> None:
    data = {
        "code": 200,
        "tweet": {
            "text": "hello world",
            "url": "https://x.com/alice/status/123",
            "author": {"name": "Alice", "screen_name": "alice"},
            "replying_to": "bob",
            "media": {
                "photos": [{"url": "https://example.com/photo.jpg"}],
                "videos": [{"url": "https://example.com/video.mp4"}],
            },
            "quote": {
                "text": "quoted text",
                "author": {"name": "Bob", "screen_name": "bob"},
                "media": {"photos": [{"url": "https://example.com/quote.jpg"}]},
            },
            "likes": 10,
            "replies": "2",
            "retweets": 3,
            "views": 1000,
        },
    }

    post = TwitterPost.from_api(data, _reference())

    assert post is not None
    assert post.author_name == "Alice"
    assert post.author_username == "alice"
    assert post.replying_to == "bob"
    assert post.quote_author == "Bob"
    assert post.quote_username == "bob"
    assert post.quote_text == "quoted text"
    assert post.media_urls == (
        "https://example.com/photo.jpg",
        "https://example.com/video.mp4",
        "https://example.com/quote.jpg",
    )
    assert post.likes == 10
    assert post.replies == 2
    assert post.retweets == 3
    assert post.views == 1000


def test_from_api_allows_text_only_posts() -> None:
    data = {
        "code": 200,
        "tweet": {
            "text": "just text",
            "author": {"name": "Alice", "screen_name": "alice"},
        },
    }

    post = TwitterPost.from_api(data, _reference())

    assert post is not None
    assert post.text == "just text"
    assert post.has_media is False


def test_from_api_returns_none_for_empty_posts() -> None:
    assert TwitterPost.from_api({"code": 200, "tweet": {}}, _reference()) is None
    assert TwitterPost.from_api({}, _reference()) is None


def test_format_tweet_text_escapes_mentions() -> None:
    text = format_tweet_text(_post(text="@everyone hello"))

    assert "@everyone" not in text
    assert "Alice" in text
    assert "View on X" in text


def test_format_tweet_text_includes_quote_and_stats() -> None:
    text = format_tweet_text(
        _post(
            quote_author="Bob",
            quote_username="bob",
            quote_text="quoted text",
            likes=10,
            retweets=2,
        )
    )

    assert "> **Bob** (@bob)" in text
    assert "quoted text" in text
    assert "10 likes" in text
    assert "2 reposts" in text


def test_format_tweet_text_respects_max_chars() -> None:
    text = format_tweet_text(_post(text="x" * 500), max_chars=100)

    assert len(text) <= 100
    assert text.endswith("…")


def test_build_tweet_payload_with_media() -> None:
    post = _post(
        photo_urls=("https://example.com/photo.jpg",),
        video_urls=("https://example.com/video.mp4",),
    )

    payload = build_tweet_payload(post, 42)

    assert payload["flags"] == 32768
    assert payload["allowed_mentions"] == {"parse": []}
    assert payload["message_reference"]["message_id"] == "42"
    assert payload["message_reference"]["fail_if_not_exists"] is False

    container = payload["components"][0]
    assert container["type"] == 17
    assert container["accent_color"] == 0x1DA1F2
    assert [component["type"] for component in container["components"]] == [10, 12]

    media = container["components"][1]["items"]
    assert media == [
        {"media": {"url": "https://example.com/photo.jpg"}},
        {"media": {"url": "https://example.com/video.mp4"}},
    ]


def test_build_tweet_payload_without_media() -> None:
    payload = build_tweet_payload(_post(), 42)

    container = payload["components"][0]
    assert [component["type"] for component in container["components"]] == [10]


async def test_fx_client_returns_post() -> None:
    data = {
        "code": 200,
        "tweet": {
            "text": "hello",
            "author": {"name": "Alice", "screen_name": "alice"},
        },
    }
    session = FakeSession([FakeResponse(200, data)])
    client = FxTwitterClient(session, retries=0)  # type: ignore[arg-type]

    post = await client.fetch(_reference())

    assert post is not None
    assert post.text == "hello"
    assert session.urls == ["https://api.fxtwitter.com/alice/status/123"]


async def test_fx_client_returns_none_for_not_found() -> None:
    session = FakeSession([FakeResponse(404)])
    client = FxTwitterClient(session, retries=0)  # type: ignore[arg-type]

    assert await client.fetch(_reference()) is None


async def test_fx_client_retries_server_errors(monkeypatch: pytest.MonkeyPatch) -> None:
    class FakeAsyncio:
        TimeoutError = asyncio.TimeoutError

        @staticmethod
        async def sleep(*args: object) -> None:
            return None

    monkeypatch.setattr("utils.twitter.asyncio", FakeAsyncio)

    data = {
        "code": 200,
        "tweet": {
            "text": "hello",
            "author": {"name": "Alice", "screen_name": "alice"},
        },
    }
    session = FakeSession([FakeResponse(500), FakeResponse(200, data)])
    client = FxTwitterClient(session, retries=1)  # type: ignore[arg-type]

    post = await client.fetch(_reference())

    assert post is not None
    assert len(session.urls) == 2
