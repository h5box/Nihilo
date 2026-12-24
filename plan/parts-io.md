# Parts: outside world (`parts-io`)

Read `plan/parts.md`, then your list, `plan/lists/parts-io.txt`. You own `registry/sensor`,
`registry/connector`, `registry/switch`, `registry/display`, `registry/sounder` (what is there stays),
`registry/relay`, `registry/audio`, `registry/radio`.

First: the connectors of the demonstrators with current per contact and mating part - XT30, XT60, JST
XH/EH/GH/PH/SH, screw terminals, USB-C with its data pair (`dp dm`), pin headers, an emergency stop button as an
off-board part. Then the model `regmap`: a table of registers with reset values, rights and side effects, given as
a CSV, from which twenty-eight parts of four sessions are made. Both within three hours.

Then sensors of environment, light and distance, switches and relays, displays, audio, radio modules with a serial
interface.

Connectors decide whether a machine can be put together: pin 1, the side that carries the voltage, which half
has the pins, what happens when it is plugged in the wrong way round.
