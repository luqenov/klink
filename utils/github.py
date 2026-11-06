"""GitHub URL parsing and raw snippet fetching."""

from __future__ import annotations

import asyncio
import logging
import re
from dataclasses import dataclass
from urllib.parse import quote, unquote, urlparse

import aiohttp

logger = logging.getLogger(__name__)

USER_AGENT = "klink/0.2 (+https://codeberg.org/luqenov/klink)"
GITHUB_HOSTS = {"github.com", "www.github.com"}
TRUNCATED_MARKER = "\n*Snippet truncated.*"

LANGUAGE_BY_EXTENSION = {
    "bash": "bash",
    "c": "c",
    "cc": "cpp",
    "cfg": "ini",
    "cpp": "cpp",
    "cs": "csharp",
    "css": "css",
    "cxx": "cpp",
    "dart": "dart",
    "diff": "diff",
    "ex": "elixir",
    "exs": "elixir",
    "go": "go",
    "h": "c",
    "hpp": "cpp",
    "htm": "html",
    "html": "html",
    "ini": "ini",
    "java": "java",
    "js": "javascript",
    "json": "json",
    "jsx": "jsx",
    "kt": "kotlin",
    "kts": "kotlin",
    "lua": "lua",
    "md": "markdown",
    "mjs": "javascript",
    "nix": "nix",
    "php": "php",
    "pl": "perl",
    "py": "python",
    "rb": "ruby",
    "rs": "rust",
    "scss": "scss",
    "sh": "bash",
    "sql": "sql",
    "svelte": "svelte",
    "swift": "swift",
    "toml": "toml",
    "ts": "typescript",
    "tsx": "tsx",
    "txt": "text",
    "vue": "vue",
    "xml": "xml",
    "yaml": "yaml",
    "yml": "yaml",
    "zsh": "bash",
}

_URL_RE = re.compile(r"https?://(?:www\.)?github\.com/[^\s<>\"'`]+", re.IGNORECASE)
_TRAILING_PUNCTUATION = ".,;:!?)]}'\""
_LINE_RE = re.compile(
    r"L(?P<start>\d+)(?:C(?P<start_column>\d+))?"
    r"(?:-L(?P<end>\d+)(?:C(?P<end_column>\d+))?)?",
    re.IGNORECASE,
)


@dataclass(frozen=True, slots=True)
class GitHubReference:
    """A parsed GitHub blob URL pointing at one or more lines."""

    owner: str
    repo: str
    branch: str
    path: str
    start_line: int
    end_line: int
    start_column: int | None = None
    end_column: int | None = None

    @property
    def location(self) -> str:
        """The branch and path as they appear after ``/blob/``."""
        return f"{self.branch}/{self.path}"


@dataclass(frozen=True, slots=True)
class Snippet:
    """A fetched code snippet ready to be rendered."""

    reference: GitHubReference
    text: str
    language: str
    start_line: int
    end_line: int
    truncated: bool = False


def language_for_path(path: str) -> str:
    """Map a file path to a Discord code-fence language."""
    name = path.rsplit("/", 1)[-1].lower()
    if name in {"dockerfile", "containerfile"}:
        return "dockerfile"
    if name in {"makefile", "gnumakefile"}:
        return "makefile"
    extension = name.rsplit(".", 1)[-1] if "." in name else ""
    return LANGUAGE_BY_EXTENSION.get(extension, "")


def parse_url(url: str) -> GitHubReference | None:
    """Parse a GitHub blob URL with a ``#L`` line anchor."""
    parsed = urlparse(url)
    if parsed.netloc.lower() not in GITHUB_HOSTS:
        return None

    parts = [unquote(part) for part in parsed.path.strip("/").split("/") if part]
    if len(parts) < 5 or parts[2] != "blob":
        return None

    owner, repo, _, *rest = parts
    if len(rest) < 2:
        return None

    if rest[0] == "refs" and len(rest) >= 4 and rest[1] == "heads":
        rest = rest[2:]

    branch = rest[0]
    path = "/".join(rest[1:])
    if not branch or not path:
        return None

    line_match = _LINE_RE.fullmatch(parsed.fragment)
    if not line_match:
        return None

    start_line = int(line_match.group("start"))
    end_line = int(line_match.group("end") or start_line)
    if start_line < 1 or end_line < 1:
        return None
    if end_line < start_line:
        start_line, end_line = end_line, start_line

    start_column = line_match.group("start_column")
    end_column = line_match.group("end_column")

    return GitHubReference(
        owner=owner,
        repo=repo,
        branch=branch,
        path=path,
        start_line=start_line,
        end_line=end_line,
        start_column=int(start_column) if start_column else None,
        end_column=int(end_column) if end_column else None,
    )


