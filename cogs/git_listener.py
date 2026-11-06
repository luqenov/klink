"""Listen for GitHub links and reply with the referenced code."""

from __future__ import annotations

import logging

import aiohttp
import discord
from discord.ext import commands

from utils.cache import Cooldown, TTLSet
from utils.github import (
    USER_AGENT,
    extract_github_urls,
    fetch_snippet,
    format_snippet,
    parse_url,
)

logger = logging.getLogger(__name__)


class GitHubListener(commands.Cog):
    """Expand GitHub links that point to specific lines of code."""

    def __init__(self, bot: commands.Bot) -> None:
        self.bot = bot
        self.settings = bot.settings
        self._session: aiohttp.ClientSession | None = None
        self._cooldowns = Cooldown(self.settings.cooldown_seconds)
        self._seen = TTLSet(self.settings.dedup_seconds)

    async def cog_load(self) -> None:
        self._session = aiohttp.ClientSession(
            headers={"User-Agent": USER_AGENT},
            timeout=aiohttp.ClientTimeout(total=self.settings.request_timeout),
        )

    async def cog_unload(self) -> None:
        if self._session is not None:
            await self._session.close()
            self._session = None

    @commands.Cog.listener()
    async def on_message(self, message: discord.Message) -> None:
        if message.author.bot or message.guild is None or not message.content:
            return

        urls = extract_github_urls(message.content)
        if not urls:
            return

        channel = message.channel
        permissions = channel.permissions_for(message.guild.me)
        if not permissions.send_messages:
            return
        if not self._cooldowns.allow(f"{channel.id}:{message.author.id}"):
            return

        references = [
            reference
            for url in urls[: self.settings.max_links_per_message]
            if (reference := parse_url(url)) is not None
        ]
        if not references or self._session is None:
            return

        for reference in references:
            key = (
                f"{channel.id}:{reference.owner}/{reference.repo}/"
                f"{reference.path}:{reference.start_line}-{reference.end_line}"
            )
            if key in self._seen:
                continue

            snippet = await fetch_snippet(
                reference,
                self._session,
                token=self.settings.github_token,
                request_timeout=self.settings.request_timeout,
                retries=self.settings.request_retries,
                max_lines=self.settings.snippet_max_lines,
                max_chars=self.settings.snippet_max_chars,
            )
            if snippet is None:
                continue

            content = format_snippet(snippet, max_chars=self.settings.snippet_max_chars)
            try:
                if permissions.read_message_history:
                    await message.reply(
                        content,
                        mention_author=False,
                        allowed_mentions=discord.AllowedMentions.none(),
                    )
                else:
                    await channel.send(
                        content,
                        allowed_mentions=discord.AllowedMentions.none(),
                    )
            except discord.HTTPException:
                logger.exception("Failed to send GitHub snippet")
                continue

            self._seen.add(key)


async def setup(bot: commands.Bot) -> None:
    await bot.add_cog(GitHubListener(bot))
