#!/bin/bash
# The SDK of the RP2350's maker, 2.3.1, to /opt/nihilo-pico-sdk; as root.
# BSD-3-Clause, Copyright 2020 (c) 2020 Raspberry Pi (Trading) Ltd.: only a referee for tests, nothing of it gets into a device.
# The tests build with cmake, make and gcc-arm-none-eabi with libstdc++-arm-none-eabi-newlib. Its USB needs tools/tinyusb.sh.
set -e
to=/opt/nihilo-pico-sdk
archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o "$archive" \
  https://codeload.github.com/raspberrypi/pico-sdk/tar.gz/079c6f39023649b154152db30f1d781e884879bc
echo "626ef3c5b364080eb3989e33d5b21f7af694e6c226c3e2154547ad447e9fe6d2  $archive" | sha256sum -c -
rm -rf $to && mkdir -p $to
tar -xzf "$archive" -C $to --strip-components=1
