#!/bin/bash
# at32-library.sh [DIR]: Artery's own library for the AT32M412 and M416, with its examples and register descriptions, to
# /opt/nihilo-at32; as root. With DIR its archive stays there and is not fetched a second time. BSD-3-Clause, and the
# headers of Arm Apache-2.0: only a referee for tests, nothing of it gets into a device.
set -e
"$(dirname "$0")/artery.sh" "$1" BSP/AT32M412_416_Firmware_Library_V2.0.5.zip \
  7e030862e1cbf43646addf909463ba179b29e3ef57cf5dc056d0b2883ea90f94 /opt/nihilo-at32 \
  'libraries/cmsis/cm4/*' 'libraries/drivers/*' 'middlewares/i2c_application_library/*' \
  'project/at_start_m412/templates/*' 'project/at_start_m416/templates/*' LICENSE.md
