#!/bin/bash
# The released firmware of the ODrive v3.6, fw-v0.5.6, to /opt/nihilo-odrive; as root.
# MIT, Copyright (c) 2016-2018 ODrive Robotics: only a referee for tests, nothing of it gets into a device.
set -e
from=https://github.com/odriverobotics/ODrive
rm -rf /opt/nihilo-odrive && mkdir -p /opt/nihilo-odrive && cd /opt/nihilo-odrive
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o ODriveFirmware_v3.6-56V.elf \
  $from/releases/download/fw-v0.5.6/ODriveFirmware_v3.6-56V.elf
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o LICENSE.md \
  https://raw.githubusercontent.com/odriverobotics/ODrive/fw-v0.5.6/LICENSE.md
echo "1a02ec5ef8472d17a52b207f64cda804392343a7b98b9f317eb713588444d5b9  ODriveFirmware_v3.6-56V.elf" | sha256sum -c -
