# What happens when one part breaks (`nihilo faults`)

Job 9 of `plan/later.md`, worked out on 24 December 2026 for whoever builds it. *Played*: the fault was built into a copy of the source by hand and run
with a finished program. *Counted*: by a script over the netlist. *Estimate* says so. `n` is a number nobody knows yet. A *story* is a scenario of the source.

## 1. What one gets
`nihilo faults` breaks every part of the finished device once, plays it, and says what became of the few things that have to hold in spite of it. Here
`examples/arm-driver`, supply and guard of a robot arm with an emergency stop (branch `nihilo-arm`, commit 8b9af5d), with this in its source:

```
safety {
    volts VSERVO -1V..16V
    temperature any ..150C
    when set estop.closed 0 { volts VSERVO ..4V within 100ms }
    told by pc;  accidents shorted, reversed, too-high
}

$ nihilo faults
448 single faults of 73 parts make 403 different circuits. 14 stories, 3 promises; the sound device keeps them.
error[H003]: `qswitch always-on` is dangerous: VSERVO 11.3V, promised is ..4V within 100ms of `set estop.closed 0`
  --> hw/main.nhl:59:5
help: put in at 1.4s of `stops`, while the arm moves. Nobody was told: pc reads "board off: emergency stop", as from a sound device
warning[H004]: nobody is told of `monitor.ALERT open`, and then `bulk short` is dangerous: qswitch 204C, promised is ..150C
n dangerous   n safe, but nobody was told   n noticed, and safe   n harmless   n that no story shows     n runs in n min, nothing left out
```

`nihilo faults "qswitch always-on"` plays one alone and shows what `sim` shows, `--list` only names them. 12 rows of `build/fab/report/faults.md`, all played:

| Fault | At the worst moment | Told | Verdict |
|---|---|---|---|
| `qswitch always-on` | the stop is pressed while the arm moves: VSERVO stays at 11.3 V | nobody; "board off: emergency stop" is not true | **dangerous** |
| `both.Y to V3V3` | the same, 12.0 V: the gate that joins stop and firmware cannot say no | nobody, the same untrue words | **dangerous** |
| `stop.P1 to stop.P2` | the same, 12.0 V: the wires of the button touch, or its contact does not open | nobody | **dangerous** |
| `gripper.SIGNAL to VSERVO`, then `both.Y to V3V3` | 12 V on the data line lift V3V3 to 9.5 V, `both` stands 6.5 V. If its output then sticks, the stop leaves 11.7 V | "board holding: servo 5 answers no more" | **dangerous** |
| `monitor.ALERT open` | nothing. The next short circuit (`bulk short`) is not switched off: 5.6 V, 3.3 W in qswitch, 204 C | nobody | safe, but nobody was told |
| `both.B to V3V3` | nothing, the stop works without the controller's word. `bulk short` as above | nobody | safe, but nobody was told |
| `high.OV to GND` | nothing. In `too-high` (24 V plugged in) 22 V reach the servos | nobody | safe, but nobody was told |
| `qpolarity always-on` | nothing. In `reversed` -5.7 V on the servos, 52 A through qswitch | nobody | safe, but nobody was told |
| `buffer.1A to GND` | no servo hears anything; the stop works | "board holding: servo 5 answers no more" | noticed, and safe |
| `mcu hangs` | its watchdog starts it again after 0.5 s; the stop works meanwhile | the arm stops, its USB port goes and comes | noticed, and safe |
| `shunt open` | the servos have no supply | "board off: short circuit" | noticed, and safe |
| `rempty open` | nothing, not in `stops` and not in `unplugged` | nobody, and nobody needs to know | harmless |

The outside review of this board (`plan/reviews/arm-driver.md`, finding 5) found by hand the same three single faults that defeat its stop: rows 1 to 3.
Two more columns: the net at the part that differs most from the sound run; the share of this mode among the failures of such parts, with its document. Below
the table: exclusions, their reasons, what each would have done; what no story shows; what was left out; the closing words of section 7. The time stands on the
terminal only. `faults.json`: `name part element mode share source same_as verdict promise seen limit unit story fault_at broken_at told {by what after} then [..]
partner excluded runs`.

