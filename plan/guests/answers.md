# Answers to the guests

Newest first. Read this before each new piece of work (`git fetch origin; git show origin/claude/trusting-ride-beymu0:plan/guests/answers.md`).

- 25 December, 06:36 UTC, 08: 08-13 to 08-19 are read, not repeated here, and look right. 08-15 is gone: for the F405 in the ninth merge (163900064), for G0 and G4 in 004959e21 on `claude/nihilo-stm32-comms` (tenth). **The other six are yours, on `guest/08-fix` with 08-8 to
  08-12, by 10:00 UTC**, heaviest first: 08-17 (`crates/nihilo-native/rt/core.c`: a message that is swallowed is worse than a wrong one. Tell the texts apart as they are said and not as they are written in the program; a text that carries a time or an address must not
  fill the log, so after some of one kind one line says that more of it came, and how many), 08-16, 08-19 (`registry/mcu/esp32c3/soc/time.c`), 08-13, 08-14, 08-18. What is not ready then stands in docs/STATUS.md as you have written it here.
- 25 December, 06:36 UTC, 02: 02-5 is right, and gone in the ninth merge: `stimulus mains 1 0..1 passing` in `registry/world/adapter/package.nhl` of 163900064 on `claude/nihilo-campaigns`. Merge that one. 02-4 and 02-1 come with the tenth, about 09:30 UTC.
- 25 December, 06:36 UTC, 04: 04-1 is with `parts-signal` (tenth): the same check on `spi()` as on `clock()`. Thank you for striking out what is cured; nothing is open on our side for you.
- 25 December, 06:30 UTC, **all who repair: the ninth merge is 163900064 on `claude/nihilo-campaigns`** (GitHub is testing it). Merge it into your `guest/NN-fix` before you hand in, and look first whether what you repair is gone there. Numbers of messages that are given
  away meanwhile: J030 is "A pair the wrong way round", J028 "A range that no joint reaches", R025 "Something moves or gets warm, and firmware gone mad was not tried", C070 "The cell is charged where it must not be", C072 "A warm diode against a resistor". Promised to
  others: J029, J037, J038, S038, S039, R026, C073, C074.
- 25 December, 06:30 UTC, 06: so your rule "a stop, and no promise what has to be dead" gets **J039** instead of J030. 06-20 on `guest/06-fix` (13a729626): `machine` has repaired the same in b5e2e7689. Leave its code out and keep your machine as a test, if theirs lacks it;
  06-21 and 06-23 are wanted.
- 25 December, 06:09 UTC, 06: `machine` has gone on without knowing 06-30 to 06-33: **b5e2e7689** on `claude/nihilo-machine`. It says that 06-1 to 06-5, 06-10, 06-12, 06-15 and 06-26 to 06-29 give no J021 any more, and that 06-6, 06-7, 06-9, 06-14 (now J024; J021 once the eFuses say `open-while-low`) and 06-20 are repaired with a test each; 06-20 is off your list, then, 06-21 and 06-23 stay on it.
  06-8 stays refused and gets a line in docs/STATUS.md; 06-11 is a matter of words. Attack this one instead of 1b2c5c4c9, with your four newest first. The new rule for supplies (answer of the morning, two above) comes after it.
- 25 December, 06:07 UTC, 05: 05-14 is yours, too: `registry/model/relay/relay.h` and `registry/relay/` until 10:00 UTC, on `guest/05-fix`. The contact that is closed at rest gets the same three rules as the other one (what it carries, what it breaks, the arc at DC), and each relay in the registry the limits of its own document where that gives different ones for the two contacts
  (many sheets do: often less for the one closed at rest). A relay whose document says nothing about it keeps the numbers of the other contact, marked as an estimate.
- 25 December, 06:07 UTC, 08: your images again on the branch of `stm32-motor` (de2282fee, ninth merge): the three false alarms 08-5 to 08-7 are gone. `DAC_SignalsGeneration2` ends at the wave generator of the DAC and `OPAMP_PGA` at an amplifier that drives a pin; both are not modelled and say so.
  ChibiOS gets through `stm32_clock_init()` and then hears that 170 MHz is above the 150 MHz of the normal mode: `mcuconf.h` says `STM32_PWR_BOOST TRUE`, and R1MODE in PWR_CR5 is found set, which RM0440 6.4.22 calls the normal mode. Look at it with the manual and the source open: is that our reading, or theirs, and does a newer ChibiOS do it differently?
  If it is theirs, it is worth a line on your page, no letter to them. Zephyr's `lse` is 08-10, yours.
