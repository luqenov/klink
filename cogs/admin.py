"""Utility commands for operating the bot."""

from __future__ import annotations

import logging

from discord.ext import commands

logger = logging.getLogger(__name__)


class Admin(commands.Cog):
    """Small commands for checking and reloading the bot."""

    def __init__(self, bot: commands.Bot) -> None:
        self.bot = bot

    @commands.command(name="ping")
    async def ping(self, ctx: commands.Context) -> None:
        """Show the gateway latency."""
        latency = round(self.bot.latency * 1000)
        await ctx.reply(f"Pong! `{latency} ms`", mention_author=False)

    @commands.command(name="help")
    async def help_command(self, ctx: commands.Context) -> None:
        """List the available commands."""
        prefix = ctx.prefix or self.bot.command_prefix
        names = [
            f"`{prefix}{name}`"
            for name, command in sorted(self.bot.commands.items())
            if not command.hidden
        ]
        await ctx.reply("Commands: " + ", ".join(names), mention_author=False)

    @commands.command(name="reload")
    @commands.is_owner()
    async def reload(self, ctx: commands.Context, extension: str) -> None:
        """Reload a cog (owner only)."""
        name = extension if extension.startswith("cogs.") else f"cogs.{extension}"
        try:
            await self.bot.reload_extension(name)
        except commands.ExtensionError:
            logger.exception("Failed to reload %s", name)
            await ctx.reply(f"Could not reload `{name}`.", mention_author=False)
            return
        await ctx.reply(f"Reloaded `{name}`.", mention_author=False)

    @commands.command(name="sync")
    @commands.is_owner()
    async def sync(self, ctx: commands.Context) -> None:
        """Sync application commands (owner only)."""
        synced = await self.bot.tree.sync()
        await ctx.reply(
            f"Synced {len(synced)} application command(s).",
            mention_author=False,
        )


async def setup(bot: commands.Bot) -> None:
    await bot.add_cog(Admin(bot))
