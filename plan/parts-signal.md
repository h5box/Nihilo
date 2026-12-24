# Parts: signals (`parts-signal`)

Read `plan/parts.md`, then your list, `plan/lists/parts-signal.txt`. You own `registry/comms`,
`registry/analog`, `registry/logic` (what is there stays), `registry/memory`, `registry/clock`.

First what others wait for: the model `gate` (logic with a truth table as a column; three sessions use it),
the buffers that turn a serial port into the one-wire bus of machine A, CH343P, the CAN FD transceivers
TJA1051 and TCAN; then `serial-adc`, RS-485, amplifiers, multiplexers, expanders, memories.

A transceiver hears a message on one port and sends it on at the other (contract C3): without supply, in
standby, with a dominant pin that hangs, with a bus that is shorted or has no resistors at its ends it does
what the datasheet says. The delay of a transceiver counts at 5 Mbit/s.
