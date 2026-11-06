"""Small in-memory helpers for cooldowns and deduplication."""

from __future__ import annotations

import time
from collections import OrderedDict
from collections.abc import Callable


class Cooldown:
    """Allow one action per key within a time window."""

    def __init__(
        self,
        seconds: float,
        *,
        max_entries: int = 2048,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._seconds = max(0.0, seconds)
        self._max_entries = max(1, max_entries)
        self._clock = clock
        self._entries: OrderedDict[str, float] = OrderedDict()

    def allow(self, key: str) -> bool:
        """Return ``True`` when *key* has not acted within the window."""
        now = self._clock()
        self._prune(now)
        last = self._entries.get(key)
        if last is not None and now - last < self._seconds:
            return False
        self._entries[key] = now
        self._entries.move_to_end(key)
        while len(self._entries) > self._max_entries:
            self._entries.popitem(last=False)
        return True

    def _prune(self, now: float) -> None:
        while self._entries:
            _, timestamp = next(iter(self._entries.items()))
            if now - timestamp >= self._seconds:
                self._entries.popitem(last=False)
            else:
                break
        while len(self._entries) > self._max_entries:
            self._entries.popitem(last=False)


class TTLSet:
    """Remember keys for a limited amount of time."""

    def __init__(
        self,
        ttl: float,
        *,
        max_entries: int = 4096,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._ttl = max(0.0, ttl)
        self._max_entries = max(1, max_entries)
        self._clock = clock
        self._entries: OrderedDict[str, float] = OrderedDict()

    def __contains__(self, key: str) -> bool:
        now = self._clock()
        self._prune(now)
        return key in self._entries

    def add(self, key: str) -> bool:
        """Add *key* and return ``True`` when it was not already present."""
        now = self._clock()
        self._prune(now)
        if key in self._entries:
            return False
        self._entries[key] = now
        self._entries.move_to_end(key)
        while len(self._entries) > self._max_entries:
            self._entries.popitem(last=False)
        return True

    def _prune(self, now: float) -> None:
        while self._entries:
            _, timestamp = next(iter(self._entries.items()))
            if now - timestamp >= self._ttl:
                self._entries.popitem(last=False)
            else:
                break