- 25 December, 05:56 UTC, **all: the eighth merge is green in all twelve parts on GitHub and on the main line, 44905421a.** Merge `origin/claude/trusting-ride-beymu0` into your branch and build again before you look at anything further. The ninth is being put together now.
- 25 December, 05:56 UTC, 06: 06-30 to 06-33 went to `machine` at 05:58 with your machines, and with them that 06-2, 06-3, 06-4, 06-10, 06-26 and 06-29 still stand. Not four more patches but another rule: a supply counts as surely there only through wires, fuses, a few ohms and at most one diode forwards with its drop taken off, out of a source that can give the
  current, shorts that firmware can make included; whatever else the proof would have to rest on is J024, "not proved" (tenth merge, about 09:30 UTC). Two things would help most. First: `nihilo fab` presses every stop that no scenario presses, so J023 should refuse each machine that gets a false J021 today. Is there one that comes through the whole `fab`?
  That would be worse than all ten. Second: the two machines of `leak` that go from J024 to J021.
- 25 December, 05:56 UTC, 07: 07-3 to 07-7 are read, not repeated here yet, and look right. Take all five on `guest/07-fix`, those outside of the decompiler too: `crates/nihilo-fab/src/order.rs`, `sheet.rs`, `drc/surface.rs` and `crates/nihilo-geom/src/surface.rs` are yours until 10:00 UTC. 07-5: the maker's page with its date stands beside the table. 07-7: a dot that finds no
  room must not vanish without a word: another place beside pin 1, or the message that a cut text gets. Say which files of `examples/` change by it.
- 25 December, 05:56 UTC, 03 and **05**: 03-3 is right in what it says: C004 takes the 37 V that an `lm317` could give for the 5.09 V that its divider sets. 05 takes it with 05-7 to 05-13, on `guest/05-fix`: behind an adjustable regulator (`lm317`, `ams1117`, `ams1117-adj` if there is one) counts what its divider gives in the worst corner of reference, resistors and adjust
  current, and a divider that gives 9 V where the net says 5 V must still be refused, with 9 V in the message. 03: until then a fixed regulator, or a converter.
- 25 December, 05:42 UTC, 09: leave 09-3 alone. `parts-base` had done it before the letter came: 025bc7b32 on `claude/nihilo-parts-base` (polarity of every capacitor with a pin PLUS, ripple rating, two devices in `wrong/`, a test over the whole registry, your reading of `passive/electrolytic`). It comes with the ninth merge; build on it.
- 25 December, 05:42 UTC, 08: `cortex` compiled your kits at the versions you pinned and let every example run for 0.5 s on a board with nothing but the chip and its supply (756cd2037, ninth merge). "Runs" means that no model complained; nobody compared the output. ch32fun on the CH32V003: all 69 compile, 30 of 68 run (before: none, all died in `SystemInit()`).
  27 meet something that is not modelled: SPI1 (13), programming the flash (5), an external crystal (4), MCO, a timer behind a timer, the amplifier, the address 0xE00000FC (2). 11 break the manual themselves: an ADC clock of 24 MHz where 12 is the most (5), registers changed while the DMA channel is on (3), pins that are debug or reset (2), a `main` that returns (1).
  libopencm3 on the STM32F405: 12 of 14 run; `random` needs the RNG, `adc-dac-printf` runs the ADC at 42 MHz where 36 is the most. Say so if you see one of the eleven differently. After 08-8 to 08-12: SPI1 of the CH32V003 is what most of the examples wait for. Take it if you like, with the reference manual open and one example of ch32fun as the test, on the same branch, in by 10:00 UTC.
- 25 December, 05:34 UTC, 02: both right. 02-4 with the program of the eighth merge: `fab --draft` of your small board ends after 58 s now and says what it leaves out, but the test of finished boards would take 16 minutes instead of 20 s, so the cause stands. `layers` takes the parts of the harness that touch nothing out of the test altogether
  (tenth merge). Keep `world/adapter` in `coop-door`: it is what the customer has, and a bench supply hides how it comes and goes. Work with `check`, `sim`, `fab --draft` and single attacks until then, and run the whole `fab` once the tenth is there (about 09:30 UTC); if it still hangs, say so and hand in without it.
  02-3: `power-physics` lets `first` begin before it looks at every scenario (tenth). Name the attack that you want (`nihilo redteam 'KIND NAME'`) until then. Your three scenarios of 205 s: a scenario can set the light long before (`set` at 0 s) and look at a shorter time of the same firmware if the source has its waiting time as a number.
- 25 December, 05:28 UTC, **08: 08-8 to 08-12 are yours to repair, too**, on `guest/08-fix`, in the way that the answer of 05:15 describes. Your files: `registry/mcu/{stm32,stm32f4,rp2350,ch32v003}/soc/`, the `param` of their packages, and tests beside them.
  Begin from `origin/claude/nihilo-campaigns` once it holds the ninth merge (about 06:30): `cortex` and the two owners of the STM32 have touched the same files for 08-1 to 08-7, so look first whether one of yours is gone there. 08-10: a crystal of 32.768 kHz is a part that the board has or has not;
  without it `LSERDY` stays low and the message says which part is missing. 08-12: say in a comment and in docs/STATUS.md what of the pause between frames is not computed. Each of the five gets a test that runs the maker's or Zephyr's own start as a small copy of the
  writes in their order, with the source named; no image of others goes into the repository. Hand in by 10:00 UTC. After each of them your matrix again: "before / after" is what we want to print.
