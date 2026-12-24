# Runtime (`runtime`)

What was one board becomes a machine of boards. All models of parts are written against
`nh_model.h`, so its new functions come first.

1. **Contract C3 and C6 in `nh_model.h`** with a working first version in `fast` within ninety minutes:
   `nh_msg`, `nh_send`, `heard`, `sent`, `spi`, `nh_pwm`; `nh_angle`, `nh_speed`, `nh_torque`, `nh_amps`.
   SPI and the one-wire bus first, then CAN with arbitration and acknowledge, then RS-485. Then in
   `exact`. Tell the parts sessions by the commit; what is not there yet refuses aloud.
2. **Several controllers** on the clock of one device, contract C5; `cpu` owns the side of the core.
3. **Units of a machine**: each has its own circuit, parts and cores in one process. They exchange
   messages at the end of a transfer and supplies through cables of resistance and inductance in a step
   of some microseconds; what the step costs in accuracy is tested against ngspice (2 % for the drop, no
   oscillation that is not there). A stop, a cut wire, a blocked joint. Ground shift between boards is
   reported, not simulated.
4. **Threads**, one per unit where it pays; the same bytes with any number of them.
5. **Contract C13**, `nihilo sim --live`: a pseudo terminal, the clock of the wall. `arm` needs it by the
   evening for LeRobot: a first version with one board early.
6. Bodies from `dynamics` in a step of 0.1 to 1 ms.

Snapshots, forks, tapes, reports and limits keep working with all of it, or say that they do not.
Speed is a feature: measure one, two and six units in every delivery and write the numbers down. The aim
is one joint with its real firmware in real time on one core with an averaged power stage.

Proof: two boards joined by RS-485 behave as the same circuit on one board; swapped, cut and shorted bus
wires and wrong baud rates fail as they do in reality; an empty bus error counter counts as the
standard says.

Facts: `plan/facts/robots.md`, sections 2 (bus budget) and 4.2.
