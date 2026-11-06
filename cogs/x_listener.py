"""Listen for Twitter/X links and replace their embeds with a custom card."""

from __future__ import annotations

import asyncio
import logging

import aiohttp
import discord
from discord.ext import commands
from discord.http import Route

from utils.cache import Cooldown, TTLSet
from utils.twitter import (
    USER_AGENT,
    FxTwitterClient,
    TwitterPost,
    build_tweet_payload,
    extract_tweet_urls,
    format_tweet_text,
)

logger = logging.getLogger(__name__)


class XListener(commands.Cog):
    """Expand Twitter/X posts into readable Components V2 cards."""

    def __init__(self, bot: commands.Bot) -> None:
        self.bot = bot
        self.settings = bot.settings
        self._session: aiohttp.ClientSession | None = None
        self._client: FxTwitterClient | None = None
        self._cooldowns = Cooldown(self.settings.cooldown_seconds)
        self._seen = TTLSet(self.settings.dedup_seconds)

    async def cog_load(self) -> None:
        self._session = aiohttp.ClientSession(
            headers={"User-Agent": USER_AGENT},
            timeout=aiohttp.ClientTimeout(total=self.settings.request_timeout),
        )
        self._client = FxTwitterClient(
            self._session,
            timeout=self.settings.request_timeout,
            retries=self.settings.request_retries,
        )

    async def cog_unload(self) -> None:
        if self._session is not None:
            await self._session.close()
            self._session = None
            self._client = None

    @commands.Cog.listener()
    async def on_message(self, message: discord.Message) -> None:
        if message.author.bot or message.guild is None or not message.content:
            return

        references = extract_tweet_urls(message.content)
        if not references:
            return

        channel = message.channel
        permissions = channel.permissions_for(message.guild.me)
        if not permissions.send_messages:
            return
        if not self._cooldowns.allow(f"{channel.id}:{message.author.id}"):
            return
        if self._client is None:
            return

        if permissions.manage_messages:
            try:
                await asyncio.sleep(0.5)
                await message.edit(suppress=True)
            except (discord.Forbidden, discord.NotFound, discord.HTTPException):
                logger.debug("Could not suppress the original embeds", exc_info=True)

        for reference in references[: self.settings.max_links_per_message]:
            key = f"{channel.id}:{reference.tweet_id}"
            if key in self._seen:
                continue

            post = await self._client.fetch(reference)
            if post is None:
                continue

            payload = build_tweet_payload(
                post,
                message.id,
                max_chars=self.settings.tweet_max_chars,
            )
            try:
                route = Route(
                    "POST",
                    "/channels/{channel_id}/messages",
                    channel_id=channel.id,
                )
                await self.bot.http.request(route, json=payload)
            except discord.HTTPException:
                logger.exception("Failed to send tweet card; using the fallback")
                await self._send_fallback(channel, post)
            else:
                self._seen.add(key)

    async def _send_fallback(
        self,
        channel: discord.abc.Messageable,
        post: TwitterPost,
    ) -> None:
        content = format_tweet_text(post, max_chars=self.settings.tweet_max_chars)
        if post.media_urls:
            content += "\n" + "\n".join(post.media_urls[:5])
        try:
            await channel.send(
                content,
                allowed_mentions=discord.AllowedMentions.none(),
            )
        except discord.HTTPException:
            logger.exception("Failed to send the tweet fallback")


async def setup(bot: commands.Bot) -> None:
    await bot.add_cog(XListener(bot))
