#!/bin/bash
# Fetch and pin unmodified third-party firmware kits outside the repository
# for guest-08 evaluation. Commits no third-party code into Nihilo.
# Usage: KITS_DIR=/tmp/nihilo-guest08-kits ./plan/guests/08/fetch-kits.sh
set -euo pipefail

KITS_DIR="${KITS_DIR:-/tmp/nihilo-guest08-kits}"
mkdir -p "$KITS_DIR"

fetch_git() {
    local name="$1" url="$2" rev="$3"
    local dir="$KITS_DIR/$name"
    if [ ! -d "$dir/.git" ]; then
        git clone --filter=blob:none --no-checkout "$url" "$dir"
    fi
    git -C "$dir" fetch --depth=1 origin "$rev"
    git -C "$dir" checkout --force "$rev"
    local got
    got="$(git -C "$dir" rev-parse HEAD)"
    if [ "$got" != "$rev" ]; then
        echo "ERROR: $name checked out $got, expected $rev" >&2
        exit 1
    fi
    echo "OK: $name @ $got"
}

fetch_git ch32fun             https://github.com/cnlohr/ch32fun.git                        b199fa5163743c5fdc7105207fcb2e3ec694a434
fetch_git ch32v003-evt        https://github.com/openwch/ch32v003.git                      4e1b7437ada5d3ae8831a6f4b811a6320e4e23c7
fetch_git esp32c3-direct-boot https://github.com/espressif/esp32c3-direct-boot-example.git bac08da009a120fbca7f6b290d270fd5bf4df819
fetch_git pico-sdk            https://github.com/raspberrypi/pico-sdk.git                  079c6f39023649b154152db30f1d781e884879bc
fetch_git pico-examples       https://github.com/raspberrypi/pico-examples.git             0d62f75bafc2c8120d3276c3343d1a9195e909e9
fetch_git STM32CubeG0         https://github.com/STMicroelectronics/STM32CubeG0.git        51075a5d4cb5147e46e3747ecaa3b699377c330f
fetch_git STM32CubeG4         https://github.com/STMicroelectronics/STM32CubeG4.git        140db648b016ba49b05ca790b5b66e3477807839
fetch_git STM32CubeF4         https://github.com/STMicroelectronics/STM32CubeF4.git        fedbbfd96972b1d6d6a59dc96e3c23ebb4ae2c06
fetch_git libopencm3          https://github.com/libopencm3/libopencm3.git                 a3977e14519e4cff8d1feb96445655465797908b
fetch_git libopencm3-examples https://github.com/libopencm3/libopencm3-examples.git        15637e291b8ca228e35d5f657ed15f3b8958fa0c
fetch_git ChibiOS             https://github.com/ChibiOS/ChibiOS.git                       fd2e59c34878b1ef93ef5358f11fb5cc830027ff
fetch_git tinyusb             https://github.com/hathach/tinyusb.git                       2d09fd9ba9179ce2ed3853a685d65bfbd35165a6
fetch_git FreeRTOS-Kernel     https://github.com/FreeRTOS/FreeRTOS-Kernel.git              c47de1b5fa835d94dca33d393ff0cd9a24fa4945
fetch_git embassy             https://github.com/embassy-rs/embassy.git                    8d6bfc1a2c7ca3bc932d3f9ac899db6d81b7508f
fetch_git zephyr              https://github.com/zephyrproject-rtos/zephyr.git             7823374e872145b5bd018bfe447839eb36042611
fetch_git esp-hal             https://github.com/esp-rs/esp-hal.git                        4ea7589fcc31ac4e4c3a359a088ac199695900e1

# Submodules required for Cube HAL/CMSIS/BSP/Middlewares, FreeRTOS RP2350 port, and libopencm3 examples
for cube in STM32CubeG0 STM32CubeG4 STM32CubeF4; do
    git -C "$KITS_DIR/$cube" submodule update --init --depth=1 \
        Drivers/CMSIS Drivers/BSP \
        $(git -C "$KITS_DIR/$cube" submodule status | awk '{print $2}' | grep -E 'HAL_Driver|FreeRTOS|USB_Device' || true)
done
git -C "$KITS_DIR/FreeRTOS-Kernel" submodule update --init --depth=1 \
    portable/ThirdParty/Partner-Supported-Ports \
    portable/ThirdParty/Community-Supported-Ports
ln -sfn "$KITS_DIR/libopencm3" "$KITS_DIR/libopencm3-examples/libopencm3"

# For Zephyr builds, run `west init -l "$KITS_DIR/zephyr"` and
# `west update --narrow -o=--depth=1 cmsis cmsis_6 hal_stm32 hal_rpi_pico hal_espressif hal_wch`
# (pins hal_wch @ 1de9d3e406726702ce7cfc504509a02ecc463554 per zephyr/west.yml).

