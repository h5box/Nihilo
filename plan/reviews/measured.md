# What has to change after the comparison with measurements of others

Numbers and sources: `plan/facts/measured.md`, the section is named in brackets. Lines are those of the main line at 963f26c0; "power" means
the branch `claude/nihilo-power-physics` at 2aa3ce55, whose lines follow after a slash where they differ. Most costly first.
Nothing of this has been done: no file of the project was touched.

## 1. Simulator: the capacitor needs a floor (`nihilo-native`, `LANGUAGE.md`, `passive`)

`crates/nihilo-native/rt/analog.md:16-24` and the store that computes it, `docs/LANGUAGE.md:746`, `registry/passive/package.nhl:52-59`,
`registry/passive/capacitors.csv`. The law `farads/(1+(v/v_half)²)` goes to nothing, a real ceramic keeps some 5 %. Below `v_half` it is
right, so nothing at 3.3 or 5 V moves; above, our 1 µF for 50 V rings to 251 V in a live cable of 18 V where 56 V were measured, and
AN88's case gives 544 V against 57. Add one parameter, the share `k` that never goes (0 = as today):
`C = farads (k + (1-k)/(1+(v/v_half)²))`, `q = farads (k v + (1-k) v_half atan(v/v_half))`; one more column in the catalogue, with the pairs
in [1.1], fitted to the curves on the pages that the catalogue names already. The row `CL10B104KB8NNN` (100 nF, 50 V) is wrong
without the floor, too: 40.1 V in place of 47.6 V, up to ten points off. Test first: TI's two peaks, 32.67 V fits the resistance and
56 V has to lie between what the 0603 and the 0805 part give; today they give 232 and 38 V. It also changes how much decoupling is
left at 24 V: 0.8 µF of a 10 µF part today, 1.2 µF by its maker.

## 2. Attacks: "plugged in under voltage" says too much from 9 V on (`nihilo-lab`, power branch)

`crates/nihilo-lab/src/redteam/cable.rs:12` and `tests/redteam/truth.rs:283-287` / `docs/STATUS.md:250`. The 1 µH is right (TI: some 1.5 µH for a
metre of AWG 18; AN88 the same order), and at 5 V so is the crest, 12.8 against 12.4 V with the maker's curves. At 12 V it says 108 V for 47 V, at 24 V
818 for 101 V, and the comment that AN88 "measured the same" does not hold for our law: at AN88's own 24 V ours is nearly ten times
higher. Letter 1 comes first. Until then the finding is right in kind (a ceramic does ring to more than twice the supply), its volts are not. The test
needs AN88's 57 V at 24 V as its referee: ngspice with our own law in it agrees with us whatever the law is.

## 3. The harness: a cable is a coil in `sim`, too (`registry/world`)

`registry/world/bench-supply/package.nhl:10`, `registry/world/usb-host/package.nhl:19-22`; `docs/STATUS.md:91-93, 249-252`. A user who closes a switch or plugs in the
bench supply in a scenario sees 18.0 V where a real cable gives 32 to 56 V; only `redteam` on the power branch knows better. Give the supply a
parameter for its cable, 1 to 1.5 µH a metre, 1 m as the usual one, beside its 0.05 ohm. `power/usb-c-3v3` was laid out against such a
cable by hand (`registry/power/usb-c-3v3/package.nhl:29-32`) and its test brings one of its own: with the new parameter one of the two has to go. [1.1]

## 4. P003: ask the solver, not the chart (`nihilo-physics`)

`crates/nihilo-physics/src/judge.rs:301-324` / 378-401 (via), 264-268 / 300-317 (track), 319-345 (`demands`, power only); text in `docs/PHYSICS.md:654-662` /
688-695 and `docs/DIAGNOSTICS.md:1020-1034`. A via is judged like an endless track of its section. Measured: one hole of 0.25 mm at 8.55 A is 4 K warmer
than its track of 5 mm, 19.5 K above the room; P003 says 701 K, an error, and that starts at 2.1 A (2.4 A for 0.3 mm). `demands` asks for six
holes of 0.3 mm there. The board that we solve anyway has the via at 24 K and its tracks within 1 K of the measured ones: take the temperature from
there, and in four measured cases a via lay between 5 K below and 4 K above its track. For wide tracks the same formula is
too kind: 5.1 mm at 8.55 A gets 15.5 K warm, the formula says 6.4 K, and `demands` is content with 3.9 mm of the same copper. Before there is a layout
use the solver on one track with laminate alone around it. Tests: the four currents of Brooks and Adam. [1.2]

## 5. P003: copper is gone long before 1085 °C (`nihilo-physics`)

`crates/nihilo-physics/src/pulse.rs:14, 38`, `docs/PHYSICS.md:308-335`; power branch `judge.rs:447` "melts after". Measured 2.75 s, ours 12.4 s, on the
side that burns. When the real track went, ours was at 470 °C: from some 300 °C on the laminate under it
goes, and with it the way for the heat (our reading). Let `lasts` end at some 300 °C (1.0 s here) and say "burns off the board after".
`MELTS_C` may stay as the end of the numbers in `heat.rs`. Test: 15 mil of 17.5 µm at 6 A lasts less than 2.75 s and more than a third of it. [1.3]

