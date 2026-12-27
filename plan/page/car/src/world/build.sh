#!/bin/sh
# build.sh MAIN.c BUTTON_DIR BUZZER_DIR WASM_OPT OUT.wasm: the car's program with its world for a page. wasm-opt is Binaryen's.
set -e
here=$(cd "$(dirname "$0")" && pwd)
made=$(mktemp -d)
trap 'rm -r "$made"' EXIT
cc="${CLANG:-clang-18} --target=wasm32-wasi -O2 -ffp-contract=off -fno-strict-aliasing -I$here -I$2 -I$3"
$cc -Dmain=car_main -Wno-incompatible-library-redeclaration -c "$1" -o "$made/main.o"
$cc -Wall -Wextra -c "$2/button.c" -o "$made/button.o"
$cc -Wall -Wextra -c "$3/buzzer.c" -o "$made/buzzer.o"
$cc -Wall -Wextra -c "$here/world.c" -o "$made/world.o"
$cc -nostartfiles -Wl,--no-entry -Wl,--strip-all "$made"/*.o -lm -o "$made/plain.wasm"
"$4" "$made/plain.wasm" --enable-bulk-memory --enable-bulk-memory-opt --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals \
    -O2 --asyncify --pass-arg=asyncify-imports@env.pause -O2 -o "$5"
