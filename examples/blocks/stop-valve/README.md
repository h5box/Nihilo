# A valve behind two stop contacts

24 V in, one valve out, which opens by a program and closes when either contact of the stop button opens; the current is measured.
It is made of four finished circuits of `registry/block`, `input-24v`, `rail-3v3`, `stop-two-channels` and `current-both-ways`, and a
CH32V003. Nobody has judged its safety: `stop-two-channels` says what is left to whoever uses it.

When the two contacts do not agree the valve closes and the lamp blinks. It opens again once both have been seen open together, so
press the stop, let go of it and press the button. When a transistor has not opened the board stays off until its supply has been off.

    nihilo -C examples/blocks/stop-valve fab

It has not been built. What `fab` computed:

`nihilo fab` ends with 0 on 27 December 2026 (commit 72ccc8992): the device survives 311 attacks, and 6 more nobody could judge; the
hottest part that lasts is the input chip at 59 °C with 40 °C around it, the test finds 71 % of 527 assembly mistakes, and one device costs
26.20 USD at 5 pieces without shipping and taxes.
