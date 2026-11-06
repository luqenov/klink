"""klink bot entrypoint."""

from __future__ import annotations

import asyncio
import logging
from pathlib import Path

import discord
from discord.ext import commands

from utils.config import ConfigError, Settings
from utils.logging import configure_logging

BASE_DIR = Path(__file__).resolve().parent
COGS_DIR = BASE_DIR / "cogs"
logger = logging.getLogger("klink")


class BotClient(commands.Bot):
    """Discord client that loads every cog in ``cogs/``."""

    def __init__(self, settings: Settings) -> None:
        intents = discord.Intents.default()
        intents.message_content = True
        super().__init__(
            command_prefix=settings.command_prefix,
            intents=intents,
            help_command=None,
            owner_id=settings.owner_id,
        )
        self.settings = settings

    async def setup_hook(self) -> None:
        await self.load_all_cogs()
        try:
            synced = await self.tree.sync()
        except discord.HTTPException:
            logger.exception("Failed to sync application commands")
        else:
            logger.info("Synced %d application command(s)", len(synced))

    async def load_all_cogs(self) -> None:
        if not COGS_DIR.is_dir():
            logger.error("Cog directory not found: %s", COGS_DIR)
            return

        for path in sorted(COGS_DIR.glob("*.py")):
            if path.name.startswith("_"):
                continue
            name = f"cogs.{path.stem}"
            try:
                await self.load_extension(name)
            except Exception:
                logger.exception("Failed to load %s", name)
            else:
                logger.info("Loaded %s", name)

    async def on_ready(self) -> None:
        if self.user is not None:
            logger.info("Logged in as %s (%s)", self.user, self.user.id)

    async def on_command_error(
        self,
        ctx: commands.Context,
        error: commands.CommandError,
    ) -> None:
        if isinstance(error, commands.CommandNotFound):
            return
        if isinstance(error, commands.NotOwner):
            await ctx.reply("This command is owner only.", mention_author=False)
            return
        logger.error(
            "Command error in %s: %s",
            ctx.command,
            error,
            exc_info=error,
        )


async def _run(settings: Settings) -> None:
    async with BotClient(settings) as bot:
        await bot.start(settings.token)


def run() -> None:
    """Load settings, configure logging and start the bot."""
    try:
        settings = Settings.from_env()
    except ConfigError as exc:
        logging.basicConfig(level=logging.ERROR)
        logger.error("%s", exc)
        raise SystemExit(1) from exc

    configure_logging(settings.log_level)
    try:
        asyncio.run(_run(settings))
    except KeyboardInterrupt:
        logger.info("Shutting down")
    except discord.LoginFailure as exc:
        logger.error("Discord rejected the bot token")
        raise SystemExit(1) from exc


if __name__ == "__main__":
    run()
