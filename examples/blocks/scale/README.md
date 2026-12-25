# A scale at the end of an RS-485 bus

Any USB-C charger feeds it; it answers `?` with what a load cell of four wires gives, in microvolts per volt. It is made of
four finished circuits of `registry/block`, `usb-c-5v`, `rail-3v3`, `load-cell` and `rs485`, and a CH32V003.

    nihilo -C examples/blocks/scale fab

It has not been built. What `fab` computed:

FIGURES
