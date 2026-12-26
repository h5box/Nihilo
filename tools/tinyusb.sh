#!/bin/bash
# TinyUSB to /opt/nihilo-tinyusb; as root.
# MIT, Copyright (c) 2012-2026, Ha Thach (tinyusb.org): only a referee for tests, nothing of it gets into a device.
set -e
to=/opt/nihilo-tinyusb
archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o "$archive" \
  https://codeload.github.com/hathach/tinyusb/tar.gz/2d09fd9ba9179ce2ed3853a685d65bfbd35165a6
echo "42b8d26e2c1fa861e7a0f97d7c8a80216a1f0885c8c811fefa546346fd9eafdc  $archive" | sha256sum -c -
rm -rf $to && mkdir -p $to
tar -xzf "$archive" -C $to --strip-components=1
