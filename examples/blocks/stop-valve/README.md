# A valve behind two stop contacts

24 V in, one valve out, which opens by a program and closes when either contact of the stop button opens; the current is measured.
It is made of four finished circuits of `registry/block`, `input-24v`, `rail-3v3`, `stop-two-channels` and `current-both-ways`, and a
CH32V003. Nobody has judged its safety: `stop-two-channels` says what is left to whoever uses it.

When the two contacts do not agree the valve closes and the lamp blinks. It opens again once both have been seen open together, so
press the stop, let go of it and press the button. When a transistor has not opened the board stays off until its supply has been off.

    nihilo -C examples/blocks/stop-valve fab

It has not been built.

Draft: a whole `nihilo fab` of it has not ended with 0 yet.
