# Friction log (device 03: bakery proofing box controller)

Each item below is something in Nihilo that cost time, rejected valid input, emitted a misleading diagnostic, or was missing while designing the proofing box controller.

1. **`expect temperature PART` rejected in device scenarios (`03-1`, confirmed right, `stm32-comms` 10th merge)**
   - `docs/LANGUAGE.md:695-696` describes `safety` lines (`volts`, `current`, `frequency`, `temperature`) as "what is measured is what `expect` measures", and `tells temperature` (`nh_tell(p, NH_TEMPERATURE, celsius)`) is supported on harness parts.
   - Writing `expect temperature box ..50C` in a device scenario fails with `error[E040]: there is no part 'temperature'` because `crates/nihilo-lang/src/scenario.rs` does not parse `temperature`, falling through to the display/terminal part branch (unlike `crates/nihilo-lang/src/machine.rs:1272`).
   - Repro: `nihilo -C plan/guests/repro/03-1 check`
   - Workaround used in device 03: added a harness-only analog monitor pin `TEMP_OUT` (0.1 V / C) on `ProofingBox` to assert exact air temperatures with `expect volts BOX_TEMP`, alongside `safety { temperature box ..50C }`.

2. **Bogus `S006` warning on `Lm393` open-collector outputs (`03-2`, confirmed right, `parts-signal`)**
   - `registry/analog/comparator/package.nhl:26,60` declares `vih 2V; vil 0.8V` on `Lm393` / `Lm339` `cell out`, even though `OUTA`/`OUTB` are pure NPN open-collector outputs with no input buffer (onsemi LM393/D Rev. 25, p. 1; compare `Lmv331` on line 101 which omits `vih`/`vil`).
   - Any level-shifting pull-up to a 3.3 V rail that ramps or dips through 0.8..2.0 V while `VCC` is powered emits `warning[S006]: ... left the guaranteed level ... without switching`.
   - Repro: `nihilo -C plan/guests/repro/03-2 sim`

3. **`Lm317` (and `Ams1117Adj`) adjustable output span causes false `C004` on any 3.3 V / 5 V load (`03-3`)**
   - `registry/power/lm317/package.nhl:17` declares `pin 2 VOUT power-out operating 1.2V..37V` (and `registry/power/ams1117/package.nhl:105` declares `1.2125V..13.7V`).
   - When `Lm317` is configured by its feedback divider (`270 ohm` / `820 ohm` -> 5.09 V from 12 V, per Unisonic QW-R101-026.G p. 3) to feed `Rail3v3` (`Ap2112k33`, abs max 6.5 V) on `net V5 5V`, `nihilo check` refuses the valid circuit with `error[C004]: rail.ldo.VIN may get 37V from reg.VOUT and does not survive that`.
   - Repro: `nihilo -C plan/guests/repro/03-3 check`
   - Workaround used in device 03: switched from adjustable `Lm317` to fixed `L78m05` with series dropping resistors (`2 x 100 ohm` 1206).

4. **`nihilo fab --draft` silent > 9 min in `test plan: contacts and good boards` (already addressed in 8th/9th/10th merges per `answers.md`)**
   - On `5aad5d6b` with `Lmr16030`, placement and routing finished in 53 s, then `test plan` ran silently past 10 min. Noted in `answers.md` (05:06 and 05:34 UTC): 8th merge skips the slow test plan in `fab --draft`, 9th averages pulse-skipping converters, 10th excludes untouched harness parts. Re-testing `fab --draft` with our `L78m05` board now and again once the 8th/9th merges land on the main line.

5. **`nihilo redteam --list` and `redteam first` run every scenario (including 95 s thermal regulation) before listing or starting attacks (same root cause as `02-3`, `power-physics` 10th merge)**
   - Even `nihilo redteam --list` and `nihilo redteam first` spend ~3.5 min running `what takes power` across all 13 scenarios (including 95 s `regulate`) before printing the list or running the 6 quick attacks. Also schedules `95s later` bus/serial attacks from the longest scenario duration.
   - Workaround until 10th merge: run individual attacks by name (`nihilo redteam 'KIND NAME'`) when iterating on one failure.

6. **Switched power nets without nominal voltage emit `warning[C005]`, whereas declaring nominal `24V` on switched nets makes `test_plan` / `redteam miswire` treat them as independent supply rails**
   - Removing `24V` from `net V24_SAFE` prevents downstream tools from treating `V24_SAFE` (downstream of Channel 2 cutoff) as an independent 24 V source, but triggers `warning[C005]: u_ctrl.VIN is powered by V24_SAFE, whose voltage is unknown`. Conversely, annotating intermediate RC nodes (`V24_R1 21V`, `V24_LOGIC 18V`) spawns extra auto-inserted test points (`I005`) and 12 extra `redteam miswire` attacks targeting intermediate drop-resistor nodes.
   - Evaluating cleanly during `fab --draft` and `redteam miswire` before deciding whether this warrants a standalone repro.
