"""Twitter/X URL parsing, fxtwitter client and message formatting."""

from __future__ import annotations

import asyncio
import logging
import re
from dataclasses import dataclass
from typing import Any
from urllib.parse import urlparse

import aiohttp
import discord

logger = logging.getLogger(__name__)

USER_AGENT = "klink/0.2 (+https://codeberg.org/luqenov/klink)"
API_BASE = "https://api.fxtwitter.com"
TWITTER_HOSTS = {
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
}
_TWEET_PATH_RE = re.compile(
    r"^/(?P<username>[A-Za-z0-9_]{1,15})/status(?:es)?/(?P<tweet_id>\d+)",
    re.IGNORECASE,
)
_URL_RE = re.compile(r"https?://[^\s<>\"'`]+", re.IGNORECASE)
_TRAILING_PUNCTUATION = ".,;:!?)]}'\""


@dataclass(frozen=True, slots=True)
class TweetReference:
    """A parsed Twitter/X status URL."""

    username: str
    tweet_id: str
    url: str


@dataclass(frozen=True, slots=True)
class TwitterPost:
    """The subset of a fxtwitter response that klink renders."""

    tweet_id: str
    url: str
    author_name: str
    author_username: str
    text: str
    replying_to: str | None = None
    photo_urls: tuple[str, ...] = ()
    video_urls: tuple[str, ...] = ()
    quote_author: str | None = None
    quote_username: str | None = None
    quote_text: str | None = None
    quote_photo_urls: tuple[str, ...] = ()
    quote_video_urls: tuple[str, ...] = ()
    likes: int | None = None
    replies: int | None = None
    retweets: int | None = None
    views: int | None = None

    @property
    def media_urls(self) -> tuple[str, ...]:
        """All photo and video URLs, without duplicates."""
        return tuple(
            dict.fromkeys(
                (
                    *self.photo_urls,
                    *self.video_urls,
                    *self.quote_photo_urls,
                    *self.quote_video_urls,
                )
            )
        )

    @property
    def has_media(self) -> bool:
        return bool(self.media_urls)

    @classmethod
    def from_api(cls, data: dict[str, Any], reference: TweetReference) -> TwitterPost | None:
        """Build a post from a fxtwitter JSON payload."""
        tweet = _mapping(data.get("tweet"))
        if not tweet:
            return None

        author = _mapping(tweet.get("author"))
        media = _mapping(tweet.get("media"))
        photos = _media_urls(media, "photos")
        videos = _media_urls(media, "videos")

        quote = _mapping(tweet.get("quote"))
        quote_author = _mapping(quote.get("author"))
        quote_media = _mapping(quote.get("media"))
        quote_photos = _media_urls(quote_media, "photos") if quote else ()
        quote_videos = _media_urls(quote_media, "videos") if quote else ()

        text = _text(tweet.get("text"))
        quote_text = _text(quote.get("text"))
        if (
            not text
            and not photos
            and not videos
            and not quote_text
            and not quote_photos
            and not quote_videos
        ):
            return None

        return cls(
            tweet_id=reference.tweet_id,
            url=_text(tweet.get("url")) or reference.url,
            author_name=_text(author.get("name")) or reference.username,
            author_username=_text(author.get("screen_name")) or reference.username,
            text=text,
            replying_to=_text(tweet.get("replying_to")) or None,
            photo_urls=photos,
            video_urls=videos,
            quote_author=_text(quote_author.get("name")) or None,
            quote_username=_text(quote_author.get("screen_name")) or None,
            quote_text=quote_text or None,
            quote_photo_urls=quote_photos,
            quote_video_urls=quote_videos,
            likes=_int(tweet.get("likes")),
            replies=_int(tweet.get("replies")),
            retweets=_int(tweet.get("retweets")),
            views=_int(tweet.get("views")),
        )


def parse_url(url: str) -> TweetReference | None:
    """Parse a Twitter/X status URL."""
    parsed = urlparse(url)
    if parsed.netloc.lower() not in TWITTER_HOSTS:
        return None

    match = _TWEET_PATH_RE.match(parsed.path)
    if not match:
        return None

    username = match.group("username")
    tweet_id = match.group("tweet_id")
    return TweetReference(
        username=username,
        tweet_id=tweet_id,
        url=f"https://x.com/{username}/status/{tweet_id}",
    )


def extract_tweet_urls(text: str) -> list[TweetReference]:
    """Extract unique tweet references from a message, preserving their order."""
    references: list[TweetReference] = []
    seen: set[tuple[str, str]] = set()
    for match in _URL_RE.finditer(text):
        url = match.group(0).rstrip(_TRAILING_PUNCTUATION)
        reference = parse_url(url)
        if reference is None:
            continue
        key = (reference.username.lower(), reference.tweet_id)
        if key in seen:
            continue
        seen.add(key)
        references.append(reference)
    return references


