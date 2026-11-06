from __future__ import annotations

from utils.cache import Cooldown, TTLSet


class FakeClock:
    def __init__(self) -> None:
        self.now = 0.0

    def __call__(self) -> float:
        return self.now


def test_cooldown_allows_once_per_window() -> None:
    clock = FakeClock()
    cooldown = Cooldown(5, clock=clock)

    assert cooldown.allow("a") is True
    assert cooldown.allow("a") is False

    clock.now = 4.9
    assert cooldown.allow("a") is False

    clock.now = 5.0
    assert cooldown.allow("a") is True


def test_cooldown_is_per_key() -> None:
    cooldown = Cooldown(5, clock=FakeClock())

    assert cooldown.allow("a") is True
    assert cooldown.allow("b") is True


def test_ttl_set_expires() -> None:
    clock = FakeClock()
    seen = TTLSet(10, clock=clock)

    assert seen.add("a") is True
    assert "a" in seen
    assert seen.add("a") is False

    clock.now = 10.0
    assert "a" not in seen
    assert seen.add("a") is True


def test_ttl_set_limits_entries() -> None:
    seen = TTLSet(60, max_entries=2, clock=FakeClock())

    assert seen.add("a") is True
    assert seen.add("b") is True
    assert seen.add("c") is True

    assert "a" not in seen
    assert "b" in seen
    assert "c" in seen
