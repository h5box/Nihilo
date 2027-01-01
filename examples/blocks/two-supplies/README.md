# 5 V from the higher of two supplies

Two supplies of 20 V to 28 V in, 5 V out as long as the program runs. When one goes, the other one feeds on. It is made of four
finished circuits of `registry/block`, `higher-of-two`, `buck-3a`, `rail-3v3` and `watchdog`, and a CH32V003.

    nihilo -C examples/blocks/two-supplies fab

It has not been built. What `fab` computed:

`nihilo fab` ends with 0 on 28 December 2026 (commit 5d941a845): the device survives all 184 attacks, the test finds 68 % of 352
assembly mistakes, and one device costs 27.50 USD at 5 pieces without shipping and taxes.