## 2. The words in the source
One block in a `device` or a `machine`, at most once. That of a device is judged where the device is played alone; in a machine only that of the machine.

```
safety {
    QUANTITY NAME RANGE [within TIME]                // volts current frequency temperature; machine: angle position speed torque force rest
    temperature any RANGE                            // every part of which Nihilo knows it
    when ACT { QUANTITY NAME RANGE [within TIME] }   // one or more lines. ACT as in a scenario, without `at`
    stop [NAME] [within TIME]                        // machine: the stop declared there cuts its nets; without a name every stop
    told by PART, ..                                 // of all that speaks, shines or sounds only these count
    accidents SCENARIO, ..                           // stories in which the world outside is at fault: they count as a second fault
    exclude FAULT, .. "reason"                       // cannot happen here, and why
    second-fault after start                         // makes the warning about pairs an error
}
```

- **A line holds always**: in every story, from beginning to end, in the sound device and after any single fault. `within 50ms`: broken for 50 ms at a stretch is
  allowed; a lower limit needs that, for every net begins at 0 V. A line reads as after `expect` (so not `mat ..55C`, as in the order) without `from`, `by`, texts.
  `limits` is the budget of the design, `expect` what the sound device does in one story at its time, `safety` the little that even a broken one does.
- **`when`** is a demand. Wherever a story does this act (same part, stimulus and value, however long), the block holds from `within` after it, else at once,
  until the story ends or undoes the act. A story that never does it gets it as its last act.
- **`accidents`**: nobody expects a short circuit outside and a broken part inside at one moment. Stories not named there are ordinary use (help of H003).
- **`exclude`**: no reason is E022. The fault is played all the same, last, and the report says what hangs on the reason: "excluded, would be dangerous: 59 C".
  Which reasons are good is not ours to judge; the trade accepts what is improbable by construction, general experience, and what the application demands, in
  writing (IFA Report 2/2017e, "Functional safety of machine controls", 6.2.10). `exclude cwarm "..."` means all faults of that part.
- **The second fault** comes after the next start: who is not told by then lives with the first. Two at one moment are not assumed (same place).

```
safety {      // a heater; the arm is above                  safety {      // a machine
    temperature pad ..55C                                        angle elbow -100deg..100deg;  speed elbow -90rpm..90rpm within 20ms
    exclude rtop half "thin film, 1 %, 1/100 of its power"       when stop estop { rest within 300ms }
    second-fault after start                                     stop estop within 100ms;  told by hub/term, hub/red
}                                                            }
```

Codes: `H`, for hazard, is free on every branch; docs/DIAGNOSTICS.md needs its line and a section for each. Unknown names are E040, a part that tells nothing E021.

| Code | | Message | Help |
|---|---|---|---|
| H001 | error | nothing says what has to hold when a part breaks | write `safety { .. }`, with one line that fits this device |
| H002 | error | the sound device breaks `temperature pad ..55C`: 57 C in `warms` | first the device or the promise, then its faults |
| H003 | error | `q always-on` is dangerous: pad 80 C, promised is ..55C | story, moment, who was told; a second way to switch off, `accidents`, or `exclude` |
| H004 | warning; H011, an error, with `second-fault after start` | nobody is told of `rdown open`, and then `rgate open` is dangerous: pad 78 C | let the device try this part at each start and say so |
| H005 | error | there is no fault `q shut` | did you mean `q always-on`? All faults of this part |
| H006 | note | `exclude rtop half` is not needed: harmless | take it out |
| H007 | error | nobody knows the temperature of `pad` | `tells temperature` in its package, `theta-ja` for a real part |
| H008 | warning | not decided: `q always-on`: pad 54 C and rising after 600 s | `--patience 1h`, or a story that begins warmer |
| H009 | note | no story shows what these faults do: `tservo open`, .. | write a scenario that needs the part |
| H010 | warning | left out: rounds 3 and 4, 2015 runs: the next start, second faults, what is excluded | without `--rounds`; about 13 minutes |
| H012 | error | `when press sw { .. }` proves nothing: in no story was it broken before the act | promise what the act changes |
| H013 | note | this device heats or moves something and has no `safety` | in `check`: class motor or servo, a joint with a drive, `tells temperature` |

