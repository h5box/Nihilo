# A lamp that a knob switches

24 V in, a lamp of 5 V and up to 1.5 A out. A magnet in the knob says on or off; above 85 °C, with a wire of the thermistor off
or with a program that hangs, the lamp goes out within half a second. It is made of six finished circuits of `registry/block`,
`input-24v`, `buck-3a`, `rail-3v3`, `shaft-encoder`, `thermistor` and `watchdog`, and a CH32V003.

    nihilo -C examples/blocks/knob fab

It has not been built. What `fab` computed:

`nihilo fab` ends with 0 on 28 December 2026 (commit f7eee892e): the device survives 217 attacks, five more could not be judged;
the hottest part is `five.b.chip` at 62 °C with 40 °C around it, the test finds 72 % of 448 assembly mistakes, and one device costs
26.06 USD at 5 pieces without shipping and taxes. No scenario takes the 3 A that `buck-3a` can give: the lamp here draws 1.07 A at most.
