# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

.PHONY: build precommit check test conformance clippy clippy-all wasm policy portable documents census census-shrink allocations allocations-refresh limits

build:
	cargo build --locked --release -p isotrip -p isotrip-model -p isotrip-wire -p isotrip-radio -p isotrip-rdf -p isotrip-rdfs -p isotrip-profile -p isotrip-columnar -p isotrip-octets

precommit: documents policy census

documents:
	@test "$$(git config --get core.hooksPath)" = .githooks && test -x .githooks/pre-commit || \
		{ echo 'Install the tracked hook with git config core.hooksPath .githooks' >&2; exit 1; }
	python3 -B tools/check.py documents

policy:
	python3 -B -m unittest discover -s tools
	python3 -B tools/check.py workspace
	python3 -B tools/check.py outside
	python3 -B tools/check.py formats
	python3 -B tools/check.py boundary
	cargo fmt --all --check
	cargo fmt --all --check --manifest-path bindings/Cargo.toml
	cargo deny --locked check bans sources
	cargo deny --locked --manifest-path bindings/Cargo.toml check bans sources

# RAF captures the production Clippy invocation and binds it to the checked inputs.
clippy: census

census:
	python3 -B tools/census.py

census-shrink:
	python3 -B tools/census.py --shrink

clippy-all:
	cargo clippy --locked --workspace --all-targets -- -D warnings
	cargo clippy --locked -p isotrip-rdf --all-targets --all-features -- -D warnings
	cargo clippy --locked --workspace --all-targets --manifest-path bindings/Cargo.toml -- -D warnings

wasm:
	cargo check --locked --release --workspace --target wasm32-unknown-unknown

portable: policy census clippy-all wasm

check: precommit portable

test: export RUSTFLAGS = -D warnings
test: conformance
	cargo test --locked --workspace --release
	cargo test --locked --release -p isotrip-rdf --features definition --test definition
	cargo test --locked --release --manifest-path conformance/identity/Cargo.toml --target-dir target/identity
	sh bindings/test.sh
	python3 -B tools/behaviour.py

conformance:
	@python3 -B -m unittest discover -s conformance
	@python3 -B conformance/run.py
	@python3 -B conformance/columnar.py

# A measurement, run by name. No hook, gate or hosted job depends on these two targets.
allocations:
	python3 -B tools/allocations.py

allocations-refresh:
	python3 -B tools/allocations.py --refresh

# Three limits that suites taken from PurRDF assert there, held by probes. The hosted `check` job
# runs this target after the tests. The commit hook does not. It stops at the first failure.
limits: export RUSTFLAGS = -D warnings
limits:
	cargo run --locked --release -p isotrip-markdown --example authoring_peak
	cargo run --locked --release -p isotrip-mime --example caller_limits
	cargo run --locked --release --manifest-path conformance/identity/Cargo.toml --target-dir target/identity --example refusal_allocations
