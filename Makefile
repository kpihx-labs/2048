.DEFAULT_GOAL := web
.PHONY: web tui check
PORT ?= 0

web:
	./scripts/build-web.sh
	exec python3 scripts/serve-web.py --port "$(PORT)" $(WEB_ARGS)

tui:
	exec cargo run --release --locked -- $(TUI_ARGS)

check:
	cargo fmt --check
	cargo clippy --all-targets --all-features -- -D warnings
	cargo test --all-targets --all-features
	cargo build --release --locked
	cargo run --locked -- --help
	cargo run --locked -- --version
	cargo clippy --locked --target wasm32-unknown-unknown --lib -- -D warnings
	./scripts/build-web.sh
	@set -e; for file in web/*.js; do node --input-type=module --check < "$$file"; done
