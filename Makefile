.PHONY: all build build-release install install-release clean test check fmt lint run demo release desktop desktop-release

LEVEL ?= minor
APP_DIR ?= $(HOME)/Applications
BIN_DIR ?= $(if $(CARGO_HOME),$(CARGO_HOME),$(HOME)/.cargo)/bin

# Default target
all: check build test

# Build debug version
build:
	cargo build

# Build release version
build-release:
	cargo build --release

ifeq ($(shell uname -s),Darwin)
install:
	sh desktop/macos.sh install "$(APP_DIR)" "$(BIN_DIR)" --debug

install-release:
	sh desktop/macos.sh install "$(APP_DIR)" "$(BIN_DIR)"
else
install:
	CARGO_INCREMENTAL=0 cargo install --path . --locked --bins --debug --force

install-release:
	CARGO_INCREMENTAL=0 cargo install --path . --locked --bins --force
endif

# Clean build artifacts
clean:
	cargo clean

# Run tests
test:
	cargo test

# Run clippy and check
check:
	cargo check
	cargo clippy -- -D warnings

# Format code
fmt:
	cargo fmt

# Lint (check formatting)
lint:
	cargo fmt -- --check
	cargo clippy -- -D warnings

# Run with arguments (usage: make run ARGS="--hello")
run:
	cargo run -- $(ARGS)

# Run the desktop app (optional ARGS points to a file or folder)
desktop:
	cargo run --manifest-path desktop/Cargo.toml -- $(ARGS)

# Build an optimized md binary with desktop support
desktop-release:
	cargo build --manifest-path desktop/Cargo.toml --release

# Quick demo
demo: install
	@echo "=== md demo ==="
	md --help

# Bump version, regenerate CHANGELOG.md, tag, publish, and push (requires cargo-release + git-cliff)
release:
	cargo release $(LEVEL) --execute --no-confirm
