#!/bin/bash
# The published firmware of the KRC actuator, to /opt/nihilo-krc; as root.
# MIT, Copyright (c) 2026 Koshiro Robot Creator: only a referee for tests, nothing of it gets into a device.
set -e
from=https://raw.githubusercontent.com/KoshiroRobot/KRC-Actuator/5abb8482171ed2bd76223d1bfe3baabb3d0889c9
rm -rf /opt/nihilo-krc && mkdir -p /opt/nihilo-krc && cd /opt/nihilo-krc
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o KRC_Actuator.bin $from/firmware/prebuilt/KRC_Actuator.bin
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o LICENSE $from/LICENSE
echo "046f954e66c9885e163dd9c668584cd3ce60412a2f9bc02101e82b31c572703d  KRC_Actuator.bin" | sha256sum -c -