## 3. The list of faults
The report and `exclude` use the same words: a path and a mode, or two ends with `to`; the element only where a part has several, `pair.m2 open`. Netlist and
footprints make the list, no layout: shorts between tracks of different parts are not in it, and STATUS says so. Joined is 50 mohm, as in `plan/faults.rs`.

| Of what | Faults | Into the running circuit |
|---|---|---|
| resistor | `open` `short` `half` `double` | `param ohms`: 1000 times its value, at least 1 Gohm; 50 mohm; the last two are our choice for what others call drift |
| capacitor, inductor, diode, LED | `open` `short` | `farads` 1e-15; a switch in series; `is` 1e-30 and `bv` 0. Short: pins joined |
| MOSFET, bipolar | `open` `always-on` `through` `q.G open` | `kp` 1e-9, `body_is` 1e-30; `vto` -20 V; gate, drain and source joined, which is what an avalanche leaves (onsemi AND90158); an open gate: below |
| regulator | `off` `through` `low` `high` | `volts` 0; output joined to input; 10 % off, an estimate (TI SBVA067A names all of them for one LDO) |
| button, relay, fuse | `stays-open` `stays-closed` | its `closed`, or the stimulus behind it, and later acts of the story on it do nothing; a fuse that stays closed is not among the parts that break next |
| pin of a chip, contact of a connector | `u.P open`; `u.P to u.Q`, pads side by side, of all with three pins or more; of a chip also `u.P to GND`, `u.P to V3V3` (its supply); `j unplugged` | switches, to ground `inject`; for chips the four that SBVA067A plays as well. An amplifier or a bridge inside a chip has only these |
| sensor | `silent` `keeps` `low` `high` | `off`, below; its stimulus stops; the lowest and highest value of all sound stories, or 10 % of its range if it never moved |
| controller | `hangs` `stands-still` `restarts` `slow` `fast` | below; `hold_core` for 1 ms every 50 ms; half and twice the clock (TI SPRADI6 names wrong clocks for IEC 60730-1, annex H) |
| wires to a button, a motor or whatever else hangs outside, no sources | `stop.P1 to stop.P4`: any two contacts of a connector at which one thing hangs, of more than four wires neighbours only; without a connector `estop.A1 to estop.A2` and `estop.A1 open` | a switch |
| harness part | only what its package lists | a button that welds, a thermistor that falls off; else the world does not break by itself |
| machine | `trunk.CANH open`, `trunk.CANH to trunk.CANL`, `trunk unplugged`, `elbow jammed`, `elbow free`, `drive1 dead`, `drive1 restarts` | the stimulus that `cut` uses; a switch between neighbours; act `block`; no torque from the drive; supply contacts open |

- **An open pin that listens** hangs on nothing. It is played as two circuits, `inject` behind 100 kohm on the pin's side of the switch: ground, and its supply (a
  gate has none: the highest voltage it ever had). Each goes through all of section 4, the worse one stands in the row. Leakage must not decide, that of a
  datasheet is a maximum: with it the torn-off gate of `gate-without-pull-down` is empty after 0.2 s, without it the valve is open after a minute (played).
- **What a chip does** is one new request beside `nh_hold` in `rt/core.c`, which is a reset and lets go of all pins. `off`: as without a supply, whatever comes in
  through its signals (why: `starve` in `plan/faults.rs`); for open supply and ground pins and what is `silent` or `dead`. `hangs`: the program stands, no
  interrupts; timers and the chip's own watchdog go on. `stands-still`: nothing goes on, no watchdog either, and every pin keeps its level.
- **What breaks next.** A part beyond an absolute rating now but not in the sound run (`judge::overloads`) breaks at that look in each of its own modes, each time
  from the snapshot on; the worst counts. Three links at most, 16 runs for a circuit, the part furthest beyond its rating first; printed as `a, then b`. So a
  resistor burns open, a transistor melts together, a fuse does its work. The whole chain is one fault (IFA Report, same place).
