#!/bin/bash
# Artery's program for its low-voltage motor board with an AT32M412, to /opt/nihilo-at32-motor; as root. Its core comes
# compiled, without a licence of its own: a referee for tests, built and run where it lies. Nothing of it is in this
# repository or gets into a device.
set -e
to=/opt/nihilo-at32-motor
archive=$(mktemp)
curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o "$archive" \
  https://www.arterychip.com/download/Applications/MotorControl/BSP/AT32M412_LV_MC_Library_Porject_V2.1.5.zip
echo "49ef2e60b6301c2e4363a57101f045b6b3b0a5f0613ff5cb17f7c6564dd99cad  $archive" | sha256sum -c -
rm -rf $to && mkdir -p $to
unzip -q "$archive" -d $to 'libraries/*' 'mclib/*' 'at32m412_lv_motor_ev/at32m412/pmsm_foc_hall_sensor/*'
rm "$archive"
