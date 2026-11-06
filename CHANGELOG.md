# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-11-05

### Added

- Async GitHub snippet fetching with timeouts, retries and optional `GITHUB_TOKEN`
- Support for `#L10`, `#L10-L20` and `#L10C1-L20C5` anchors
- Language-aware code fences with safe fence escaping
- Support for branch names containing slashes
- Twitter/X text-only, photo, video and quote posts
- Components V2 cards with a plain-message fallback
- Permission-aware embed suppression
- Per-user cooldowns and per-channel deduplication
- `k.ping`, `k.help`, `k.reload` and `k.sync` commands
- Environment-based configuration and structured logging
- Test suite, Ruff linting, Forgejo Actions CI and a `Makefile`
- Issue templates, pull request template, contributing guide and this changelog

### Changed

- Replaced synchronous `requests` calls with `aiohttp`
- Removed the `requests` dependency
- The bot ignores direct messages and other bots
- README rewritten

### Fixed

- Crashes on malformed URLs and missing files
- Missing timeouts on external requests
- Duplicate replies for repeated links

## [0.1.0] - 2025-11-09

### Added

- Initial GitHub snippet listener
- Initial Twitter/X embed listener
