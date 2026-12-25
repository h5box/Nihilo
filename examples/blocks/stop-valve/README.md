# A valve behind two stop contacts

24 V in, one valve out, which opens by a program and closes when either contact of the stop button opens; the current is measured.
It is made of five finished circuits of `registry/block`, `input-24v`, `rail-3v3`, `stop-two-channels`, `current-both-ways` and
`valve`, and a CH32V003. Nobody has judged its safety: `stop-two-channels` says what is left to whoever uses it.

    nihilo -C examples/blocks/stop-valve fab

It has not been built.

Draft: `nihilo fab` ends with 1. Of 340 attacks four are not survived: when a wire of a stop contact touches ground for a
second, the program takes the stop for broken and keeps the valve shut until the supply has been off (R004). That is what it is
meant to do, but `fab` asks that a device finds back to work by itself.
