#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0


# Run from the repository root with a prepared input tree.
set -euo pipefail
input=${1:?prepared editions}
output=${2:?fresh output directory}
limit=${3:-536870912}
cargo build --release --locked -p isotrip-format-spec
(cd blood && mkdir -p dist && blood pkg fetch && blood build bridge --target wasm32-unknown-unknown --emit cdylib --opt s -o dist/reader.wasm)
mkdir "$output"
cp -R blood/web/. blood/dist/reader.wasm "$output/"
cp -R examples/format-spec/custom "$output/"
for key in isotrip draft current; do
    target/release/isotrip-format-spec "examples/format-spec/$key.tsv" "$input/$key" "$output/$key" "$limit" "$output"
done
printf '[{"title":"GTS v2","path":"current","pin":"%s","agent":{"path":"current/agent","pin":"%s"}},{"title":"GTS draft 1","path":"draft","pin":"%s","agent":{"path":"draft/agent","pin":"%s"}},{"title":"isotrip 0.3","path":"isotrip","pin":"%s","agent":{"path":"isotrip/agent","pin":"%s"}}]\n' \
    "$(cat "$output/current/root.sha256")" "$(cat "$output/current/agent/root.sha256")" \
    "$(cat "$output/draft/root.sha256")" "$(cat "$output/draft/agent/root.sha256")" \
    "$(cat "$output/isotrip/root.sha256")" "$(cat "$output/isotrip/agent/root.sha256")" > "$output/catalog.json"
printf '# Reference library\n\n- [GTS v2](current/agent/overview.md)\n- [GTS draft](draft/agent/overview.md)\n- [isotrip](isotrip/agent/overview.md)\n' > "$output/llms.txt"