def extract_github_urls(text: str) -> list[str]:
    """Extract unique GitHub URLs from a message, preserving their order."""
    urls: list[str] = []
    seen: set[str] = set()
    for match in _URL_RE.finditer(text):
        url = match.group(0).rstrip(_TRAILING_PUNCTUATION)
        if url not in seen:
            seen.add(url)
            urls.append(url)
    return urls


async def fetch_snippet(
    reference: GitHubReference,
    session: aiohttp.ClientSession,
    *,
    token: str | None = None,
    request_timeout: float = 10.0,
    retries: int = 2,
    max_lines: int = 400,
    max_chars: int = 1800,
) -> Snippet | None:
    """Fetch the requested lines from ``raw.githubusercontent.com``."""
    headers = {"User-Agent": USER_AGENT}
    if token:
        headers["Authorization"] = f"Bearer {token}"

    raw_url = (
        "https://raw.githubusercontent.com/"
        f"{quote(reference.owner, safe='')}/{quote(reference.repo, safe='')}/"
        f"{quote(reference.location, safe='/')}"
    )
    text = await _fetch_text(
        session,
        raw_url,
        headers,
        request_timeout=request_timeout,
        retries=retries,
    )
    if text is None:
        return None

    lines = text.splitlines()
    if reference.start_line > len(lines):
        return None

    end_line = min(reference.end_line, len(lines))
    selected = lines[reference.start_line - 1 : end_line]
    truncated = reference.end_line > end_line

    if len(selected) > max_lines:
        selected = selected[:max_lines]
        end_line = reference.start_line + max_lines - 1
        truncated = True

    snippet_text = "\n".join(selected)
    if len(snippet_text) > max_chars:
        snippet_text = snippet_text[:max_chars].rstrip()
        truncated = True

    return Snippet(
        reference=reference,
        text=snippet_text,
        language=language_for_path(reference.path),
        start_line=reference.start_line,
        end_line=end_line,
        truncated=truncated,
    )


async def _fetch_text(
    session: aiohttp.ClientSession,
    url: str,
    headers: dict[str, str],
    *,
    request_timeout: float,
    retries: int,
) -> str | None:
    for attempt in range(max(0, retries) + 1):
        try:
            request_timeout = aiohttp.ClientTimeout(total=request_timeout)
            async with session.get(url, headers=headers, timeout=request_timeout) as response:
                if response.status == 200:
                    return await response.text()
                if response.status == 404:
                    return None
                if response.status in {429, 500, 502, 503, 504} and attempt < retries:
                    await asyncio.sleep(0.5 * (2**attempt))
                    continue
                logger.warning("GitHub raw request failed: %s (%s)", url, response.status)
                return None
        except (TimeoutError, aiohttp.ClientError) as exc:
            if attempt < retries:
                await asyncio.sleep(0.5 * (2**attempt))
                continue
            logger.warning("GitHub raw request error: %s (%s)", url, exc)
            return None
    return None


def format_snippet(snippet: Snippet, *, max_chars: int = 1900) -> str:
    """Render a snippet as a Markdown code block that fits in a Discord message."""
    reference = snippet.reference
    path = reference.location.replace("`", "'")
    header = (
        f"**{reference.owner}/{reference.repo}** `{path}` "
        f"(L{snippet.start_line}-L{snippet.end_line})"
    )
    if len(header) > 300:
        header = header[:297].rstrip() + "..."

    fence = "`" * max(3, _longest_backtick_run(snippet.text) + 1)
    suffix = TRUNCATED_MARKER if snippet.truncated else ""
    overhead = len(header) + 3 + (2 * len(fence)) + len(snippet.language) + len(suffix)
    budget = max(0, max_chars - overhead)
    body = snippet.text

    if len(body) > budget:
        suffix = TRUNCATED_MARKER
        overhead = len(header) + 3 + (2 * len(fence)) + len(snippet.language) + len(suffix)
        budget = max(0, max_chars - overhead)
        body = body[: max(0, budget - 1)].rstrip() + "…" if budget > 1 else ""

    return f"{header}\n{fence}{snippet.language}\n{body}\n{fence}{suffix}"


def _longest_backtick_run(text: str) -> int:
    longest = 0
    current = 0
    for char in text:
        if char == "`":
            current += 1
            longest = max(longest, current)
        else:
            current = 0
    return longest