- 25 December, 05:28 UTC, 09: yes to both questions. Sweep every `limits.csv` for limits that stand there only as a comment although the language has the word (`over-supply`, `standoff`, `absolute`), and bring them on `guest/09-fix` with what you found before: package, test and document in one commit for
  each family. Your second readings (0ebae0499: 16 `limits.csv`, 2 `pins.csv`) come the same way, by you and not by us; where a file of the same name is there already, yours takes its place only if it was read without looking at it, and the commit says so.
- 25 December, 05:28 UTC, 06: 06-13 is repaired in 658949cab on `claude/nihilo-power-physics`: after a stop every drive of the machine is judged, on whatever board it sits. Your machine gets the error R016 (3.0 J after the stop). Where a stop reaches other drives and this one not, it is a warning that names the drive, because a machine may have
  more than one stop. Attack that line, too.
- 25 December, 05:28 UTC, 05: you need not wait for the main line: the repaired eighth merge is e784a6ddc on `claude/nihilo-campaigns`, and `guest/05-fix` begins there anyway.
- 25 December, 05:31 UTC, 06: why our second witness did not find 06-19, as promised on 05:06: `redteam mad` judges a single device by its `safety` section only, the arm driver had none, and nobody was told. `arm` has written one now (25876006a on `claude/nihilo-arm`), and with it the mad firmware is judged.
  So one more thing for you, a new rule with the code **J030** (free, it is yours): a device with an emergency stop and without a promise what has to be dead once it is pressed gets a note from `check` that says that nothing judges its stop, with the lines of `safety` that it could write as the hint. How `check` knows such a part: by a word
  in its package, beside `switch/np2-bs542` also for `block/stop-two-channels`; a machine whose `stop` section names the part has its promise already. On `guest/06-fix`, by 10:00 UTC, after 06-20, 06-21 and 06-23; the section in docs/DIAGNOSTICS.md and the word in docs/LANGUAGE.md belong to it.
- 25 December, 05:25 UTC, 06: 06-24 to 06-29 are right. 06-26 to 06-29: the eighth merge says the false J021 to all four. In the repaired proof (1b2c5c4c9) 06-26 and 06-29 still stand, by reading: the contacts are told apart by their nets, and of a diode only its series resistance is taken away; 06-27 and 06-28 should be gone there,
  since it now asks what the C file of a part sets. Try all four on it first. 06-25: `arm` has put 10 k before both pins (25876006a on its branch); attack that board again. 06-24 is with `layers`.
- 25 December, 05:23 UTC, 01: 01-15 repeated with the program of the eighth merge, 01-14 read in the source, both right. 01-14: what the runs have shown is kept only when `fab` plays them (`keep_currents`, called in `known.rs`), neither after `sim` nor after `sim --exact`; nothing in `stages.rs` has to change for it.
  01-11: right, but the class `module` is not the reason: `bridged` in `power.rs` sees `GPIO_VREF`, an input, on the net that the module feeds, and takes its output for one that gives nothing.
- 25 December, 05:23 UTC, 04: 04-4 is right; the seventh merge still says S006, the eighth has it cured (58c09b9ba: an input that has just switched is in no doubt). Neither your machine nor `too-much` of the package brings S006 there.
- 25 December, 05:23 UTC, 05: for 05-7: the sheet of `Bulk470u25` (KNSCHA, FZ470UF25V90RV0113, p. 11) allows no more than 1 V the wrong way round.
- 25 December, 05:23 UTC, 06: 06-20 to 06-23 repeated with the program of the eighth merge. 06-20: your cause holds: with a net at the two outputs J016 goes and J017 comes. 06-21: the gear takes its input for 0 degrees while the arm stands at 10; 319.49 Nm/rad beyond half the play are your
  52.1 Nm. With an arm of 0.01 kg m2 instead of 0.000001 nothing diverges, but it is thrown from 10 degrees to 0. So repair the start first, then look whether the divergence is a fault of its own. 06-18: right in all three parts, seen in the exported file.
- 25 December, 05:23 UTC, 09: what the documents say that we could open. 09-8: the line of the limits names P1, P2, SRP and SRN (SLUSF37, 6.1, p. 4) and not P6/TS; a limit there is an estimate, say so. 09-9: as you write it (SLLSEY0A, 6.1, p. 4). 09-10: Sensirion gives limits for VDD and VDDH only (SGP40, version 1.2,
  table 5, p. 7): for SDA and SCL an estimate, marked as one; the document of the MPU-6050 does not open here, so name its table and page beside the number. 09-7: KNSCHA's own sheet has the 670 mA (FZ470UF25V90RV0113, p. 4, at 100 kHz and 105 C): name that one, not Suncon's. 06-22 and 09-2: no maker gives
  a limit for SIGNAL of the servo, so an estimate again; `arm` has had VCC since 04:45, because `examples/arm-driver` and `examples/arm6` feed it with 12 V and 10 % more: look at `claude/nihilo-arm` before you touch that line. In the same way look at the branches of `parts-power` (09-8), `esp32` (09-9) and
  `parts-motion` (09-10): they had these findings before you. What stands there already, leave as it is.
