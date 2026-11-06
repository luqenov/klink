# klink

<div align="center">

[![CI](https://codeberg.org/luqenov/klink/actions/workflows/ci.yml/badge.svg?branch=main)](https://codeberg.org/luqenov/klink/actions)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
[![Python](https://img.shields.io/badge/python-3.12%2B-blue?logo=python&logoColor=white)](https://www.python.org)
[![discord.py](https://img.shields.io/badge/discord.py-2.4%2B-5865F2?logo=discord&logoColor=white)](https://discordpy.readthedocs.io)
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
- Utility commands for ping, help, reload and command sync

## Requirements

- Python 3.12 or newer
- A Discord bot token
- The **Message Content** intent enabled in the Discord Developer Portal
- `Send Messages` and `Read Message History` in the channels where the bot runs
- `Manage Messages` to suppress the original Twitter/X embeds

## Installation

```bash
git clone https://codeberg.org/luqenov/klink.git
cd klink
uv sync --extra dev
```

Create a bot at the [Discord Developer Portal](https://discord.com/developers/applications), enable **Message Content Intent**, and invite it with the `bot` scope and the permissions listed above.

### Configuration

Set the token in the environment:

```bash
export DISCORD_TOKEN="your-discord-bot-token"
uv run main.py
```

For a persistent setup, copy the example configuration instead:

```bash
cp config.example.py config.py
$EDITOR config.py
uv run main.py
```

`config.py` is ignored by Git. Environment variables always take precedence.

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
https://github.com/luqenov/klink/blob/main/main.py#L1-L20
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
| `k.reload <cog>` | Reload a cog. Owner only. |
| `k.sync` | Sync application commands. Owner only. |

## Troubleshooting

### `Discord token not found`

Set `DISCORD_TOKEN` or create `config.py` from `config.example.py`.

### The bot is online but does not answer

- Enable **Message Content Intent** in the Discord Developer Portal.
- Check that the bot can read and send messages in the channel.
- Make sure the GitHub link includes a `#L` line anchor.
- Private repositories are not supported by the raw GitHub endpoint used for snippets.

### No Twitter/X card

The post may be deleted, protected or unavailable through fxtwitter. The bot then sends a plain fallback message.

### The original embed is not suppressed

Grant `Manage Messages` to the bot. Without it, the bot still posts its own card, but Discord keeps the original embed.

### A snippet is cut off

The bot limits snippets by `SNIPPET_MAX_CHARS` and `SNIPPET_MAX_LINES` to stay within Discord message limits. Increase them if needed, but keep the final message under 2000 characters.

## Privacy

The bot sends GitHub links to `raw.githubusercontent.com` and Twitter/X links to `api.fxtwitter.com`. Message contents are processed in memory and are not stored. Tokens are read from the environment or `config.py` and are never logged. This project collects no telemetry.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
make check
```

## License

[GNU General Public License v3.0 or later](LICENSE).