## 6. Packages with a tab or a die pad: one line each (`registry`, all branches with parts)

No package states `theta-jb`, though `docs/PHYSICS.md:51-52` asks for it. Without it `0.6 theta-ja` makes an AMS1117 46 to 68 % too warm and a TO-252 on average
110 %: a design that is fine gets P001, and whoever obeys buys a larger board. [1.4] First, with the source at hand:
`registry/power/ams1117/package.nhl:25, 53`: `theta-jb 15C/W` (ds1117.pdf, page with table 1, junction to tab); its six boards then come out −14 to +3 %, on the power branch, where
the heat leaves through the tab alone, +6 to +22 %. Then, each from its own sheet, "junction
to case (bottom)" or "to tab": `ams1117:81, 114` (UMW), `lm317:21`, `l78m05:20`, `ht75xx:19, 48`, `tps26600:53`.
*parts-motion:* `transistor/mosfet` 243 Aod4184a, 279 Irlr7843, 315 Aod403, 351 Aon7544, 390 Tpn19008qm, 427 Bsc014n04ls, 468 Bsc014n06ns (0.8 K/W, stands in
PHYSICS.md already), 511 Hyg025n06, 552 Csd19532q5b, 593 Ipt015n10n5; `motor-driver/h-bridge` 76, 121, 166, 232, 406, 449; `stepper` 67, 179;
`three-phase` 65, 161, 305; `trinamic` 71, 191; `tmc2240:83`; `tmc5160:120`; `gate-driver/drv8301` 128, 277; `drv8323` 100, 253; `drv8701:81`; `half-bridge` 92, 258, 328, 373.
*parts-power:* `bq24074:61`, `tp4056:34`, `husb238:46`, `tps259474:47`. *parts-signal:* `logic/led-expander:63`. *parts-io:* `sensor/max31865:56`.
A check of the registry that asks for `theta-jb` where a land lies under the body would have found them all.

## 7. Physics, the document and its tests (`docs/PHYSICS.md`, `tests/published.rs`)

(a) New rows for "Measurements of others", 752-766 / 785-804, each with a test in `published.rs`: the 19 boards of ROHM (30 to 131 K/W; with 3 K/W inside ours are
−4 % on average, −18 to +5 %; on the power branch +3 %, −8 to +20 %), the best evidence we have for the solver, since every dimension is stated. They do not
decide about the branch's rule that a stated `theta-jb` belongs to the tab alone: the main line is 5 % off on average and 18 % too cool on a bare land, the branch 7 % and up to 20 % too warm,
the safe side; the six of the AMS1117; the tracks of Brooks and Adam (within 1 K). [1.2, 1.4]
(b) "While a load lasts", power branch: ROHM's single pulses are the referee that this new model lacks. It passes: −6 to +18 % from ten seconds on. [1.5]
(c) 269 and 276-278 say that true losses are 10 to 20 % larger. On lone narrow tracks they were some 45 % smaller, for the copper was plated to 62 µm where 35
were ordered [1.7]. Say both, and that a track is no shunt and no fuse. (d) 167-171: a rise is "trusted to a quarter". That held on ROHM's boards and the maker's six,
not for a SOT-223 on a large board (mean +17 and +55 %, too warm, not explained) [1.6].

## 8. Servo (`registry/servo/sts3215`)

`sts.h:176` / 178 on `claude/nihilo-arm`: 254 in register 85 "as it leaves the factory" is 50 by BAM's documentation; `docs/STATUS.md:425` there names it as unknown. LeRobot writes 254 itself, so an arm
under LeRobot does not change; one with firmware that leaves the register alone accelerates with a fifth of what we say (7.7 against 39 rad/s²). `loss` 52.3 % of the C018: keep it, nine real arms agree better with it than with 30 %
[1.8]. The C001 at 5 V: open. If the nine arms were the usual kit (7.4 V servos, supply of 5 V), ours is a quarter too slow under load there; nobody
should trim it before an arm of known voltage has been recorded.

## 9. Printed gear (`registry/gear/reducer`, branch `claude/nihilo-joint`)

`package.nhl`, `param efficiency number 0.9`, and `reducer.c`. A share alone cannot be right: from 3 to 14 Nm 0.9 fits, at 1 Nm the real one gives 0.5 to 0.79, at 0.6 Nm 0.14 to 0.32. Add a constant
friction at the output, some 0.3 Nm for a printed one of this size (an estimate from the paper's figure 8, to be marked as such). A robot that stands still
holds small torques all day: there ours needs too little current. [1.9]

## 10. Lamps (`registry/led/ws2812b`)

`pixel.c:27-28`: 12 mA a colour and 1 µA dark are those of revision 6. Older ones, and what is sold under the name, were measured at 17 mA (a third of 52.5 mA for white) and just under 1 mA dark: eight of them empty
1000 mAh in five days without a light. Say in the brief which revision it is, or make the revision a parameter. [2]
