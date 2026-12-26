#!/bin/bash
# The two examples of Espressif's esp32c3-direct-boot-example, built as their READMEs say, to /opt/nihilo-esp-direct;
# as root. MIT and Apache-2.0: only a referee for tests, nothing of it gets into a device. Needs git, cmake and ninja.
# The compiler is the one that they name, 474 MB, and goes again when they are built.
set -e
to=/opt/nihilo-esp-direct
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o gcc.tar.gz \
    "https://github.com/xpack-dev-tools/riscv-none-elf-gcc-xpack/releases/download/v12.2.0-3/xpack-riscv-none-elf-gcc-12.2.0-3-linux-x64.tar.gz"
echo "0bb5f0c6a36f5197888fcd176e3734ec5b74167b5a631883f72ae3cbd47a97c3  gcc.tar.gz" | sha256sum -c -
tar -xzf gcc.tar.gz
export PATH="$work/xpack-riscv-none-elf-gcc-12.2.0-3/bin:$PATH"
git clone -q https://github.com/espressif/esp32c3-direct-boot-example source
# It names the commit of Espressif's other sources that it fetches itself.
git -C source checkout -q bac08da009a120fbca7f6b290d270fd5bf4df819
rm -rf "$to" && mkdir -p "$to"
for name in hello_world blink; do
    (cd "source/examples/$name" && cmake -B build -D target=esp32c3 -G Ninja . && cmake --build build)
    cp "source/examples/$name/build/$name.bin" "$to/"
done
cp source/LICENSE "$to/"
