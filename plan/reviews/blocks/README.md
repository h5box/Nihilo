# Second look, 24 December 2026: three repaired blocks and five new ones

Branch `claude/nihilo-parts-signal`, commit a48c9305, the program of the fourth train (955b8c72), registry of that commit. How I know: **V** a run of the
program, **S** ngspice, **D** the maker's datasheet, **C** calculated, **R** read in the source, **B** believed. The devices named here and the net lists lie
beside this file (`run/`, `spice/`); logs do not. Nothing was measured on hardware.

## 0. Worst first

1. **No block takes another voltage than the one written at its port.** A user's first line fails: 12 V at `valve.vin` (brief: 7 to 28 V), 5 V at
   `temperature-limit.vcc` (2.8 to 5.5 V), and so on: `run/u8`, nine times `error[E050]: V12 (12V) and v.vin (24V) are wired together`, in
   higher-of-two (in_a, in_b, vout), current-both-ways (in, out, vcc), load-cell, temperature-limit, valve. Every range in the briefs is out of reach.
   **Repair, tried:** ports without a voltage (`port vin amps 1.5A`): `run/u5`, a valve of 12 V, `check` clean, 11.8 V at the coil; `run/u8` with all five blocks so: no E050 left
   (V; `excite` of load-cell then has an unknown voltage, C005, and wants thought). One scenario per
   block at the other end of its range *as a net of that voltage*, not only as a stimulus. *Block's author.*
2. **current-both-ways reads 27 % too much on its own board; the brief says 1.3 %.** `run/cur-k1`, full `fab`: `P008: the current through x.shunt is
   measured 26.7 % too large: copper between it and x.r_high.A and x.r_low.A makes 7.603mV beside its own 28.5mV`. The layout puts both 22 ohm at the
   chip, nothing at the shunt. With both within 3 mm of the shunt's pads (`run/cur-k2`) 11.4 % are left: a module cannot say "tap the inner edge of
   the pad". With 1 mohm and 38 A (`run/cur-40`): 53.4 %, the shunt at 115 C in a room of 40 C, its capacitor at 81 of 85 C, and "a short of out does not harm
   it" meets `S003 x.shunt: peak current of 196.8A, the limit is 122.5A`. As the package stands, the program says only 7.7 % and only warns, because `nihilo-physics/src/shunt.rs` (`listeners`) keeps the first pin
   of a chip on a net: here VBUS, which measures volts, not the tap. *Author (place at the shunt), owner of the layout (a tap at the pad), owner of
   nihilo-physics (all taps, the worst counts).*
3. **valve: 1.2 A for good are the numbers of a cold, typical chip.** "Up to 0.57 ohm" and "1.1 W, 43 K" are typical at 25 C; the table allows 0.68 ohm, and
   figure 1 multiplies by 1.55 at 125 C (D, SLVSCY9B p. 5, 6). `run/u10a`, 1.2 A for good in a room of 60 C, 60 x 40 mm of board: `P001 v.bridge.c_vm gets 89 C hot, its limit
   is 85 C`, the bridge at 102 C with 0.565 ohm (V), which makes 47 K/W. With the hot resistance that is 121 C typical, 149 C at worst, where the chip switches itself off at 150 C (C); the
   "2 cm2" of the brief are far less copper than this board. 0.8 A: 100 C at worst in 60 C. The model has 0.565 ohm at every temperature. *Author: "0.8 A for good at 60 C,
   1.2 A at 40 C". Owner of motor-driver/h-bridge: the resistance of the hot chip. Owner of passive: every ceramic has 85 C there, but both 100 nF of 50 V in the catalog
   are X7R, made for 125 C; that error is a false alarm which stops a board (R).* The package's brief says 1.3 A, the module's 1.2 A.