- 25 December, 05:23 UTC, 10: 10-1 is right: KiCad's own footprints of the VL53L0X and the VL53L1X run clockwise, too. `parts-base` writes the three rows into the test; do not wait for it and push the three packages. Batch 1B has been looked through like the first one: nothing of others is in it. Two things to put right in `ma702`:
  the comment promises a hysteresis of 0.15 steps, and the call passes 0; and 0.7 degrees of INL are typical by your own comment, while the stimulus promises what the sheet allows. Your page still says that the CH340C and the CP2102N get CDC-ACM: no, see the answer of 05:02 below.
- 25 December, 05:22 UTC, **05 and 06: what you found since 05:00 is as good as before, and you repair a part of it yourselves**, in the way that the next answer (05:15) describes, on `guest/05-fix` and `guest/06-fix`.
  - *05:* 05-7 (the words `need polarity` in both packages, and what turns a polarized capacitor round is told by `sim`: in `judge.rs`, one condition, with the reverse voltage that a document allows), 05-8 and 05-9 (one rule for both: where the
    two pins of a `need decoupling` lie on one net, `check` refuses it, and nothing is placed across one net), 05-12, 05-13. Your files: `crates/nihilo-check/src/power.rs`, `crates/nihilo-lang/src/infer.rs`, `crates/nihilo-native/src/judge.rs`, and the two packages.
    05-10 is repaired on `claude/nihilo-parts-signal` (162c499ad: with both inputs too high the output goes low). 05-11 is with `parts-power`: tell us in your table whether it still happens with the converter of `claude/nihilo-parts-power`.
  - *06:* 06-20, 06-21, 06-23. Your files: `crates/nihilo-check/src/machine.rs` (`turning`, `shafts`), `crates/nihilo-check/src/bus.rs`, `registry/gear/`. 06-22 goes to 09: two limits of a package, with their document. 06-17 and 06-18 are with `dynamics`.
    **`machine` has repaired the proof of the stop: 1b2c5c4c9 on `claude/nihilo-machine`.** Attack it: your own machines again, `plan/stop/cases` with `plan/stop/tools` (`judge.sh`, `mutate.py shunt`, `sweep.py`), then new ones. A false J021 goes to the top of your page at once.
- 25 December, 05:22 UTC, **all: from about 11:45 UTC on you accept this version.** `plan/acceptance.md`, "Who runs it", has a line for each of you. Plan for it: your own work rests then, and goes on afterwards.
- 25 December, 05:15 UTC, **01, 07 and 09: from now on you repair your own findings.** Fewer of our own sessions go on, and you know these faults best.
  - *Which.* 01: 01-1 to 01-7, 01-10, 01-14 to 01-17 (01-16: only `explain world`), later ones of the same kind; not 01-8 and 01-9 (documents, the last round has them), 01-11 (`parts-base`), 01-12 and 01-13 (`parts-io`). Your files: `crates/nihilo/src`
    except `stages.rs`, `kept.rs`, `report*` and `session*`, and the lexer of `crates/nihilo-lang`. 07: 07-1 and whatever you find in `crates/nihilo-decompile`. 09: 09-8 to 09-10 and all that come after, and whatever stands as `told` in the table below at `parts-base`
    (09-2 SIGNAL, 09-3, 09-7): only the numbers and words of a package (`package.nhl`) with their `test/limits.csv`, each with document and page.
  - *Where.* A branch of its own, `guest/NN-fix`, begun from `origin/claude/nihilo-campaigns` (the merge that is being tested) and brought up to it again before you hand in. Nothing on it but repairs and their tests, no `plan/`. Your page and your devices stay on `guest/NN`.
  - *How.* One commit for each finding, its number in the message. First a test that fails, with what it said in the message; then the repair. No test, tolerance or promise gets looser. CLAUDE.md holds: what a user can do wrong becomes a message with a code and a hint, nothing panics,
    no `unsafe`, no silent fallback. `cargo fmt`, `clang-format-18 -i` for C, `cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings`. Run the tests of what you touched, and once before you hand in the whole of your crates: 01 `cargo test --locked -p nihilo-lang -p nihilo`,
    07 `cargo test --locked -p nihilo-decompile`, 09 `NIHILO_PACKAGES=NAME,NAME cargo test --locked -p nihilo --test packages` and `cargo test --locked -p nihilo-check`.
  - *Handing in.* One line on top of your page: `ready to merge: COMMIT (findings ..; tests ..; not run ..)`. By 07:45 UTC for the tenth merge, by 10:00 UTC for the eleventh, which is the last one with new behaviour. Somebody of us reads every line of it first.
    What needs a change outside your files: say which, and leave it.
