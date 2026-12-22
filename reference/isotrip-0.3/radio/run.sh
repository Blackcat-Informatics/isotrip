#!/bin/sh
# Host checks with a C99 compiler, GNU size and the compiler's .su report.
set -eu
cd "$(dirname "$0")"
cc=${CC:-gcc}
temp=$(mktemp -d "${TMPDIR:-/tmp}/isotrip-radio.XXXXXXXX")
trap 'rm -rf "$temp"' EXIT
trap 'exit 1' HUP INT TERM
"$cc" --version | head -n 1
"$cc" -dumpmachine
set -- -std=c99 -Os -Wall -Wextra -Wpedantic -Werror -Wconversion -Wshadow
"$cc" "$@" -ffreestanding -fno-builtin -fstack-usage -fno-asynchronous-unwind-tables \
    -c isotrip_radio.c -o "$temp/radio.o"
"$cc" "$@" test_radio.c "$temp/radio.o" -o "$temp/test_radio"
"$temp/test_radio"
echo "Codec object only, sizes in bytes"
(cd "$temp" && size radio.o)
echo "Compiler stack report per function, bytes"
cat "$temp/radio.su"
if [ -n "$(nm -u "$temp/radio.o")" ]; then
    echo "External object references"
    nm -u "$temp/radio.o"
else
    echo "No external object references"
fi
if [ "${SANITIZE:-0}" = 1 ]; then
    echo "Rerunning with address and undefined-behaviour instrumentation"
    "$cc" -std=c99 -O1 -g -fno-omit-frame-pointer -fsanitize=address,undefined \
        -fno-sanitize-recover=all isotrip_radio.c test_radio.c -o "$temp/instrumented"
    "$temp/instrumented"
fi
