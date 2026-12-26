#!/bin/bash
# Four examples of Espressif's ESP-IDF v5.5.7, built without a change for the ESP32-C3, each as the one file of
# `idf.py merge-bin`, to /opt/nihilo-esp-idf; as root. Apache-2.0 and what the notices of ESP-IDF name: only a referee for tests,
# nothing of it gets into a device. Needs git, cmake, ninja and python3 with venv. What builds them, some 2 GB, goes again.
set -e
to=/opt/nihilo-esp-idf
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
git -c advice.detachedHead=false clone -q --depth 1 --branch v5.5.7 --recurse-submodules --shallow-submodules https://github.com/espressif/esp-idf idf
# A tag can be moved, a commit cannot; it names those of the submodules.
[ "$(git -C idf rev-parse HEAD)" = 90072eb93770b5edeea9fe97456a240fc71645fd ]
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o gcc.tar.xz \
    "https://github.com/espressif/crosstool-NG/releases/download/esp-14.4.0_20261030/riscv32-esp-elf-14.4.0_20261030-x86_64-linux-gnu.tar.xz"
echo "08ca85d4128795628317e264cb7771cb4191e04b2e374c84b196953e0b31986f  gcc.tar.xz" | sha256sum -c -
tar -xJf gcc.tar.xz && rm gcc.tar.xz
python3 -m venv python
python/bin/pip install -q -r "$here/esp-idf.txt"
export IDF_PATH="$work/idf" IDF_TOOLS_PATH="$work" IDF_PYTHON_ENV_PATH="$work/python" ESP_IDF_VERSION=5.5
export IDF_COMPONENT_CACHE_PATH="$work/components" IDF_COMPONENT_CHECK_NEW_VERSION=0 IDF_PYTHON_CHECK_CONSTRAINTS=no
export PATH="$work/python/bin:$work/riscv32-esp-elf/bin:$PATH"
rm -rf "$to" && mkdir -p "$to"
for example in get-started/hello_world get-started/blink peripherals/uart/uart_echo storage/nvs/nvs_rw_value; do
    name=${example##*/}
    cp -r "idf/examples/$example" "$name"
    # blink takes the driver of its light from Espressif's registry: this version of it, by its hash.
    if [ "$name" = blink ]; then
        cat > blink/dependencies.lock <<'LOCK'
dependencies:
  espressif/led_strip:
    component_hash: 027f68f2b57b0dca1d68dff6cc1139d9093825aa808c2bc3ca42bb2ce530fce9
    dependencies:
    - name: idf
      require: private
      version: '>=5.2'
    source:
      registry_url: https://components.espressif.com/
      type: service
    version: 3.1.1
  idf:
    source:
      type: idf
    version: 5.5.7
direct_dependencies:
- espressif/led_strip
manifest_hash: cdcc77aff1f56b906c61e51c8f438577513c8d92aa9dfd7bf655f126d2b2d320
target: esp32c3
version: 2.0.0
LOCK
    fi
    if ! (cd "$name" && python "$IDF_PATH/tools/idf.py" set-target esp32c3 build merge-bin -o "$to/$name.bin") > log.txt 2>&1; then
        tail -n 60 log.txt
        exit 1
    fi
done
grep -q "component_hash: 027f68f2b57b0dca1d68dff6cc1139d9093825aa808c2bc3ca42bb2ce530fce9" blink/dependencies.lock
cp idf/LICENSE "$to/"