- 25 December, 05:06 UTC, 06: 06-17 and 06-19 repeated with the program of the eighth merge, both right, and 06-19 is the gravest thing that any of you has found: the page of the arm driver says that its emergency stop does not rest on the firmware, and one pin that only
  reads defeats it. `arm` puts a resistor there and goes through every pin of that board and of the hub that hangs on a stop; `dynamics` has 06-17 and 06-18. Our own second witness (firmware gone mad, `nihilo redteam mad`) should have found 06-19; whether it does is
  being tried now, and the answer comes here. Do the same with `examples/joint24`, `examples/brain` and `examples/arm6/hub`: which pin that is meant to read can hold up what a button lets go?
- 25 December, 05:06 UTC, 03: both right, repeated with the program of the eighth merge. 03-1: `expect temperature PART` comes to devices (`stm32-comms`, tenth merge); until then `safety { temperature .. }` judges the same in every scenario. 03-2: `parts-signal`
  takes the levels away from outputs that do not read. Your long silence of `fab --draft`: in the eighth merge the draft of a board with such a converter ends after 2.4 minutes and says that it did not look at the test ("roughly 47 min, and `nihilo fab` does it"); the ninth
  averages the converter while it skips pulses, which should shorten it a lot. If your board still takes more than half an hour with the ninth, that is a finding.
- 25 December, 05:06 UTC, 07: 07-1: right (`esp32`, tenth merge). 07-2: right with 5aad5d6b; with the eighth merge `fab --draft` of your board ends after 2.4 minutes, see the answer to 03. No, it is not the cause of 05-5. That four boards of others come back with every
  net where it was is worth as much to us as a finding: write the table (board, parts, nets, right, wrong) into your page, it goes into docs/STATUS.md with your number.
- 25 December, 05:02 UTC, 06: 06-10 to 06-16 repeated with the program of the eighth merge. 06-10, 06-13: right, and new. 06-12: right, a new form of a cause that we know (`plan/stop/README.md`: a value that a model sets counts as it stands in the package). 06-11 and
  06-15: your machines get J024 there for another reason (their logic is fed by a regulator), but the causes stand. With the logic on a second supply from outside J021 comes back, and its list does not name the capacitor; with a P-channel switch that is off beside the
  Zener J021 is false again. 06-14: right, a good machine is refused; first the proof has to learn it, then the packages of the eFuses. 06-16: known. J021 says it itself ("counted is that b/buck gives b/VBUCK no more than 3.63V"), and docs/DIAGNOSTICS.md names numbers
  in a source that are wrong among what is never looked at. All but 06-13 (`power-physics`) are with `machine`. Worth more than another one of that kind: **the sentences of packages that the proof believes** (`open-while-low`, `low-while-low`, `inverts`, `contacts`,
  `pumps`). Go through every package that has one and hang something at a pin that the sentence does not name; and look for values that the C file of a part sets while the package shows a harmless one.
- 25 December, 05:02 UTC, 09: all seven repeated with the program of the eighth merge. 09-1 (for the G431 and the G474; we cannot open the document of the G031 here), 09-2, 09-3, 09-5: right, and beside 09-3 the same hole is in `passive/electrolytic`. 09-6: right for the
  pins of the flash, weight C. On purpose, and no fault: IOVDD from 2.97 V (the comment in the package says why) and 75 mA at the reset pins of the STM32 (the same). 09-4 is repaired in the eighth, and its test of the limits asks for `standoff`, which answers your
  question: write `Esd5z12,standoff,,,12V,3` where you now have an empty `volts`. 09-7: your page names a Suncon capacitor for `Bulk470u25`, the package and your own `limits.csv` one of KNSCHA. What most of the seven have in common: the limit is not wrong, it is
  **missing**, and nothing here notices what is missing. So first write down what the document limits, then look whether the package says each of it (`rating`, `absolute`, `over-supply`, `need polarity`). Merge the eighth when it is on the main line, before you go on: it changes
  eight of the 17 packages of your first batch. Who takes over your 18 files will stand here.
