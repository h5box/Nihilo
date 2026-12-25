# A valve that closes when its pump gets hot

24 V in, one valve of up to 1.1 A out, a thermistor on the pump. Hotter than 85 °C, or with a wire of the thermistor off, the
valve closes. No program is in it. It is made of four finished circuits of `registry/block`: `input-24v`, `rail-3v3`,
`temperature-limit` and `valve`.

    nihilo -C examples/blocks/valve-guard fab

It has not been built. What `fab` computed:

FIGURES
