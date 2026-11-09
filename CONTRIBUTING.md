# Contributing

Thanks for taking the time to improve klink.

## Development

Requirements: current stable Rust, Cargo, rustfmt and Clippy.

```bash
git clone https://codeberg.org/luqenov/klink.git
cd klink
cargo build --locked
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

Add the extension to `language_for_path` in `src/github.rs` and cover it in the Rust tests.

## Runtime modules

Discord event handling and administrative commands live in `src/bot.rs`. GitHub
and Twitter parsing/rendering live in `src/github.rs` and `src/twitter.rs`. HTTP
requests share the bounded client in `src/http.rs`.

`k.reload <cog>` accepts the legacy module names and reloads `.env` settings and
listener caches; code changes require recompilation and a process restart.

## Compatibility tests

`tests/fixtures/python-parity.json` contains 148 cases captured from the Python
implementation at commit `7720e42`. `tests/parity.rs` compares Rust outputs against
those fixtures. Update expected outputs only for an intentional, documented behavior
change. Unit tests also exercise malformed input, Unicode, cache expiry and eviction,
concurrent reservations, and HTTP errors with local test servers. No upstream API
access or real credentials are needed for the suite.
