# A wheel that turns as fast as the bus says

24 V in, a gear motor of 200 turns a minute out, and CAN FD at 1 and 5 Mbit/s to whoever commands. A magnet on the wheel tells how
fast it really turns. What the wheel gives back while it slows down burns in a resistor, for the input lets nothing back into the
supply. A wheel that hears nothing for 0.1 s lets go of its motor. It is made of seven finished circuits of `registry/block`,
`input-24v`, `buck-3a`, `rail-3v3`, `brushed-motor`, `motor-brake`, `shaft-encoder` and `can-fd`, and an STM32G431.

    nihilo -C examples/blocks/wheel fab

| frame | bytes |
|---|---|
| `101`, to the wheel, every 50 ms or so | turns a minute, 16 bits with a sign, the low byte first; 0: stop and hold |
| `102`, from the wheel, every 20 ms | bits: 1 its motor is let go of, 2 the bridge has found a short, 4 the encoder is silent or its magnet gone, 8 the brake burns, 16 its supply was lifted beyond what the brake allows; turns a minute, 16 bits with a sign; place in 4096 steps of a turn, 16 bits |

After a short, when its encoder has three times in a row not answered or told of a speed that the motor does not reach, or when
nobody burns what it gives back, it stays off until it has been told to stop or has been told
nothing for 0.1 s: whoever begins anew after that has it tried anew. It measures its supply, so it turns as fast at 24 V as at 28 V.

It has not been built.

Draft: a whole `nihilo fab` of it has not ended with 0 yet.
