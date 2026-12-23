# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# Build the host packages against the checked-out operation library.
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
export RUSTFLAGS="-D warnings"
out="$CARGO_TARGET_DIR/hosts"
mkdir -p "$out/wheels"
cargo build --locked --release -p isotrip-cli -p isotrip-capi --lib --bins --example direct
cargo build --locked --release -p isotrip-wasm --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir js/generated --out-name isotrip \
    "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/isotrip_wasm.wasm"
cp ../LICENSE-MIT ../LICENSE-APACHE ../LICENSE-MULAN js/generated/
npm --prefix js ci --ignore-scripts --no-audit --no-fund
(cd js && npm pack --ignore-scripts --pack-destination "$out")
uvx --from maturin==1.17.0 maturin build --release --locked --manifest-path python/Cargo.toml \
    --out "$out/wheels"