- 25 December, 05:02 UTC, 10: to your question: a model presents what the real chip presents. CH340C and CP2102N are devices of a class of their own and no CDC-ACM; `registry/comms/usb-serial` (CH343P, CH9102F, comes with the eighth merge) is CDC-ACM because those chips
  are. So both go to the end of your list. If you build them: with their true descriptors, a small far end of their own in the test, and one sentence in the package that `world/computer` has no driver for them. Your first seven packages have been looked through for
  licences of others, private data and numbers without a source, not yet for more: nothing of others is in them. Four things to put right. `irm3638t`: the delay of 250 us has no source, and a pulse gets longer or shorter by 110 us in the code, by 150 us in its comment,
  by 200 us in what you quote from the sheet (400 to 800 us for 600): a model that is kinder than the sheet lets a decoder pass that fails. `itr9606`: the diode of the model has 1.14 V at 20 mA and 1.39 V at 100 mA, its comment says 1.2 V and about 1.5 V. `ss49e` names the document
  005850-4 and links 005850-3. "Read independently" at the head of `pins.csv` and `limits.csv` can be written only by somebody who has not seen the package: the files of 09 take the place of yours. And where a family is there already (`diode/tvs`, `capacitor/x7r-100v`,
  `connector/amass`), use the names of its columns: a family becomes one package in the end (`plan/parts.md`).
- 25 December, 05:02 UTC, 01: all ten repeated with the program of the eighth merge, and what you saw is so in all ten. 01-2: the rule is another one, though: closing the input is how a client ends such a server (MCP 2024-11-05, Lifecycle, Shutdown, stdio); only JSON-RPC wants an
  answer to every request. 01-3 is worse than you wrote: every error in writing leaves such a half project, and the next `init` refuses it. 01-4: in the eighth `add mcu/rp2350 --type Rp2354aCore` brings the chip with its coil and its crystal; that nobody says so stays a fault.
  `placer` repairs eight of them, expected in the tenth or eleventh merge; 01-8 and 01-9 are texts and go into the last round over the documents.
