#!/bin/bash
# The published firmware 1.2.1 of the moteus motor controller, to /opt/nihilo-moteus; as root.
# Apache-2.0, Copyright mjbots Robotic Systems, LLC: only a referee for tests, nothing of it gets into a device.
set -e
rm -rf /opt/nihilo-moteus && mkdir -p /opt/nihilo-moteus && cd /opt/nihilo-moteus
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o moteus-fw.elf \
    "https://github.com/mjbots/moteus/releases/download/firmware%2Fv1.2.1/moteus-fw-1.2.1+g715c18c227.elf"
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o LICENSE https://raw.githubusercontent.com/mjbots/moteus/firmware/v1.2.1/LICENSE
echo "13fd8e84f3ba8b88d87f56bad28baf33519016331343efb2929ef4e529885cab  moteus-fw.elf" | sha256sum -c -
objcopy=$(command -v llvm-objcopy-18 || command -v llvm-objcopy || command -v arm-none-eabi-objcopy)
"$objcopy" -O binary moteus-fw.elf moteus-fw.bin
