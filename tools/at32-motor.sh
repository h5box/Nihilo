#!/bin/bash
# at32-motor.sh [DIR]: Artery's program for its low-voltage motor board with an AT32M412, to /opt/nihilo-at32-motor; as
# root. With DIR its archive stays there and is not fetched a second time. Its core comes compiled, without a licence of
# its own: a referee for tests, built and run where it lies. Nothing of it is in this repository or gets into a device.
set -e
"$(dirname "$0")/artery.sh" "$1" Applications/MotorControl/BSP/AT32M412_LV_MC_Library_Porject_V2.1.5.zip \
  49ef2e60b6301c2e4363a57101f045b6b3b0a5f0613ff5cb17f7c6564dd99cad /opt/nihilo-at32-motor \
  'libraries/*' 'mclib/*' 'at32m412_lv_motor_ev/at32m412/pmsm_foc_hall_sensor/*'