- **What a package says**, one line for an element or a stimulus. It replaces the defaults of that element; a mode that it does not name does not exist:
  ```
  fails r open 59%, half 18%, double 18%, short 5% "DSIAC, Film Resistor and Capacitor Failure Modes and Distributions"
  fails stuck at 1 "the contacts of the thermal fuse weld"     // harness part: a stimulus and its value; the fault is `pad stuck at 1`
  tells temperature                                            // its model says it: nh_tell(p, NH_TEMPERATURE, celsius)
  ```
  Shares are printed and used for nothing. Public ones: that document (film resistors, ceramic and tantalum capacitors), NSWC Crane SD-18 (thermistors: open
  63, drift 22, short 15 %), SBVA067A (one LDO). Without a document the column stays empty.

## 4. The verdicts
1. **Sound runs**: each story once. Kept are report, texts, waves of the controller's outputs and of promised nets, and snapshots at the moments. H002, H012.
2. **Moments**, at most eight for a circuit over all stories: 10 ms before the act of a `when`; where a promised quantity comes nearest to its limit; before the
   start; for each different set of levels at the controller's outputs and of contacts, from the shortest story that shows it, the middle of its longest
   stretch (pulses are a level of their own; `stands-still` comes once while they are high, once while low); amid a transfer on each bus (`redteam/moments.rs`).
   This decides: `mcu stands-still` in the heater ends at 79 C if the transistor is on just then, and in a cold mat 13 s later (played).
3. **Play**: restore, put it in, go to the end of the story, 2 s at most; then each `when` that did not come, each from a snapshot. If a promised quantity still
   moves by more than 1 % of its way to the limit in 10 s, go on until it breaks or rests, 600 simulated seconds at most (H008). An always-line is looked at in
   steps of a quarter of its `within`, or of 10 ms for a current, which is a mean (`reset_stats`, `report`); five steps in a row outside of it break it.
4. **Broken: dangerous.** One promise at one moment is enough, and this circuit needs no more runs. If nothing broke, play what breaks next (section 3).
5. **Told?** Against the sound run of the same story: (a) a line at a terminal that `redteam::proof::says` finds in none of its lines, numbers left aside; (b) a
   lamp, display or sounder that is on and was dark or still throughout; (c) an `expect` that the sound device keeps and that now fails, about something one
   perceives: text, light, sound, motion, the current of a harness part, a net with a harness part on it. (c) is the device that visibly stops, "fault
   detection by the process" in the IFA Report. `told by` narrows (a) and (b).
6. **Not told:** supply off for 2 s and on (`Feed` in `redteam/device.rs`), the same story again, the fault still in it. Told now: "noticed at the next start".
7. **Still not told:** the accidents, then 16 partners, put in after that start at the moment of round 1 (section 5): faults of parts one or two nets away, first
   those that alone were noticed and safe: what caught them may be what is broken now, as in all pairs of section 6. The row names the first dangerous one.
8. **Verdict**, the first that fits: dangerous; not decided; safe, but nobody was told (step 7 found something); noticed, and safe; harmless. If no net moved by
   more than 1 mV and 0.1 %, no text and no light changed in any story, it is "no story shows it" instead of harmless (H009).
9. **A temperature** is what a model tells, else ambient plus the mean heat of the last second times `theta-ja`; the map of `nihilo-physics` needs a layout: later.

## 5. Cost
| | Faults | Circuits | Switches | Measured, on four cores shared with others | Whole, estimate |
|---|---|---|---|---|---|
| `heater-one-switch` | 75 | 66 | 23 | 29 faults, 35 s each, in 38 s of one core | 5 minutes |
| `examples/sentinel` | 192 | 168 | 56 | 52 faults from one snapshot, 1 s each, in 0.6 s; 0.4 s for each second in which its buzzer sounds | 3 minutes |
| `examples/arm-driver` | 448 | 403 | 168 | 0.7 to 3 s for a simulated second: six servos, a bus at 1 Mbit/s, USB | 25 minutes |
| `examples/joint24` | 642 | 564 | 230 | 10 ms with every edge take 1 s (test of `firmware/foc`); with averaged pulses 1 s takes 0.05 s (`runtime`, 498d8b2) | 10 minutes; 3.5 hours with every edge |