4. **Whoever obeys the brief still gets "no package".** Four cases in which the real board would live, or the brief says what happens, and `fab` refuses it (V):
   - *rs485*: `run/u11`, a node on 24 V beside its bus terminals, talking: `miswire bus.P1 to IN (24V) for 1s: x.node.phy.VCC: voltage of 23.94V, the limit is 7V`, damaged, for each wire. The brief says 70 V. The model's driver
     is `switch high_a VCC A ron 15.5ohm`: the 24 V run through it into the supply. The real one limits itself to 250 mA from -70 to 70 V (D, SLLSF20B p. 6) and lets nothing back into VCC, I believe (B). RS-485 in a cabinet of 24 V is what this block is for. *Owner of comms/rs485.*
   - *load-cell*: `miswire plug.P1 to GND for good: x.r_feed: heat of 487.8mW, the limit is 100mW`: every board with a plug for the cell. The brief says "burns r_feed first". *Author: 47 ohm of 1 W.*
   - *higher-of-two*: a short behind it with the fuse the brief asks for (hot 3 below). *Owner of fuse/0451: the simulated fuse has to melt at its 5.6 A2s; and one of 7 A.*
   - *valve*: the ceramics of 85 C (finding 3). *Owner of passive.*
5. **The fourth train refuses every board with a valve:** `error[C020]: x.keeps carries 37.79A, its limit is 2A`. The rule that knows better is in 44b9606c.
   Block and program must go into the same train. I judged with a copy of the diode's rating. *Who assembles the train.*
