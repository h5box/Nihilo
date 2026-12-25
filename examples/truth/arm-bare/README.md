# The firmware of examples/arm-driver on a bare chip

`main.nhl` is a bought ESP32-C3 board with nothing at its pins, but with the names and pins of examples/arm-driver: with that example's `fw/` beside it and
`#define BOARD_MONITOR_ADDRESS 0x40` and `#define BOARD_SENSE ((hal_i2c){.sda = HAL_IO10, .scl = HAL_IO3})` in front of `board.h`'s users, `nihilo firmware`
makes the same 16308 bytes as the example itself (that of 07b4aa3d, sha256 b2b0ef2f...). So one image ran on the chip and here.

    ask.py OUT.json [PORT]     on the chip; or PORT = the pseudo terminal that `nihilo sim --live` names

27 questions as LeRobot and the board's own programs ask them (its registers, a gripper, sockets, a wrong sum, noise before a question, a servo that is not
there, stop, go on), then one question a thousand times, then five seconds at the pace of LeRobot, 50 rounds a second.