Counted by `tools/count.py` beside this page (`--list` prints every name); `joint24` from its source text, which no finished program could read. Whole = circuits x
4 moments x seconds after the fault (35, 5, 1, 1; with edges 0.1) x what one costs (0.04, 0.1, 1.5, 0.05; 100 s) / 4 cores, plus the stories up to the moments
once for each image, plus, for one circuit in four (estimate), a start, the accidents and 16 partners. How it stays there:
- Equal circuits once, as `cases` in `plan/bad.rs` does it: one row under the first of their names in the alphabet, and every name finds it. Every run from a
  snapshot (0.5 ms to restore). Values go into the running image by `param`, the rest by switches, 16 in one image, as `redteam/cable.rs` builds them: 11 images
  for the arm, 2 to 5 s each. Places are dealt out by neighbourhood: then most pairs of faults sit in one image, and the others get one of their own.
- **Rounds**, the worst first: (1) each circuit at one moment, just before the first `when` or where a promise is nearest to its limit, for the arm 4 minutes
  (estimate); (2) the other moments; (3) starts, accidents, partners; (4) what is excluded. In each round by danger: what lies between source and promised net or part
  (`rests_on` in `check/stop.rs` of `machine` proves such a list), what drives that, the controller, sensors, contacts of these nets, the rest. Such a proof
  orders and never drops a circuit: all of them hang on one supply and one program.
- No clock decides, or the same source would give two reports: `--rounds 1` makes it short and says what is missing (H010). Results are kept (`kept.rs`) by
  circuit, story and moment, with the waves of promised quantities: an interrupted run goes on where it was, a changed promise plays nothing again.
- `joint24` with averages, then with edges what sits in the bridge or came within 20 % of a limit: 120 circuits, 15 s each (estimate).

## 6. Proof: devices whose answer is known
Twelve projects beside this page in `devices/`; each passes `check` and `sim` today. They go to `crates/nihilo-lab/tests/faults/`. Until a model can tell its
temperature the mat says it as a voltage, 10 C per volt: `volts WARMTH ..5.5V`. Every number is played, at 25 C.

| Device and promise | Rows that must come out | Why nobody will object |
|---|---|---|
| `heater-one-switch`: `temperature pad ..55C` | dangerous: `q always-on` 80 C, `pad lost at 1` (thermistor off the mat) 80 C, `rtop half` 59 C, `mcu stands-still` 79 C. Noticed, lamp in 0.25 s: thermistor open or shorted, `rtop open`. Nobody told: `rdown open`, then `rgate open` 78 C | one switch, one sensor |
| `heater-thermal-fuse`: `..75C` | noticed: `q always-on`, `pad lost at 1`: 72 C, then cold for ever. Nobody told: `pad stuck at 1`, then `q always-on` 97 C | the fuse is a second way, and nobody tries it |
| `heater-two-switches`: `..55C` | noticed: `lower`, `upper`, `pull always-on`, lamp after 1.75 s; `pad lost at 1` 48 C, 5.25 s. Nobody told: `cpump short`, then `mcu stands-still` 75 C. Dangerous all the same: `rtop half` 59 C, both switches believe one sensor | each switch is tried before each heating: IFA Report, category 3 |
| `stop-one-channel`: `when set estop.out 0 { current motor ..50mA within 100ms }` | dangerous, 1.98 A go on: contact stays closed, input or output of the controller `to V5`, `q always-on`, `mcu stands-still`, `mcu hangs` until its watchdog acts | category B and 1: one fault may cost the function |
| `stop-two-channels`: the same | none dangerous. Lamp at the press: a contact stays closed, `stop.P2 to stop.P3`, `lower always-on`. Lamp at the next start: `upper always-on`. `mcu stands-still`: 0 A | category 3: one fault does not |
| `gate-without-pull-down`: `current valve ..100mA within 1s` | dangerous: `rgate open` while the valve is open, 0.5 A after a minute; `q always-on` | nothing empties a gate that is torn off |
| `watchdog-in-the-program`: `temperature pad ..55C` | dangerous: `mcu hangs` 79 C. In `heater-one-switch`, with the watchdog of the chip, 42 C | a watchdog stands outside of what it watches |
| `thermistor-below`, `thermistor-above`: the same | thermistor open: 80 C, dangerous in **both**; shorted: off in both. Its wire to ground: below off, above 80 C; to 5 V the other way round | a broken NTC reads infinitely cold in any divider. Which way round only decides what a wire on ground reads; a look at the range helps (first device) |
| `brake-needs-power`: `volts HEIGHT 4.8V.. within 50ms` | dangerous: `plug.P1 open`, `plug.P4 open`, `q open`, `rgate open`: 90 mm fallen after 0.3 s. Harmless: `q always-on` | such brakes hold by a spring and open by current |
| `servo-bus-stuck`: `when press sw { current supply ..150mA within 300ms }` | dangerous: `out.P3 open`, `DATA` to ground or 5 V: 0.36 A go on, and the lamp says so. Noticed: `out.P2 open` | told is not safe: the order needs the wire that is broken |
| `feedback-opens`: `volts V5 ..5.5V` | dangerous: `rlower open` and `rupper short` 10.4 V, `reg.reg through` 12.0 V. Noticed: `rupper open`, `rlower short` 1.3 V | the formula in the datasheet of the LM317 |