6. **rail-3v3 behind a plug: 12.7 V at pins that bear 6.5 V.** `run/u3`: 5 V at the end of a metre of cable, plugged in live (V; ngspice 7.0 to 8.6 V for 2
   to 7 us, without the ceramic's loss of capacitance). `power/usb-c-3v3` damps exactly this with 0.56 ohm and 10 uF. Its module brief is 26
   characters long: that `good` is low while bad, 200 ms, 2.93 V, 110 mA at 85 C and "no more than 73 mA before there is voltage" stand in
   comments, which `explain` does not show. *Author: the damping, or "behind a plug use power/usb-c-3v3"; the comments into the brief.*

## 1. The old findings

| | finding of the first look | now | shown by |
|---|---|---|---|
| **hot 1** | live plug lifts `vout` to 90 to 108 V | **gone** | `run/u2` redteam: both plugs live "recovered" (V); 28 V into 56 uF: 35 to 39 V, cold and old 28.6 V (S `spice/hp6.py`), 37.3 V (V, my scenario `empty-28`); without the capacitor the test sees 151 V (V). **Left:** with no load `vout` still stands at 37 V after 15 ms, and nobody says so; a regulator for 30 V behind it dies |
| **hot 2** | reversed live plug beyond 75 V | **gone** | CATHODE-ANODE 58.6 to 67 V (S); the model tells it now: my copy without clamps gives `S002 CATHODE is 77 V above ANODE, it bears 75 V` (V) |
| **hot 3** | short behind the block ends both transistors | **half** | the brief asks for a limit or a fuse "up to 7 A"; a real one leaves the transistor 70 to 90 K warmer (C, with 14 A2s for 7 A, which I assume). But `run/u2f`, a user who obeys: `load.shorted`: damaged, f_a 67.5 A for 5 A, fet_a too, for the simulated fuse never blows; and the only fuse there is, 5 A, carries 3.75 A for long, so "5 A for good" cannot be built |
| **hot 4** | 5 A need copper | **gone** | full `fab` of `run/u2` at 60 C: 81 C in the transistor, no P001, no P003; 25 A2 x 4.9 mohm x 1.9 = 0.23 W (C). P011 (0.20 for 0.30 mm) six times: `clearance` is not in the brief. F018 (vias in the heat pad) comes from the older program, I think (B) |
| **hot 5** | a braking motor | **half** | one sentence, no scenario feeds back |
| **hot 6** | "5 V deep" | **half** | right now (5.38 V in the test, V), but with "no more than 220 uF" in a comment at the port: `explain` shows neither |
| **hot 7** | 100 V capacitor at the wrong pin | **gone** | `c_a`, `c_b` at ANODE, `check` adds none of 50 V (V) |
| **hot 8** | typical numbers as promises | **gone** | 0.25 W, 0.13 mA are the limits (C, D); the price is not said: 9.14 USD for the test device |
| **hot 9** | blind tests | **half** | no capacitor, a bad one, no clamps, clamps of 33 V are noticed; pumps of 10 nF and no `c_a`, `c_b` are not. CATHODE is still an `input`: S006 159 times in the block's own test |
| **rs 1** | 24 V burn the end resistor while somebody talks | **gone** | `run/rswire`: 200 ms of it, no S003 for `r_end` any more (V); 1.88 W x less than 1/2 < 1 W (C). The chip still "burns" (2250 C, redteam of the block's own test: 2 damaged): the simulated driver has no current limit, the real one 250 mA and a thermal switch. Finding 4 |
| **rs 2** | 5 ns edges | **half** | 0.1 m of stub in the brief is right (C: a tenth of 5 ns at 0.2 m/ns); the slow driver is not offered, "could not be bought" I did not check |
| **rs 3** | comment on clamps | **gone** | corrected; "no surges of lightning" is in the brief |
| **rs 4** | `explain` hides conditions | **half** | two ends, ground wire, 67 mA are there; that `talk` high talks, how long to hold it and which wire is A are not (V) |
| **rs 5** | blind tests | **half** | a third 120 ohm and a missing one are noticed (`run/m-rs3`, `m-rs1`), a node without supply is there; `r_listen`, `r_rest` ten times off and 0.1 W instead of 1 W are not (V) |
| **can 1** | 27 V between the wires | **gone** | `run/canwire`: `S002 CANH is 48 V away from CANL, it bears 27 V` at all three chips (V) |
| **can 2** | 70 mA and a reservoir | **half** | 10 uF, 70/110 mA are in block and brief; the model still draws 5 mA, so a charge pump of 50 mA still passes, and nobody notices when the 10 uF are gone (V). Owner of comms/can |
| **can 3** | delay compensation | **half** | a right sentence; no controller of the simulation asks for it |
| **can 4** | split termination | **gone** | 2 x 62 ohm, 47 nF of 100 V (R) |
| **can 5** | `explain` hides conditions | **half** | ends, ground, stubs are there; that `silent` high only listens is not (V) |
| **can 6** | blind tests | **half** | 1 kohm and a dead node are noticed; one end or three ends are not, and cannot be: frames are no voltages here; the test says so |

Gone 9, half 11, still there 0. What is left of the "half" is mostly one thing: **a comment at a port is invisible**, and the language has no
`brief` for a port (R, nihilo-lang/src/inspect.rs). *Owner of nihilo-lang.* Until then each polarity belongs into the module's brief.

## 2. The new blocks

**current-both-ways.** Finding 2 above. Otherwise the numbers are those of SBOSA20A: 40.96 mV, 1.25 uV, 50 uV, 0.3 %, 92 kohm against 2 x 22 ohm = 0.05 % (D, C).
"The rest 1.3 %" holds at room temperature: hot the chip adds 0.3 %, the shunt 0.4 % (2 and 10 mohm) or 2 % (1 mohm, 250 ppm/K in its own package): 2.0 %
and 3.6 % (C). The zero moves by 1 uV for each volt of supply, too (120 dB at least): 24 uV at 24 V, 60 uV at 60 V (D, C). The tests see neither 22 against 220 ohm,
nor `c_in` missing, nor VBUS on the other side (V). 778 characters of brief are more than anybody reads: 20 A, 1.3 %, 0 to 60 V, the rest into the ports.

**valve.** Findings 3 to 5. What it claims about faults is right: 45 V recommended, 50 V at most (D p. 3, 4); chopping from 1.24 to 1.48 A with 47k, 0.58 to 0.70 A with
100k (C); without the diode `vin` rises to 39.8 V (V, the brief says 40). On my board
(`log/u9.red.txt`) each coil wire on ground, on 24 V, on 3.3 V, exchanged, for a second and for good: 18 of 18 unharmed or recovered; sparks of 8 kV at both: unharmed (V). The brief says nothing of sparks, and the maker
only promises 6 kV of the human body model (D p. 3).

**temperature-limit.** The most careful of the five. The trips are right for Murata's table (C, `spice/murata.py`: 42.4, 55.3, 70.1, 84.6, 100.7, 116.9 C, good again 4 to 5 K
below). "3 K more or less" holds up to 70 C; at worst it is 3.4 K at 85 C, 4.2 K at 101 C and 5.4 K at 117 C and 2.8 V, with a thermistor of 1 %; one of 5 % and B 3 % makes it 6.4 K at 85 C
and 9.7 K at 117 C (C). The brief names no tolerance. The package sends the user to `passive/ntc` and `Ntc10k`: neither exists (V: E010). That `ok` is at most 0.5 V when low
stands in a comment only. **At each power-up with a broken wire `ok` is high for 11 ms** (V, `run/u9b`: above 1.5 V from 1.7 to 12.7 ms, 3.1 V): the brief tells of 15 ms only for a wire that
breaks while it is hot. A heater does not mind, a valve may open. Both comparators above their input range answer "broken" (D, LMV331 7.2.2.1), so 2.8 V in the cold is safe. **The probe is at its limit:** on my board `esd +8kV on sensor.P1:
charge of a spark through the protection of 206.1nC, the limit is 200nC` (V), the brief promises 8 kV; 24 V on that wire end both comparators and lift `vcc` to 23 V (V; the brief says "not 12 or 24 V", but in a machine of
24 V that is the wire next to it). One resistor of 4.7 kohm between probe and the two inputs cures the spark and the inputs, not `vcc` (C: 24 V make 4.3 mA, the usual limit is 5 mA; 0.8 uA of both inputs cost up to 4 mV, 1 K at 117 C). Unsaid: whoever guards a heater with it needs a second,
independent cut-out, for a transistor that sticks heats on.

**load-cell.** Right: 2147483 steps for 1 mV/V, 3.9 mV/V, common mode, 68 Hz, twice the noise (D, C). Two things: (a) a pinched cable is what happens to load cells, and `r_feed` burns with
0.5 W at 3.3 V, 1.4 W at 5.5 V in a 0603 of 0.1 W. The brief says so, but the program does not accept it: `miswire plug.P1 to GND for good: x.r_feed: heat of 487.8mW, the limit is 100mW` in the
block's own test, so every board with a plug for the cell fails `fab` (V). 47 ohm of 1 W bear it for good (0.23 to 0.64 W, C); the divider then has to be reckoned again. (b) The chip itself is off by up to 0.2 mV,
0.065 mV/V at 3.3 V, three times what the brief names (D table 2; V: `x.chip.offset at -200uV` breaks the block's own test).

**rail-3v3.** Finding 6. The currents are right for 5.25 V (C: 209 mA at 50 C), USB may give 5.5 V: 185 mA. 300 mA at 60 C: `S003 153 C` (V), so the program tells it. The maker's table has 50 mA into a short, typically, not 73 (D).

## 3. One use, as a user would write it

A valve of 24 V and 1 A that closes when the pump behind it gets too hot: `temperature-limit`, whose `ok` goes to `on` of `valve`. Written from `explain` alone. The idea of the blocks holds: two blocks, one wire between them, no program.

1. `run/u4`: `check` fails with **E050**, 5 V at `guard.vcc`, which the brief allows (finding 1), and behind that E032, no Schottky of 3 A and 60 V: my wish, well told.
2. `run/u6`, now 3.3 V through a 78L05 and `rail-3v3`: **C020**, the valve's own diode (finding 5), and C003, "gets 24V but needs 7V..20V": my mistake, well told.
3. `run/u9` with HT7533 and my copy of the diode's rating: `check` clean, 31 parts. The scenario passes (cool: open, 22.9 V; hot: shut; wire broken: shut), with one S003 that is right: 60.6 A of inrush into my 100 uF through a Schottky of 2 A.
   `fab --draft`: 98 vias, 0 connections missing, a sensible board, 11.49 USD at 5 pieces. The full `fab` adds P004, `ok` low only 0.22 V below what `on` asks for (0.28 V of 0.5 V).
4. **What I had to invent:** a thermistor and a coil. The registry has neither a thermistor (the package names `passive/ntc`) nor the coil and the hot spot of the tests, which lie in `test/packages`. `BenchLoad` had to play both. A user will stop here. *Author: move `bench/hot-spot`, `bench/valve`, `bench/scale` to `world/`, and a thermistor to `passive/`.*

## 4. Not proved

The red team of higher-of-two's own test did not end within 230 s (131 of 132 attacks), so I have no verdict of it; the device has no plug, so nothing goes in live or reversed there. `run/u11` also gave R007, "a million events within 10 us", for 24 V plugged in live
before a HT7533 with ceramics alone: not judged, whose fault I did not look for. That the THVD2410 cannot be bought; that F018 in `run/u2` goes away with the branch's own program; 47 K/W is what the program calculates, not a measurement; the hot resistance I multiplied by hand, for the simulated bridge takes its current limit from the same number and shuts off
when I raise it (`run/u10b`). Limits exceeded are limits read, not deaths seen. ngspice and program differ at the plug of `rail-3v3` (8.6 and 12.7 V): the program lets the ceramic lose capacitance, my net list does not; both are above 6.5 V.
