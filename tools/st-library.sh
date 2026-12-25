#!/bin/bash
# ST's own library for the STM32G4 and the headers by ST and Arm that it needs, to /opt/nihilo-st; as root.
# BSD-3-Clause and Apache-2.0: only a referee for tests, nothing of it gets into a device.
set -e
to=/opt/nihilo-st
rm -rf $to && mkdir -p $to/hal $to/device $to/core
fetch() { # directory, address, checksum
  archive=$(mktemp)
  curl -sSfL --retry 3 -o "$archive" "$2"
  echo "$3  $archive" | sha256sum -c -
  tar -xzf "$archive" -C "$1" --strip-components=1
  rm "$archive"
}
fetch $to/hal https://codeload.github.com/STMicroelectronics/stm32g4xx-hal-driver/tar.gz/refs/tags/v1.2.7 \
  a1129cebc41e1edda1ba81cd3a43d91fcc8b508a1c318cde9f9f136aba50909f
fetch $to/device https://codeload.github.com/STMicroelectronics/cmsis-device-g4/tar.gz/refs/tags/v1.2.6 \
  a150d4b334610d8d8445385e9104d08aa7ae8c4e443b2a7dc6f19c9711d8bb4c
cd $to/core
for file in core_cm4.h cmsis_compiler.h cmsis_gcc.h cmsis_version.h mpu_armv7.h; do
  curl -sSfL --retry 3 -O "https://raw.githubusercontent.com/ARM-software/CMSIS_5/5.9.0/CMSIS/Core/Include/$file"
done
sha256sum -c - <<'END'
f5b63d52dd1557b15ca414cb59c264f595a7b5669db2a5878dffe22f4caedc8c  core_cm4.h
b51963d271c1571ca3463654c76aa7ea50c4eac5d0a2710df10414ac64d9e0f8  cmsis_compiler.h
43bfd1fe69fbbc2ca70aaf7d43cc3e20f16e0c7f66e1bdef9b51af6dc14b2617  cmsis_gcc.h
184c19fd3ee73632edf35a0b4d49cd48be75fbf49e6ccb19d9db05fa83bea4b3  cmsis_version.h
29206b52ee02290ed6f5a5415ebd4187de802cf176d9b3cb844390d8e5571372  mpu_armv7.h
END
# Examples of ST that compare what they compute with values of their own. BSD-3-Clause; a commit is a checksum.
examples() { # directory, repository, commit, paths
  mkdir -p "$1" && cd "$1"
  git init -q
  git sparse-checkout set --no-cone "${@:4}"
  git fetch -q --depth 1 --filter=blob:none "https://github.com/STMicroelectronics/$2" "$3"
  git checkout -q FETCH_HEAD
  test "$(git rev-parse HEAD)" = "$3"
}
examples $to/cube STM32CubeG4 d11b194a9f05d1b143d154771f3dbc282c8052a5 \
  /Projects/NUCLEO-G431RB/Examples/{CORDIC,CRC,FMAC}/ /Projects/NUCLEO-G431RB/Examples/LICENSE.md
examples $to/board stm32g4xx-nucleo-bsp "$(git -C $to/cube rev-parse HEAD:Drivers/BSP/STM32G4xx_Nucleo)" '/*.c' '/*.h' /LICENSE.md
