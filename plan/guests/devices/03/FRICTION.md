# Friction log (device 03: bakery proofing box controller)

Each item below is something in Nihilo that cost time, rejected valid input, emitted a misleading diagnostic, or was missing while designing the proofing box controller.

1. **`expect temperature PART` rejected in device scenarios (`03-1`)**
   - `docs/LANGUAGE.md:695-696` describes `safety` lines (`volts`, `current`, `frequency`, `temperature`) as "what is measured is what `expect` measures", and `tells temperature` (`nh_tell(p, NH_TEMPERATURE, celsius)`) is supported on harness parts.
   - Writing `expect temperature box ..50C` in a device scenario fails with `error[E040]: there is no part 'temperature'` because `crates/nihilo-lang/src/scenario.rs` does not parse `temperature`, falling through to the display/terminal part branch (unlike `crates/nihilo-lang/src/machine.rs:1272`).
   - Repro: `nihilo -C plan/guests/repro/03-1 check`
   - Workaround used in device 03: added a harness-only analog monitor pin `TEMP_OUT` (0.1 V / C) on `ProofingBox` to assert exact air temperatures with `expect volts BOX_TEMP`.

2. **Bogus `S006` warning on `Lm393` open-collector outputs (`03-2`)**
   - `registry/analog/comparator/package.nhl:26,60` declares `vih 2V; vil 0.8V` on `Lm393` / `Lm339` `cell out`, even though `OUTA`/`OUTB` are pure NPN open-collector outputs with no input buffer (onsemi LM393/D Rev. 25, p. 1; compare `Lmv331` on line 101 which omits `vih`/`vil`).
   - Any level-shifting pull-up to a 3.3 V rail that ramps or dips through 0.8..2.0 V while `VCC` is powered emits `warning[S006]: ... left the guaranteed level ... without switching`.
   - Repro: `nihilo -C plan/guests/repro/03-2 sim`

3. **Under investigation: `nihilo fab --draft` silent > 9 min in `test plan: contacts and good boards`**
   - Placement and routing finished in 53 s, then `test plan: contacts and good boards` ran silently past 10 min despite `fab --draft --help` describing it as "a minute or two".
   - Also observed `nihilo redteam --list` taking ~6 min (running baseline scenarios including 120 s `regulate`) and scheduling `120s later` attacks based on the longest scenario duration.
   - Investigating root cause before filing as a formal finding.
