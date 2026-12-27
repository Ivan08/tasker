# GNU Make. Runtime dependencies are built into the x86-64 executable.
.DEFAULT_GOAL := package
CARGO ?= cargo
CARGO_TARGET_DIR ?= target
TARGET := x86_64-unknown-linux-musl
BIN := $(CARGO_TARGET_DIR)/$(TARGET)/release/tasker
FLAGS := --locked --target $(TARGET)
PREFIX ?= $(HOME)/.local
DESTDIR ?=
SUDO ?=
CYCLES ?= 60
DELAY ?= 1.5
DURATION ?= 30
export CARGO_TARGET_DIR PREFIX DESTDIR

.PHONY: all help build run snapshot test test-release fmt-check lint codefactor hooks check verify \
        bench bench-gui coverage smoke stability test-install test-vm package install install-bin uninstall clean

all: package

help:
	@printf '%s\n' \
	'Tasker · Linux x86-64' \
	'make [package]     build and check dist/tasker + dist/SHA256SUMS' \
	'make build         incremental release build using Cargo.lock' \
	'make run ARGS=...  run with optional CLI arguments' \
	'make snapshot      print a sample without a display' \
	'make codefactor    run the pinned Codefactor CLI on all Rust sources and tests' \
	'make hooks         install a local Codefactor check before git push to main' \
	'make check         run Codefactor, formatting, Clippy and tests' \
	'make test-release  run tests with release optimizations' \
	'make verify        check static ELF, architecture and CLI' \
	'make bench         measure data collection without rendering' \
	'make bench-gui     measure UI and sampler CPU, RSS and chart costs (DURATION=30)' \
	'make coverage      LLVM text, HTML and LCOV reports (see README)' \
	'make smoke         exercise X11 with and without shared memory' \
	'make stability     exercise the GUI repeatedly (CYCLES=60 DELAY=1.5)' \
	'make test-install  test installation and updates in a temporary directory' \
	'make test-vm       run Linux integration tests in a disposable QEMU guest' \
	'make install       build, install or update in PREFIX (default $$HOME/.local)' \
	'make install-bin   install an existing dist/tasker without building' \
	'make uninstall     remove the installed executable, launcher and icon' \
	'make clean         remove build, test and package outputs' \
	'System install: make install PREFIX=/usr/local SUDO=sudo' \
	'Staging:        make install PREFIX=/usr DESTDIR=/tmp/stage'

build:
	sh scripts/release.sh $(CARGO) build --release $(FLAGS)

run: build
	@"$(BIN)" $(ARGS)

snapshot: build
	@"$(BIN)" --snapshot

fmt-check:
	$(CARGO) fmt --all -- --check

lint:
	$(CARGO) clippy $(FLAGS) --all-targets -- -D warnings

test:
	$(CARGO) test $(FLAGS)

test-release:
	sh scripts/release.sh $(CARGO) test --release $(FLAGS)

codefactor:
	@sh scripts/codefactor.sh

hooks:
	@set -eu; dir="$$(git rev-parse --git-common-dir)/hooks"; hook="$$dir/pre-push"; \
	mkdir -p "$$dir"; \
	if test -e "$$hook" || test -L "$$hook"; then \
		cmp -s scripts/pre-push "$$hook" && test -x "$$hook" || \
			{ echo "Existing $$hook preserved. Chain scripts/pre-push from it." >&2; exit 1; }; \
	else install -m 755 scripts/pre-push "$$hook"; fi; \
	echo "Local Codefactor hook installed in $$hook"

check: fmt-check lint test codefactor

verify: build
	@sh scripts/verify.sh "$(BIN)"

bench:
	sh scripts/release.sh $(CARGO) run --release $(FLAGS) --example sample_cost

bench-gui: build
	@mkdir -p "$(CARGO_TARGET_DIR)/reports"
	@sh scripts/gui-check.sh "$(BIN)" bench "$(DURATION)" > "$(CARGO_TARGET_DIR)/reports/bench-x11.csv"
	@cat "$(CARGO_TARGET_DIR)/reports/bench-x11.csv"
ifeq ($(WESTON),1)
	@BACKEND=wayland sh scripts/gui-check.sh "$(BIN)" bench "$(DURATION)" > "$(CARGO_TARGET_DIR)/reports/bench-wayland.csv"
	@cat "$(CARGO_TARGET_DIR)/reports/bench-wayland.csv"
endif

coverage:
	@sh scripts/coverage.sh "$(CARGO)" "$(TARGET)"

smoke: build
	@timeout 90s sh scripts/gui-check.sh "$(BIN)"
	@XVFB_EXTRA='-extension MIT-SHM' timeout 90s sh scripts/gui-check.sh "$(BIN)"

ifeq ($(WESTON),1)
	@BACKEND=wayland timeout 90s sh scripts/gui-check.sh "$(BIN)" 1 1
endif

stability: build
	@mkdir -p "$(CARGO_TARGET_DIR)/reports"
	@sh scripts/gui-check.sh "$(BIN)" "$(CYCLES)" "$(DELAY)" > "$(CARGO_TARGET_DIR)/reports/stability.csv"
	@cat "$(CARGO_TARGET_DIR)/reports/stability.csv"

package: verify
	@mkdir -p dist
	@install -m 755 "$(BIN)" dist/tasker
	@cd dist && sha256sum tasker > SHA256SUMS && sha256sum --check SHA256SUMS

install: build
	$(SUDO) sh scripts/install.sh install "$(BIN)" "$$PREFIX" "$$DESTDIR"

install-bin:
	$(SUDO) sh scripts/install.sh install dist/tasker "$$PREFIX" "$$DESTDIR"

uninstall:
	$(SUDO) sh scripts/install.sh uninstall - "$$PREFIX" "$$DESTDIR"

test-install: build
	@sh scripts/test-install.sh "$(BIN)"

test-vm: build
	@mkdir -p "$(CARGO_TARGET_DIR)/reports"
	@sh scripts/release.sh $(CARGO) test --release $(FLAGS) --test linux --no-run \
		--message-format json > "$(CARGO_TARGET_DIR)/reports/vm-build.jsonl"
	@tests=$$(jq -er 'select(.target.name=="linux" and .profile.test and .executable) | .executable' \
		"$(CARGO_TARGET_DIR)/reports/vm-build.jsonl") && \
		bash scripts/vm-check.sh "$(BIN)" "$$tests"

clean:
	$(CARGO) clean
	rm -f dist/tasker dist/SHA256SUMS dist/tasker-*-source.tar.gz
	@if test -d dist; then rmdir --ignore-fail-on-non-empty dist; fi
