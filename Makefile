# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

.PHONY: build precommit check test conformance clippy clippy-all wasm policy portable documents

build:
	cargo build --locked --release -p isotrip -p isotrip-model -p isotrip-wire -p isotrip-radio -p isotrip-rdf -p isotrip-profile -p isotrip-columnar

precommit: documents policy clippy

documents:
	@test "$$(git config --get core.hooksPath)" = .githooks && test -x .githooks/pre-commit || \
		{ echo 'Install the tracked hook with git config core.hooksPath .githooks' >&2; exit 1; }
	python3 -B tools/check.py documents

policy:
	python3 -B tools/check.py workspace
	cargo fmt --all --check
	cargo deny --locked check bans sources

clippy:
	CARGO_ENCODED_RUSTFLAGS='' cargo clippy --workspace --lib --bins --locked -- \
	  -D warnings -D unused -D unreachable-pub -D clippy::allow_attributes \
	  -D clippy::used_underscore_binding -D clippy::needless_pass_by_value \
	  -D clippy::trivially_copy_pass_by_ref -D clippy::redundant_clone

clippy-all:
	cargo clippy --locked --workspace --all-targets -- -D warnings

wasm:
	cargo check --locked --release -p isotrip -p isotrip-model -p isotrip-wire -p isotrip-radio -p isotrip-rdf -p isotrip-profile -p isotrip-columnar --target wasm32-unknown-unknown

portable: policy clippy clippy-all wasm

check: precommit portable

test: export RUSTFLAGS = -D warnings
test: conformance
	cargo test --locked --workspace --release

conformance:
	@python3 -B -m unittest discover -s conformance
	@python3 -B conformance/run.py
