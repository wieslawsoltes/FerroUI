#!/bin/bash
# Links samples/browser_hello.c against the prebuilt wasm32-unknown-emscripten C ABI archive.
#
#   ./build.sh <archive-dir> <out-dir>
#
# Requires Emscripten (em++) matching share/ferroui/toolchain.json on PATH.
set -euo pipefail

if [ $# -lt 2 ]; then
  echo "usage: $0 <archive-dir> <out-dir>" >&2
  exit 2
fi

ARCHIVE="$(cd "$1" && pwd)"
OUT="$2"
mkdir -p "$OUT"

# Read the required em++ link flags recorded when the archive was built.
FLAGS=()
while IFS= read -r flag; do
  [ -n "$flag" ] && FLAGS+=("$flag")
done < "$ARCHIVE/share/ferroui/emcc-flags.txt"

# Compile the C entry point with `emcc` (C linkage, `EMSCRIPTEN_KEEPALIVE`), then link with `em++`
# against `libferroui.a`. Do not pass `-sEXPORTED_FUNCTIONS`: in Emscripten `-sWASM_BINDGEN` mode,
# overriding `EXPORTED_FUNCTIONS` disables Emscripten's automatic discovery of `wasm-bindgen`
# descriptor exports inside `libferroui.a`.
EMCC_CFLAGS="" emcc -O2 -c \
  -I"$ARCHIVE/include" \
  "$ARCHIVE/share/ferroui/samples/browser_hello.c" \
  -o "$OUT/browser_hello.o"

em++ -O2 \
  "$OUT/browser_hello.o" \
  "$ARCHIVE/lib/libferroui.a" \
  "${FLAGS[@]}" \
  -sEXPORTED_RUNTIME_METHODS=GL,HEAPU8,wasmMemory,stringToNewUTF8 \
  -o "$OUT/browser_hello.js"

rm -f "$OUT/browser_hello.o"

cp "$ARCHIVE/web/"* "$OUT/"
cp "$ARCHIVE/share/ferroui/samples/index.html" "$OUT/index.html"
echo "Built browser C ABI sample site in $OUT"
