# Contributing

Thanks for taking the time to improve klink.

## Development

Requirements: Python 3.12+ and [uv](https://docs.astral.sh/uv/).

```bash
git clone https://codeberg.org/luqenov/klink.git
cd klink
uv sync --extra dev
```

Run the checks before sending a change:

```bash
make lint
make test
```

Or run everything at once:

```bash
make check
```

## Branches and pull requests

- `main` is the stable branch.
- `dev` is the integration branch.
- Create feature branches from `dev` and open pull requests against `dev`.
- Maintainers may push directly to `dev` and fast-forward `main` after CI passes.
- Keep changes focused and describe how you tested them.
- CI must pass before a pull request is merged.

## Commits

Use short, imperative messages, optionally with a scope:

```text
feat: add photo support for tweets
fix: handle missing line anchors
docs: clarify token configuration
test: cover branch names with slashes
```

## Adding a language

Add the extension to `LANGUAGE_BY_EXTENSION` in `utils/github.py` and cover it in `tests/test_github.py`.

## Adding a cog

Create a file in `cogs/`, expose an async `setup(bot)` function, and the bot will load it on the next start or `k.reload <name>`.
