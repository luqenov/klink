"""Configuration loading for klink."""

from __future__ import annotations

import os
from dataclasses import dataclass

DEFAULT_PREFIX = "k."
VALID_LOG_LEVELS = {"DEBUG", "INFO", "WARNING", "ERROR", "CRITICAL"}


class ConfigError(RuntimeError):
    """Raised when the bot configuration is missing or invalid."""


def _env(name: str) -> str | None:
    value = os.getenv(name)
    if value is None:
        return None
    value = value.strip()
    return value or None


def _legacy_token() -> str | None:
    """Read a token from an optional ``config.py`` module (legacy setup)."""
    try:
        from config import token as legacy_token
    except (ImportError, AttributeError):
        return None
    if isinstance(legacy_token, str):
        return legacy_token.strip() or None
    return None


def _env_int(name: str, default: int, *, minimum: int = 1) -> int:
    value = _env(name)
    if value is None:
        return default
    try:
        parsed = int(value)
    except ValueError:
        return default
    return parsed if parsed >= minimum else default


def _env_float(name: str, default: float, *, minimum: float = 0.0) -> float:
    value = _env(name)
    if value is None:
        return default
    try:
        parsed = float(value)
    except ValueError:
        return default
    return parsed if parsed >= minimum else default


@dataclass(frozen=True, slots=True)
class Settings:
    """Runtime settings resolved from environment variables."""

    token: str
    owner_id: int | None = None
    github_token: str | None = None
    command_prefix: str = DEFAULT_PREFIX
    log_level: str = "INFO"
    max_links_per_message: int = 3
    snippet_max_chars: int = 1800
    snippet_max_lines: int = 400
    tweet_max_chars: int = 1500
    request_timeout: float = 10.0
    request_retries: int = 2
    cooldown_seconds: float = 4.0
    dedup_seconds: float = 300.0

    @classmethod
    def from_env(cls) -> Settings:
        """Build settings from the environment, falling back to ``config.py``."""
        token = _env("DISCORD_TOKEN") or _legacy_token()
        if not token:
            raise ConfigError(
                "Discord token not found. Set DISCORD_TOKEN or create config.py "
                'with `token = "..."`. See config.example.py.'
            )

        owner_id: int | None = None
        owner_raw = _env("OWNER_ID")
        if owner_raw:
            try:
                owner_id = int(owner_raw)
            except ValueError as exc:
                raise ConfigError("OWNER_ID must be a Discord user ID (integer).") from exc

        log_level = (_env("LOG_LEVEL") or "INFO").upper()
        if log_level not in VALID_LOG_LEVELS:
            log_level = "INFO"

        return cls(
            token=token,
            owner_id=owner_id,
            github_token=_env("GITHUB_TOKEN"),
            command_prefix=_env("COMMAND_PREFIX") or DEFAULT_PREFIX,
            log_level=log_level,
            max_links_per_message=min(
                _env_int("MAX_LINKS_PER_MESSAGE", 3, minimum=1),
                10,
            ),
            snippet_max_chars=min(
                _env_int("SNIPPET_MAX_CHARS", 1800, minimum=200),
                1900,
            ),
            snippet_max_lines=_env_int("SNIPPET_MAX_LINES", 400, minimum=1),
            tweet_max_chars=min(
                _env_int("TWEET_MAX_CHARS", 1500, minimum=200),
                4000,
            ),
            request_timeout=_env_float("REQUEST_TIMEOUT", 10.0, minimum=1.0),
            request_retries=_env_int("REQUEST_RETRIES", 2, minimum=0),
            cooldown_seconds=_env_float("COOLDOWN_SECONDS", 4.0, minimum=0.0),
            dedup_seconds=_env_float("DEDUP_SECONDS", 300.0, minimum=0.0),
        )
