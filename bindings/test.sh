# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# Run the Rust tests of the C interface and the command with warnings denied.
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
export RUSTFLAGS="-D warnings"
cargo test --locked --release -p isotrip-capi --lib
cargo test --locked --release -p isotrip-cli
