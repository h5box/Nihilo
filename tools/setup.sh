#!/bin/bash
# Programs of others that Nihilo's tests compare with, on Debian or Ubuntu, as root. The same as in
# .github/workflows/ci.yml. Takes some minutes; run it once per machine.
set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q --no-install-recommends clang-18 lld-18 llvm-18 clang-format-18 \
  ngspice atlc qemu-user qemu-system-misc qemu-system-arm gcc-arm-none-eabi libnewlib-arm-none-eabi kicad kicad-demos kicad-footprints gerbv poppler-utils openocd \
  libsdl2-2.0-0 libslirp0 libpixman-1-0 libegl1 libegl-mesa0 unzip
python3 -m venv /opt/nihilo-python
/opt/nihilo-python/bin/pip install -q -r "$(dirname "$0")/python.txt"
rustup toolchain install 1.100.0 --profile minimal -c clippy -c rustfmt
rustup toolchain install 1.89.0 --profile minimal
"$(dirname "$0")/qemu-esp.sh"
"$(dirname "$0")/st-library.sh"
"$(dirname "$0")/at32-library.sh"
