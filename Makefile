.PHONY: install lint format test check run

install:
	cargo build --release --locked

lint:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings

format:
	cargo fmt --all

test:
	cargo test --locked

check: lint test

run:
	cargo run --locked
