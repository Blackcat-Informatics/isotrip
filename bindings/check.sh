# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

# Exercise the installed artifacts on Linux with GNU binutils.
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
export RUSTFLAGS="-D warnings"
out="$CARGO_TARGET_DIR/hosts"
native="$CARGO_TARGET_DIR/release"
cargo test --locked --release -p isotrip-capi --lib
cargo test --locked --release -p isotrip-cli
python3 -B c/abi.py "$native/libisotrip_c.so"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cc -std=c99 -Wall -Wextra -Werror -pedantic c/consumer.c -L"$native" \
    -lisotrip_c -Wl,-rpath,"$native" -o "$work/consumer"
uv venv "$work/venv"
uv pip install --python "$work/venv/bin/python" --no-deps "$out"/wheels/isotrip-*.whl
npm --prefix "$work" install --ignore-scripts --offline --no-audit --no-fund \
    "$out"/isotrip-*.tgz
cp js/consumer.mts "$work/"
js/node_modules/.bin/tsc --module nodenext --target es2024 --strict \
    --typeRoots "$PWD/js/node_modules/@types" "$work/consumer.mts"
"$work/venv/bin/python" -B parity.py "$native" "$work"
