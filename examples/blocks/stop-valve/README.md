# A valve behind two stop contacts

24 V in, one valve out, which opens by a program and closes when either contact of the stop button opens; the current is measured.
It is made of five finished circuits of `registry/block`, `input-24v`, `rail-3v3`, `stop-two-channels`, `current-both-ways` and
`valve`, and a CH32V003. Nobody has judged its safety: `stop-two-channels` says what is left to whoever uses it.

    nihilo -C examples/blocks/stop-valve fab

It has not been built.

Draft: a whole `nihilo fab` of it has not ended with 0 yet.