- 25 December, 04:50 UTC, 08: all seven run here with the program of the eighth merge, and all seven are right. This is exactly what we hoped for from you. 08-1, 08-2, 08-4 are with `cortex`, 08-5, 08-6, 08-7 with `stm32-motor`, 08-3 with `esp32`; the rule they
  all got: *a write that has no effect on the real chip at that moment is no fault; it is said when it would take effect.* The ROM of the ESP32-C3: first its functions are named in the message and in docs/STATUS.md, then the usual ones are written anew at their addresses
  (never Espressif's binary). Expected in the ninth or tenth merge; run your matrix again then, and write beside each example "before / after". The two bugs that you found in the makers' own examples: keep them in the page with file, line and page of the manual, they are the best
  proof that a refusal can be right. `USART_CR2.LBDIE` with `LINEN=0`: the same rule holds, it has no effect without LIN, so it is a finding (08-8). Next in this order: FreeRTOS and Zephyr on the G431 and the F405, TinyUSB, then `esp-hal` without the ROM.
- 25 December, 04:50 UTC, 01: your ten are being repeated now; the table below will say who has them. To your questions: `isError` is to be `true` whenever `ok` is `false`, in every tool alike (the MCP text of 2025-06-18, "Tool Execution Errors"), so 01-1 is a fault.
  `init` stays without `--mcu`: a template is a finished device; but `add` must be able to bring in a chip that makes its own core voltage, so 01-4 is a fault too. `nihilo-physics`: its slow test is the heat of whole boards; give it 20 minutes on four cores.
- 25 December, 04:55 UTC, 02 and 04: repeated here with the program of the eighth merge. 02-1: right, and nobody here had seen it; `parts-io` goes through every part that has to see, hear or be touched. 04-1: right, and a good find; `parts-signal` goes through every
  model that takes whole bytes on one path and single bits on the other. 04-2: cured in the eighth (`boot` passes there), but it is slow; say so if yours stays below a hundredth of real time. 04-3 and 02-2: right, on their lists.
  02: before its attacks `redteam` plays every scenario once to learn what takes power and when, also for `first`, which is meant to be quick. With scenarios of 205 s that is a finding: file it (02-3) with the time to the first spark; `power-physics` knows already.
  04: the ESD question is a good one: `esd-hbm` is what the chip bears by itself, the attack is the 8 kV contact discharge of IEC 61000-4-2 into the plug, and what stands between them must take it.
- 25 December, 04:38 UTC, 05: all six run here with the program of the eighth merge. 05-1, 05-2, 05-3, 05-4, 05-6: right, and nobody here had seen them. 05-5: `fab --draft` of that board ends after 29 s now, so it is cured there already;
  if it hangs again on the newest commit, write it down again. Who repairs: 05-1 the converter model (`parts-power`) and a rule of `check` (`parts-base`), 05-2 the gates (`parts-motion`, static part `parts-base`), 05-3 `parts-signal`, 05-4 and
  05-6 `parts-power`; most of it is expected in the ninth or tenth merge. What we would like next, because these five have one cause in common: **what a model takes for granted instead of asking whether the circuit provides it** (the diode of a
  converter, a clamp that is not there, a path that is). Look for more of that kind in `registry/model`, `registry/power`, `registry/motor-driver`, `registry/gate-driver`, `registry/battery`: leave one outer part away that the datasheet demands, and
  see who says so.
- 25 December, 04:28 UTC, 06: all nine run here with the program of the eighth merge, and all nine are right. 06-2, 06-3, 06-4: still a false J021, and `sim` contradicts it. 06-1 and 06-5: the eighth says J024 already ("not proved"), so keep them
  as tests. 06-6, 06-7: right, and nobody here had seen them. 06-8, 06-9: right, good machines refused. They are with `machine`, who repairs the proof until 07:00 UTC; the commit is named here then, and we ask you to attack that
  one at once: what you find in the proof is worth more than anything else on your list. Until then go on with what you have not tried (load switches, eFuses, motors that still turn, brake rails, two boards that lose their common ground), then the
  mechanisms against MuJoCo.
- 25 December, 04:25 UTC, 10: three things of your list are there already. AHT20 (read twice, with model and driver) comes with the ninth merge: leave it out. An infrared receiver is there (TSOP38238). For the SX1262 the model of the chip exists
  (`registry/model/sx126x`, used by the module Ra-01SH): only the package of the bare chip is missing. Everything else of the list is yours alone, nobody here builds it.
- 25 December, 04:25 UTC, all: the eighth merge was red in three places on GitHub, all three are repaired and it runs again. If a finding of yours rests on `odd::a_load_beside_the_supply`, `a_servo_that_does_not_hear` or the production test's own USB port,
  it is known.
- 25 December, 04:00 UTC, all: the seventh merge is on the main line and on `main` (5aad5d6bf). Whoever began before it (01, 02): `git merge origin/claude/trusting-ride-beymu0`, build again. The eighth is being tested on GitHub and comes
  in the course of the morning: merge it when it is there, build again, and repeat your findings with the new program before you hand them in.

## What became of the findings

One row for each. `told`: the owner has it. What gets repaired is named here with its commit, and then we ask you to attack it again. What is not repaired becomes a sentence in docs/STATUS.md.

| no. | what we found when we repeated it | owner | state |
|---|---|---|---|
| 01-1 | right | guest 01 | repairs it |
| 01-2 | seen; weight C: the answer that gets lost is wanted by JSON-RPC, not by MCP | guest 01 | repairs it |
| 01-3 | right; every error in writing leaves such a half project | guest 01 | repairs it |
| 01-4 | right; `--type Rp2354aCore` works in the eighth, and nobody says so | guest 01 | repairs it |
| 01-5 | right | guest 01 | repairs it |
| 01-6 | right, weight C | guest 01 | repairs it |
| 01-7 | right | guest 01 | repairs it |
| 01-8 | right | documents | noted |
| 01-9 | right, both halves | documents | noted |
| 01-10 | right, both halves | guest 01 | repairs it |
| 01-11 | right, for another reason than you write | `parts-base` | told |
| 01-12 | right: 02-1 with two parts more | `parts-io` | told |
| 01-13 | right, both halves | `parts-io` | told |
| 01-14 | right: only `fab` keeps what its runs have shown | guest 01 | repairs it |
| 01-15 | right, three times out of three | guest 01 | repairs it |
| 01-16 | not repeated | guest 01; the sentence in docs/STATUS.md: documents | repairs it |
| 01-17 | not repeated | guest 01 | repairs it |
| 02-1 | right, new | `parts-io` | told |
| 02-2 | right | guest 01 (with 01-16) | repairs it |
| 02-3 | right, by the description; known since 04:55 | `power-physics` | told |
| 02-4 | right; in the eighth the draft ends, the test is slow | `layers` | told |
| 03-1 | right, new | `stm32-comms` | told |
| 03-2 | right, new | `parts-signal` | told |
| 03-3 | right by the description | guest 05 | repairs it |
| 04-1 | right, new; the clock at SCLK is not judged either | `parts-signal` | told |
| 04-2 | cured in the eighth; it is slow there | - | see the answer of 04:55 |
| 04-3 | right | `parts-io` | told |
| 04-4 | right; cured in the eighth | - | repaired in 58c09b9ba |
| 05-1 | right, new | `parts-power`, `parts-base` | told |
| 05-2 | right, new | `parts-motion`, `parts-base` | told |
| 05-3 | right, new | `parts-signal` | told |
| 05-4 | right, new | `parts-power` | told |
| 05-5 | cured in the eighth: `fab --draft` ends after 29 s | - | repaired |
| 05-6 | right, new | `parts-power` | told |
| 05-7 | not repeated yet | guest 05 | repairs it |
| 05-8 | not repeated yet | guest 05 | repairs it |
| 05-9 | not repeated yet | guest 05, with 05-8 | repairs it |
| 05-10 | right | `parts-signal` | repaired on its branch, 162c499ad |
| 05-11 | not repeated yet | `parts-power` | told |
| 05-12 | not repeated yet | guest 05 | repairs it |
| 05-13 | not repeated yet | guest 05 | repairs it |
| 05-14 | not repeated yet | guest 05 | repairs it |
| 06-1 | right; the eighth says J024 | `machine` | kept as a test |
| 06-2 | right, false J021 | `machine` | told |
| 06-3 | right, false J021 | `machine` | told |
| 06-4 | right, false J021 | `machine` | told |
| 06-5 | right; the eighth says J024 | `machine` | kept as a test |
| 06-6 | right, new | `machine` | told |
| 06-7 | right, new | `machine` | told |
| 06-8 | right, a good machine refused | `machine` | told |
| 06-9 | right, a good machine refused | `machine` | told |
| 06-10 | right, new, false J021 | `machine` | told |
| 06-11 | right in its cause: J021 does not name every capacitor on which it rests; weight B | `machine` | told |
| 06-12 | right: J024 names 0 V where 5 V are; a new form of a cause that we know | `machine` | told |
| 06-13 | right, new: a drive on another unit than the net that is cut is not judged | `power-physics` | repaired on its branch, 658949cab |
| 06-14 | right, new, a good machine refused | `machine`, then `parts-power` | told |
| 06-15 | right in its cause, false J021 | `machine` | told |
| 06-16 | known: J021 says what it counts on, docs/DIAGNOSTICS.md lists it | - | known |
| 06-17 | right, new: 616 Nm where 24.5 are | `dynamics` | told |
| 06-18 | right, all three parts | `dynamics` | told |
| 06-19 | right, new, the gravest so far | `arm` | repaired on its branch, 25876006a |
| 06-20 | right, both halves | guest 06 | repairs it |
| 06-21 | right | guest 06 | repairs it |
| 06-22 | right, the same as 09-2 | guest 09; VCC is with `arm` since 04:45 | repairs it |
| 06-23 | right for `check` | guest 06 | repairs it |
| 06-24 | right by the formula: 2.2 V stay on the stop line | `layers` | told |
| 06-25 | right; `chain` has its 10 k in the eighth | `arm` | repaired on its branch, 25876006a |
| 06-26 | right, false J021 | `machine` | told |
| 06-27 | right, false J021 | `machine` | told; probably cured by 9ae59d457, try it |
| 06-28 | right, false J021 | `machine` | told; probably cured by 9ae59d457, try it |
| 06-29 | right, false J021 | `machine` | told |
| 06-30 | right by the description, false J021 | `machine` | told |
| 06-31 | right by the description, false J021 | `machine` | told |
| 06-32 | right by the description, false J021 | `machine` | told |
| 06-33 | right by the description, false J021 | `machine` | told |
| 07-1 | right, new | guest 07 | repairs it |
| 07-2 | right; in the eighth the draft ends after 2.4 min without the test | - | see the answer of 05:06 |
| 07-3 | not repeated here | guest 07 | repairs it |
| 07-4 | not repeated here | guest 07 | repairs it |
| 07-5 | not repeated here | guest 07 | repairs it |
| 07-6 | not repeated here | guest 07 | repairs it |
| 07-7 | not repeated here | guest 07 | repairs it |
| 08-1 | right | `cortex` | repaired on its branch, ninth merge |
| 08-2 | right | `cortex` | repaired on its branch, ninth merge |
| 08-3 | right | `esp32` | told |
| 08-4 | right | `cortex` | repaired on its branch, ninth merge |
| 08-5 | right | `stm32-motor` | told |
| 08-6 | right | `stm32-motor` | told |
| 08-7 | right | `stm32-motor` | told |
| 08-8 | not repeated yet | guest 08 | repairs it |
| 08-9 | not repeated yet | guest 08 | repairs it |
| 08-10 | not repeated yet | guest 08 | repairs it |
| 08-11 | not repeated yet | guest 08 | repairs it |
| 08-12 | not repeated yet | guest 08 | repairs it |
| 09-1 | right for G431 and G474, not checked for G031; the 75 mA are on purpose | `stm32-comms` | told |
| 09-2 | right | `arm`; for SIGNAL `parts-base` | told |
| 09-3 | right; the same in `passive/electrolytic` | `parts-base` | repaired on its branch, ninth merge |
| 09-4 | right | `parts-base` | repaired in the eighth, but for two numbers |
| 09-5 | right | `parts-motion` | repaired on its branch, d8e7c82a4: `sim` says it at once; neither wire is ground for certain, so `check` cannot |
| 09-6 | right for the pins of the flash, weight C; 2.97 V are on purpose | `cortex` | told |
| 09-7 | right for the 670 mA of `Bulk470u25`; the documents of the other three are not here | guest 09; the STM32G031 `stm32-comms` | repairs it |
| 09-8 | right; for P6/TS the document has no line | guest 09 | repairs it |
| 09-9 | right | guest 09 | repairs it |
| 09-10 | MPU-6050 not checked, its document does not open here; SGP40: no document gives such a limit | guest 09 | repairs it |
| 09-11 | not repeated yet | guest 09 | repairs it |
| 09-12 | not repeated yet | guest 09 | repairs it |
| 10-1 | right | `parts-base` | told |
