# The first train of the week

What was finished on 25 December and stayed out of the last state of that day: it makes promises of our own examples red, or it came too late to be tested with
everything else. Of eleven things seven were merged on the evening of 25 December: the simulation's (1, 2), the arm's (5, 6), the coordinator's (8, 10) and Arm chips on
Windows (11). The other four follow on 26 December in this order. Their owner brings them to the newest merged state first (`git merge`), runs what stands in the last column
and says so in a letter.

| # | who brings it | commit | what it does | what to run, what is open |
|---|---|---|---|---|
| 3 | parts | `claude/nihilo-parts-signal` `c4c58b0c0` | `esd-bus` at the transceivers; the blocks `valve-guard` (173 attacks) and `scale` (262) with a whole `fab`; five encoders and the ADS1256 put the edges of a word of SPI where the runtime puts them | Needs 1. `nihilo-native --test models --test bench_packages --test moteus`, `joint`. Ten blocks stay drafts: li-cell is to be designed anew, stop-valve latches on purpose and four attacks say so, two-supplies and knob were never finished |
| 4 | parts | `claude/nihilo-parts-power` `100801c34` | Thermal resistances of nine regulators and three gauges by the newest sheets: several boards run hotter than they do today (TPS54202 118.6 instead of 89.2 °C/W). The TPS54560B keeps its limit when its output breaks down: 13 to 15 A went into the coil where the chip ends at 7.9 A | `sim` and `fab` of every example that uses one of them; `nihilo --test converter` and the packages `power/*`, `battery/*`, `block/*`, fast and exact; `project`, `nihilo-lang` and `nihilo-native` were not reached by its own run |
| 7 | boards | `claude/nihilo-router` `8125e0d2c` | The seven boards on which the router fails most, with a test that is run by hand: 6 of 14 runs complete, 15 connections missing, KiCad counts the same | `cargo test --release -p nihilo-fab --test hard -- --ignored`, eleven minutes; no code changes |
| 9 | parts | to be written | `nihilo init --from battery` ends `fab` with exit code 0: today 9 V and 12 V in the place of its cell break the AP2112K. Packs of two cells are sold with the same JST PH plug, so the template has to bear them, not the attack to go. The BAT pin of the TP4056 and the divider at the microcontroller see the same volts | `check`, `sim`, `redteam` and `fab` of all five templates, and a test that asks `fab` of each of them, so that this cannot come back |

What is left of those seven:

- 1, simulation: `redteam tolerance` has not swept `blocks/knob`, `blocks/two-supplies`, all of joint24, arm-driver, arm6/hub and brain. `nihilo -C DIR redteam tolerance`, alone on a machine, without a limit.
- 2, simulation: `fab` looks at two pieces of the scenario with the largest power only: a diode that another scenario overloads is still missed. `git revert 693d5e8d6` brings steps of their own length for
  units on one supply (six joints 70 → 35 s): afterwards `arm6`, `joint`, `brain`, `walker`, `chain`.
- 8, chips: `nihilo-native --test tinyusb`, `--test pico` and `--test odrive` have never run on GitHub, for what they need is not installed there: write scripts like `tools/krc-firmware.sh` for it, or
  mark them `#[ignore]` with the reason. Until then their green says nothing.

The car and the hand warmer of `examples/blind` are judged once more, for only number 1 plays what made the car pass wrongly.

**Before every hand-over that touches `registry/model`, a motor driver, an encoder or `registry/mcu/stm32`:** `cargo test -p nihilo-native --test krc --test moteus`
on a machine that has both firmwares (`tools/krc-firmware.sh`, `tools/moteus-firmware.sh`), with the seconds they took in the letter. Where they are missing the tests
pass within 0.00 s; that is how a red one stayed unseen on 25 December until GitHub ran it.
