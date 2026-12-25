# A scale at the end of an RS-485 bus

Any USB-C charger feeds it; it answers `?` with what a load cell of four wires gives, in microvolts per volt. It is made of
four finished circuits of `registry/block`, `usb-c-5v`, `rail-3v3`, `load-cell` and `rs485`, and a CH32V003.

    nihilo -C examples/blocks/scale fab

It has not been built. What `fab` computed:

`nihilo fab` ends with 0 on 25 December 2026 (scenarios of commit 6c175ab95, program and packages of d79172ed0): the device survives all 262 attacks, the hottest part is `rail.ldo` at 45 °C with 40 °C
around it, the test finds 56 % of 334 assembly mistakes, and one device costs 17.49 USD at 5 pieces without shipping and taxes.
