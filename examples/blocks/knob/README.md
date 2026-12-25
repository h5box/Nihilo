# A lamp that a knob switches

24 V in, a lamp of 5 V and up to 1.5 A out. A magnet in the knob says on or off; above 85 °C, with a wire of the thermistor off
or with a program that hangs, the lamp goes out within half a second. It is made of six finished circuits of `registry/block`,
`input-24v`, `buck-3a`, `rail-3v3`, `shaft-encoder`, `thermistor` and `watchdog`, and a CH32V003.

    nihilo -C examples/blocks/knob fab

It has not been built.

Draft: a whole `nihilo fab` of it has not ended with 0 yet.
