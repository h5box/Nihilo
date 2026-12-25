#!/bin/sh
set -eu
dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
mkdir -p "$dir/build"
riscv64-unknown-elf-gcc -march=rv32imc_zicsr -mabi=ilp32 -nostdlib -T "$dir/link.ld" \
    "$dir/start.S" -o "$dir/build/fw.elf"
riscv64-unknown-elf-objcopy -O binary "$dir/build/fw.elf" "$dir/build/fw.bin"
