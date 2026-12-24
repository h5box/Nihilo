# The arm (`arm`)

Machine A: `examples/arm-driver`, a board that a person can order, and an SO-101 arm that programs of
others cannot tell from a real one. New packages: `registry/servo`, `registry/firmware/{sts-servo,motion}`.

1. **The servo STS3215** as a part that is bought: its register table (addresses in
   `plan/facts/robots.md`, 4.1), packets with checksum, return delay, sync read and sync write, identifier and
   baud rate that can be changed, limits, overload protection, temperature; inside a DC motor, gear friction, position
   loop with the published numbers (BAM, Apache-2.0). The datasheet says 2.94 Nm at 12 V, the fit 6.6 Nm: keep both,
   say which one counts and why.
2. **LeRobot**, unmodified, installed from its own package in a test of its own: its Feetech driver
   finds, calibrates, reads and moves the servos over a pseudo terminal (contract C13). Begin tonight with a
   server that speaks for six servos, without a board; then through the simulated board.
3. **The board**: ESP32-C3-MINI-1, USB-C, 9 to 12.6 V over XT30, 5 V and 3.3 V, one-wire bus with buffers,
   sockets for eight servos, servo supply switched and measured (six blocked servos draw some 16 A), an
   emergency stop that takes the supply away without firmware and says so to the firmware, one light, one button. Its
   housing bolts to the arm. Until the ESP32-C3 runs, the bus side can be tried with the CH32V003, whose serial port hits
   1 Mbit/s exactly.
4. **Firmware**: passes the bus through from USB transparently, supervises current, voltage and temperature, stops
   the arm softly, remembers why.
5. **Scenarios and attacks**: LeRobot moves the arm along a path; one and six servos blocked, bus wire cut, two
   servos with one number, supply reversed, 9 V sag, servo at 70 C, stop in motion, USB pulled in motion.
6. The path agrees with MuJoCo within 1 degree; `dynamics` brings the bodies.
7. **Factory files** that pass every check, with the price of the arm's parts beside those of the board.

After that: **machine C**, `examples/arm6`, six joints B with hub and power board, together with `machine`,
`runtime` and `joint`.

Facts: `plan/facts/robots.md`, sections 3.1, 4.1 and 6.
