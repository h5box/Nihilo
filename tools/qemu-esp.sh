#!/bin/bash
# Espressif's own QEMU for the ESP32-C3, with the program in its ROM, to /opt/nihilo-qemu-esp; as
# root. GPL: only a referee for tests. It needs libsdl2-2.0-0, libslirp0 and libpixman-1-0.
set -e
version=esp-develop-9.2.2-20260417
archive=$(mktemp)
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o "$archive" "https://github.com/espressif/qemu/releases/download/$version/qemu-riscv32-softmmu-${version//-/_}-x86_64-linux-gnu.tar.xz"
echo "547f03e04701a92cbb699f7f7d015adc1f5b5ef93cbb94c0dd9b7107e2d84e77  $archive" | sha256sum -c -
rm -rf /opt/nihilo-qemu-esp && mkdir -p /opt/nihilo-qemu-esp
tar -xJf "$archive" -C /opt/nihilo-qemu-esp --strip-components=1
rm "$archive"
