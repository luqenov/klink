from __future__ import annotations

import sys
import types

import pytest

from utils.config import ConfigError, Settings


def _clear(monkeypatch: pytest.MonkeyPatch) -> None:
    for name in (
        "DISCORD_TOKEN",
        "OWNER_ID",
        "GITHUB_TOKEN",
        "COMMAND_PREFIX",
        "LOG_LEVEL",
        "MAX_LINKS_PER_MESSAGE",
        "SNIPPET_MAX_CHARS",
        "SNIPPET_MAX_LINES",
        "TWEET_MAX_CHARS",
        "REQUEST_TIMEOUT",
        "REQUEST_RETRIES",
        "COOLDOWN_SECONDS",
        "DEDUP_SECONDS",
    ):
        monkeypatch.delenv(name, raising=False)


def test_from_env_reads_token(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    monkeypatch.setenv("DISCORD_TOKEN", "abc")
    monkeypatch.setitem(sys.modules, "config", None)

    settings = Settings.from_env()

    assert settings.token == "abc"
    assert settings.command_prefix == "k."
    assert settings.log_level == "INFO"


def test_missing_token_raises(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    monkeypatch.setitem(sys.modules, "config", None)

    with pytest.raises(ConfigError, match="DISCORD_TOKEN"):
        Settings.from_env()


def test_legacy_config_token(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    module = types.ModuleType("config")
    module.token = "legacy"
    monkeypatch.setitem(sys.modules, "config", module)

    assert Settings.from_env().token == "legacy"


def test_owner_id_must_be_an_integer(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    monkeypatch.setenv("DISCORD_TOKEN", "abc")
    monkeypatch.setenv("OWNER_ID", "not-a-number")
    monkeypatch.setitem(sys.modules, "config", None)

    with pytest.raises(ConfigError, match="OWNER_ID"):
        Settings.from_env()


def test_invalid_values_fall_back(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    monkeypatch.setenv("DISCORD_TOKEN", "abc")
    monkeypatch.setenv("LOG_LEVEL", "LOUD")
    monkeypatch.setenv("MAX_LINKS_PER_MESSAGE", "zero")
    monkeypatch.setenv("REQUEST_TIMEOUT", "-1")
    monkeypatch.setitem(sys.modules, "config", None)

    settings = Settings.from_env()

    assert settings.log_level == "INFO"
    assert settings.max_links_per_message == 3
    assert settings.request_timeout == 10.0


def test_custom_values(monkeypatch: pytest.MonkeyPatch) -> None:
    _clear(monkeypatch)
    monkeypatch.setenv("DISCORD_TOKEN", "abc")
    monkeypatch.setenv("OWNER_ID", "42")
    monkeypatch.setenv("GITHUB_TOKEN", "ghp_test")
    monkeypatch.setenv("COMMAND_PREFIX", "!")
    monkeypatch.setenv("LOG_LEVEL", "debug")
    monkeypatch.setenv("REQUEST_RETRIES", "0")
    monkeypatch.setitem(sys.modules, "config", None)

    settings = Settings.from_env()

    assert settings.owner_id == 42
    assert settings.github_token == "ghp_test"
    assert settings.command_prefix == "!"
    assert settings.log_level == "DEBUG"
    assert settings.request_retries == 0
