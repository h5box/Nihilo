#!/bin/sh
set -eu
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
mkdir -p "$dir/build"
arm-none-eabi-gcc -mcpu=cortex-m33 -mthumb -nostdlib -T "$dir/link.ld" \
    "$dir/start.S" -o "$dir/build/fw.elf"
arm-none-eabi-objcopy -O binary "$dir/build/fw.elf" "$dir/build/fw.bin"
