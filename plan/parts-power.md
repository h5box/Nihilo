# Parts: power (`parts-power`)

Read `plan/parts.md`, then your list, `plan/lists/parts-power.txt`. You own `registry/power`,
`registry/battery`, `registry/monitor` (new packages; what is there stays).

First what the demonstrators need: buck converters from 12 V and 24 V to 5 V and 3.3 V, the monitor
INA226, the switched servo supply of machine A (a high-side switch or P-channel transistor with a
defined slope, off without firmware), eFuse and reverse polarity, then pre-charge and battery monitor of C.

`converter` is the model that matters most: averaged in `fast` (loop, current limit, soft start,
efficiency, what it draws at the input), switching in `exact`, both compared with each other and with a
circuit in ngspice; it uses the element `bridge` of the solver. Until that is there: linear regulators,
references, load switches, supervisors.

The question that every supply must answer in simulation: what happens at a slow rise, a sag to half, a
short circuit, a load step, and with energy that comes back from a braking motor.
