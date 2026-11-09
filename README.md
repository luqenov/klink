# klink

<div align="center">

[![CI](https://codeberg.org/luqenov/klink/actions/workflows/ci.yml/badge.svg?branch=main)](https://codeberg.org/luqenov/klink/actions)
[![Rust](https://img.shields.io/badge/rust-stable-orange?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Serenity](https://img.shields.io/badge/serenity-0.12-5865F2?logo=discord&logoColor=white)](https://github.com/serenity-rs/serenity)
[![Status](https://img.shields.io/badge/status-active-success.svg)](#)

</div>

A small Discord bot that turns GitHub code links and Twitter/X posts into readable messages. It replies to GitHub links with the referenced lines and replaces Twitter/X embeds with a custom card for text, photos, videos and quotes.

## Features

- GitHub snippets for `#L10`, `#L10-L20` and `#L10C1-L20C5` links
- Language-aware code fences with safe escaping
- Branch names containing slashes
- Twitter/X text, photo, video and quote posts
- Components V2 cards with a plain-message fallback
- Permission-aware embed suppression
- Per-user cooldowns and per-channel deduplication
- Async HTTP with timeouts and retries
- Environment-based configuration and structured logging
- Utility commands for ping, help, configuration reload and command sync

## Requirements

- Stable Rust and Cargo (edition 2024; CI uses the current stable toolchain)
- A Discord bot token
- The **Message Content** intent enabled in the Discord Developer Portal
- `Send Messages` and `Read Message History` in the channels where the bot runs
- `Manage Messages` to suppress the original Twitter/X embeds

## Installation

```bash
git clone https://codeberg.org/luqenov/klink.git
cd klink
cargo build --release --locked
```

Create a bot at the [Discord Developer Portal](https://discord.com/developers/applications), enable **Message Content Intent**, and invite it with the `bot` scope and the permissions listed above.

### Configuration

Set the token in the environment:

```bash
export DISCORD_TOKEN="your-discord-bot-token"
./target/release/klink
```

For a persistent setup, copy the example configuration instead:

```bash
cp .env.example .env
chmod 600 .env
$EDITOR .env
./target/release/klink
```

`.env` is ignored by Git. Environment variables always take precedence. Run the bot from the directory containing `.env`. Empty environment values use the setting default, rather than the `.env` value.

### Environment variables

| Variable | Default | Description |
| --- | --- | --- |
| `DISCORD_TOKEN` | required | Bot token. |
| `OWNER_ID` | unset | Discord user ID allowed to use owner-only commands. |
| `GITHUB_TOKEN` | unset | GitHub token for authenticated raw-content requests and higher rate limits. |
| `COMMAND_PREFIX` | `k.` | Prefix for text commands. |
| `LOG_LEVEL` | `INFO` | `DEBUG`, `INFO`, `WARNING`, `ERROR` or `CRITICAL`. |
| `MAX_LINKS_PER_MESSAGE` | `3` | Maximum links processed per message. |
| `SNIPPET_MAX_CHARS` | `1800` | Maximum characters in a snippet. |
| `SNIPPET_MAX_LINES` | `400` | Maximum lines in a snippet. |
| `TWEET_MAX_CHARS` | `1500` | Maximum characters in a tweet card. |
| `REQUEST_TIMEOUT` | `10` | HTTP timeout in seconds. |
| `REQUEST_RETRIES` | `2` | Retries for transient HTTP failures. |
| `COOLDOWN_SECONDS` | `4` | Per-user cooldown between replies. |
| `DEDUP_SECONDS` | `300` | Time to remember a link in a channel. |

## Usage

### GitHub snippets

Post a link with a line anchor:

```text
https://github.com/luqenov/klink/blob/main/src/main.rs#L1-L20
```

The bot replies with the selected lines in a fenced code block. Links without a `#L` anchor are ignored.

### Twitter/X posts

Post a link to a status:

```text
https://x.com/luqenov/status/1234567890
```

The bot replies with a card containing the author, text, quote, media and available engagement counts. If Components V2 is unavailable, it falls back to a plain message.

### Commands

| Command | Description |
| --- | --- |
| `k.ping` | Show the gateway latency. |
| `k.help` | List the available commands. |
| `k.reload <cog>` | Reload `.env` settings and reset listener caches. Owner only. |
| `k.sync` | Sync application commands. Owner only. |

Having trouble? See the [troubleshooting page](https://codeberg.org/luqenov/klink/wiki/Troubleshooting) on the wiki.

## Migrating from Python

This branch replaces the Python runtime with a Rust binary. All environment variable
names and defaults above are retained. No Python interpreter or `uv` is required.
Before replacing a running installation, keep its binary/configuration and stop the
old process so that only one bot instance replies to messages.

- If you used `config.py`, copy the token manually into `DISCORD_TOKEN` in `.env`
  or your service environment. The Rust binary never imports or executes Python.
- `k.reload admin`, `k.reload git_listener` and `k.reload x_listener` (also accepting
  the `cogs.` prefix) reload configuration and reset both listener caches atomically.
  Invalid configuration leaves the current runtime active. Token changes require a
  restart. Code changes require rebuilding and restarting; Python hot reload is gone.
- Without `OWNER_ID`, owner commands use the Discord application owner or accepted
  team administrators/developers. An explicit `OWNER_ID` overrides that discovery.
- Startup and `k.sync` synchronize the same empty application-command tree as the
  Python bot; the commands listed above are prefix commands, not slash commands.
- GitHub deduplication now includes the branch, and simultaneous expansions reserve
  a link until processing finishes. Successful text fallbacks also count as sent.
- Plain tweet fallbacks fit the 2,000-character Discord content limit, including
  media URLs. Cards retain the original Components V2 layout, up to ten media items,
  and reply only when `Read Message History` is available.
- HTTP responses are limited to 8 MiB. Redirects are rejected, and request bodies,
  message contents and credentials are not included in application logs. Upstream
  failures use the configured retry count and exponential backoff (capped at 32s).
- Link processing is limited to 32 concurrent messages. Excess work is dropped and
  logged; this prevents an unbounded queue when the bot receives a burst of links.
- Ctrl+C and SIGTERM shut down gateway shards cleanly. Configuration reload does
  not change the startup log level or discovered application owners; restart to
  refresh those.

Build and verify before switching your service to the Rust executable:

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The Rust suite includes golden outputs captured from Python commit `7720e42`,
plus local HTTP failure tests. These tests do not require a Discord token or call
GitHub, FxTwitter or Codeberg. Live gateway behavior should additionally be checked
in a test Discord server, including channels without `Read Message History` and
`Manage Messages`. Keep the Python version available through Git history for rollback.