class FxTwitterClient:
    """Small async client for the public fxtwitter API."""

    def __init__(
        self,
        session: aiohttp.ClientSession,
        *,
        timeout: float = 10.0,
        retries: int = 2,
    ) -> None:
        self._session = session
        self._timeout = timeout
        self._retries = max(0, retries)

    async def fetch(self, reference: TweetReference) -> TwitterPost | None:
        api_url = f"{API_BASE}/{reference.username}/status/{reference.tweet_id}"
        for attempt in range(self._retries + 1):
            try:
                request_timeout = aiohttp.ClientTimeout(total=self._timeout)
                async with self._session.get(
                    api_url,
                    headers={"User-Agent": USER_AGENT, "Accept": "application/json"},
                    timeout=request_timeout,
                ) as response:
                    if response.status == 200:
                        try:
                            data = await response.json(content_type=None)
                        except (ValueError, aiohttp.ContentTypeError):
                            logger.warning("Invalid JSON from fxtwitter: %s", api_url)
                            return None
                        if isinstance(data, dict) and data.get("code") == 200:
                            return TwitterPost.from_api(data, reference)
                        return None
                    if response.status == 404:
                        return None
                    if response.status in {429, 500, 502, 503, 504} and attempt < self._retries:
                        await asyncio.sleep(0.5 * (2**attempt))
                        continue
                    logger.warning("fxtwitter request failed: %s (%s)", api_url, response.status)
                    return None
            except (TimeoutError, aiohttp.ClientError) as exc:
                if attempt < self._retries:
                    await asyncio.sleep(0.5 * (2**attempt))
                    continue
                logger.warning("fxtwitter request error: %s (%s)", api_url, exc)
                return None
        return None


def format_tweet_text(post: TwitterPost, *, max_chars: int = 1500) -> str:
    """Render the text portion of a tweet for a Components V2 message."""
    author = discord.utils.escape_markdown(post.author_name)
    username = discord.utils.escape_markdown(post.author_username)
    parts = [f"**{author}** (@{username})"]

    if post.replying_to:
        parts.append(f"Replying to @{discord.utils.escape_markdown(post.replying_to)}")
    if post.text:
        parts.append(discord.utils.escape_mentions(post.text))
    if post.quote_text and post.quote_author and post.quote_username:
        quote_author = discord.utils.escape_markdown(post.quote_author)
        quote_username = discord.utils.escape_markdown(post.quote_username)
        quoted = "\n> ".join(discord.utils.escape_mentions(post.quote_text).splitlines())
        parts.append(f"> **{quote_author}** (@{quote_username})\n> {quoted}")

    stats = _format_stats(post)
    if stats:
        parts.append(stats)

    parts.append(f"[View on X]({post.url})")
    text = "\n".join(parts)
    if len(text) > max_chars:
        text = text[: max(0, max_chars - 1)].rstrip() + "…"
    return text


def build_tweet_payload(
    post: TwitterPost,
    message_id: int,
    *,
    accent_color: int = 0x1DA1F2,
    max_chars: int = 1500,
) -> dict[str, Any]:
    """Build a Components V2 payload that replies to the original message."""
    components: list[dict[str, Any]] = [
        {"type": 10, "content": format_tweet_text(post, max_chars=max_chars)}
    ]

    media = post.media_urls[:10]
    if media:
        components.append({"type": 12, "items": [{"media": {"url": url}} for url in media]})

    return {
        "components": [
            {
                "type": 17,
                "accent_color": accent_color,
                "components": components,
            }
        ],
        "message_reference": {
            "message_id": str(message_id),
            "fail_if_not_exists": False,
        },
        "allowed_mentions": {"parse": []},
        "flags": 32768,
    }


def _format_stats(post: TwitterPost) -> str:
    stats: list[str] = []
    if post.likes is not None:
        stats.append(f"{post.likes:,} likes")
    if post.retweets is not None:
        stats.append(f"{post.retweets:,} reposts")
    if post.replies is not None:
        stats.append(f"{post.replies:,} replies")
    if post.views is not None:
        stats.append(f"{post.views:,} views")
    return " · ".join(stats)


def _mapping(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _text(value: Any) -> str:
    return value if isinstance(value, str) else ""


def _int(value: Any) -> int | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, str) and value.isdigit():
        return int(value)
    return None


def _media_urls(media: dict[str, Any], key: str) -> tuple[str, ...]:
    items = media.get(key)
    if not isinstance(items, list):
        return ()
    urls: list[str] = []
    for item in items:
        if not isinstance(item, dict):
            continue
        url = item.get("url")
        if isinstance(url, str) and url:
            urls.append(url)
    return tuple(urls)