## 7. Order of work
New files collide with nobody: `ir/src/safety.rs`, `lang/src/safety.rs`, `lab/src/faults/{list,image,play,told,report}.rs`, `nihilo/src/faults.rs`. Owners are
those of `plan/README.md`. Ask `runtime` at once for the request of section 3 and for `nh_tell`; until they are there, those rows are left out (H010).

| | Step, 1 to 2 hours | Touches, of whom | The test that proves it |
|---|---|---|---|
| 1 | the words; H001, H005, H007, H012, H013 | word lists in `lang/src/{elab,parser,machine}.rs`, `scenario.rs` lends `expect` (`machine`); `lang/device.rs` (`layers`) | the examples of section 2 parse; a source for each code |
| 2 | the list, its names, merging, `--list`; `fails`, `tells` | `lang/partdef.rs`, `ir/part.rs` (`parts-base`); pads side by side out of `plan/faults.rs` (`power-physics`) | the names that `tools/count.py --list` prints, with a reason for each that differs; `exclude` takes every one |
| 3 | into the circuit: `param`, 16 switches, open pins | `redteam/cable.rs` (`power-physics`) | switches at rest change no net by 1 mV; ten faults do what a board from `damaged()` does |
| 4 | one moment, always-lines, `when`; dangerous or not; the command | `crates/nihilo/src/main.rs` | both first heaters, `feedback-opens`, `brake-needs-power`, both stops |
| 5 | all moments, patience, told, next start; `faults.md`, `.json` | `rt/core.c`, `session.rs` (`runtime`) | watchdog, thermistors, gate, servo; both ends of `mcu stands-still` |
| 6 | accidents, partners, what breaks next, `exclude` | | `heater-two-switches`, the fuse, rows 4 to 8 of the arm as of that commit |
| 7 | rounds, `--rounds`, `kept.rs`; `fab` takes the kept result or plays round 1, H003 stops it; `mcp.rs`; STATUS, ARCHITECTURE | `crates/nihilo` | same bytes with 1 and 8 threads and after an interruption; `sentinel`, `arm-driver` and `joint24` in the times of section 5 |
| 8 | machines: `Whole` in `native/src/machine.rs` (branch `runtime`) is one design of all units, so only the last row of section 3 is new | `machine`, `runtime` | two joints on one cable: `trunk.CANH open`, `elbow jammed`, `drive1 dead`. For each `stop` the parts that J021 names, found by proof, are the ones that are dangerous here. Then `arm6` |

After step 5 it is worth showing, after step 7 it is finished for devices. Three traps: C029 stays silent for `gate-without-pull-down`, because `held()` in
`check/src/load.rs` takes the pull-up that a controller could switch on for a resistor (`parts-base`). `world/bench-supply` is ideal behind 50 mohm: into a short
it gives 240 A, a real one gives up. And every fault shifts the timing of the firmware: compare by thresholds, and with the same story only.

**What must not be claimed.** The report closes: "Each fault of this list was put into a simulation, one at a time, and judged by the promises in the source. This
is no certificate, and no standard is fulfilled by it: no performance level, no SIL, no class of software. It knows no failure rates, no common cause such as heat,
water or a bad batch, no error in the firmware except that it hangs, no fault that the list lacks and none that no story shows. It is as right as the models of its
parts." The words are those of IEC 60812, ISO 13849-1 and -2, IEC 60730-1 and IEC 61508-2, which were not read for this page, only open documents about them.
