# A valve that closes when its pump gets hot

24 V in, one valve of up to 1.1 A out, a thermistor on the pump. Hotter than 85 °C, or with a wire of the thermistor off, the
valve closes. No program is in it. It is made of four finished circuits of `registry/block`: `input-24v`, `rail-3v3`,
`temperature-limit` and `valve`.

    nihilo -C examples/blocks/valve-guard fab

It has not been built. What `fab` computed:

`nihilo fab` ends with 0 on 25 December 2026 (commit 162c499ad): the device survives all 173 attacks, the hottest part is `valve.bridge` at 81 °C with 40 °C
around it, the test finds 57 % of 301 assembly mistakes, and one device costs 18.79 USD at 5 pieces without shipping and taxes.
