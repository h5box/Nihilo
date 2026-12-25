# 5 V from the higher of two supplies

Two supplies of 20 V to 28 V in, 5 V out as long as the program runs. When one goes, the other one feeds on. It is made of four
finished circuits of `registry/block`, `higher-of-two`, `buck-3a`, `rail-3v3` and `watchdog`, and a CH32V003.

    nihilo -C examples/blocks/two-supplies fab

It has not been built.

Draft: a whole `nihilo fab` of it has not ended with 0 yet.
