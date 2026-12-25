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

3. **`Lm317` (and `Ams1117Adj`) adjustable output span causes false `C004` on any 3.3 V / 5 V load (`03-3`, confirmed right, guest `05-fix`)**
   - `registry/power/lm317/package.nhl:17` declares `pin 2 VOUT power-out operating 1.2V..37V` (and `registry/power/ams1117/package.nhl:105` declares `1.2125V..13.7V`).
   - When `Lm317` is configured by its feedback divider (`270 ohm` / `820 ohm` -> 5.09 V from 12 V, per Unisonic QW-R101-026.G p. 3) to feed `Rail3v3` (`Ap2112k33`, abs max 6.5 V) on `net V5 5V`, `nihilo check` refuses the valid circuit with `error[C004]: rail.ldo.VIN may get 37V from reg.VOUT and does not survive that`.
   - Repro: `nihilo -C plan/guests/repro/03-3 check`
   - Workaround used in device 03: switched to fixed 5 V linear regulator (`Ht7550` with 500 ohm surge/drop chain and dual 12 V Zener clamp).

4. **False `error[P004]` on pins declaring `vih == vil` (`Lm5069.UVLO` driven through a series resistor or MCU GPIO) (`03-4`)**
   - `registry/power/lm5069/package.nhl:19` declares `pin 3 UVLO input vih 2.5V vil 2.5V` (15 pins across 11 power ICs in `registry/` have `vih == vil`).
   - Because `w->up == w->down`, `crates/nihilo-native/rt/circuit.c:2867` evaluates `SMALL_SWING * (w->up - w->down) == 0.0`, so any microvolt reversal or hysteresis step at 2.500 V (e.g., `Lm5069`'s 21 uA `under` load in `hotswap.c:54` through a series resistor or MCU GPIO output resistance) double-flips the cell (`edges == 3`) and writes pre-rise/sub-threshold `n->level` into `n->lowest_high` (`circuit.c:7369`).
   - `nihilo view` and `nihilo fab` then refuse the valid board with `error[P004]: the high level of UVLO_IN is 10.02uV, u.UVLO asks for 2.5V at least` (or `2.497V` even with direct CH32V003 GPIO drive).
   - Repro: `nihilo -C plan/guests/repro/03-4 view`
   - Workaround used in device 03: tied `u_ctrl.UVLO` directly to `V3V3` and gated Channel 1 (`q_ctrl`) with a fail-safe `M2n7002` gate clamp driven by `u_and_ctrl(HW_OK, MCU_HEAT_EN)` (which also lets `HW_OK` cut both Channel 1 and Channel 2 in pure hardware).

5. **Phantom 300 ns output glitch in `comparator.c` `wake()` committing stale `wants` before `look()` (`03-5`)**
   - In `registry/analog/comparator/comparator.c:81-90`, `wake()` commits `c->of[i].high = c->of[i].wants` and drives `OUT` *before* calling `look()`, and `look()` schedules `next = min(now + 5us, change) = change` with no intermediate check.
   - As a result, a brief 500 ns `+5 mV` excursion followed by `-500 mV` steady (well below LM393's `1.3 us` small-signal response time, onsemi LM393/D Rev. 25 p. 3) makes `Lm393` drive `OUT` HIGH `1.1 us` later while `IN+ - IN- = -500 mV`, then pull it back LOW `300 ns` later — producing a `2.83 V` (`3.30 V` on downstream `And2`) false pulse, or false `warning[S006]` / `error[P004]` when `OUT` is capacitively loaded.
   - Repro: `nihilo -C plan/guests/repro/03-5 sim`
   - Workaround used in device 03: matched `100 nF` bypass caps (`c_vhot`, `c_vopen`) on both `u_cmp` reference dividers to match `c_cmp` transient rejection and used low-capacitance `BAT54S` (`d_iso`) so `u_cmp` inputs never see brief differential power-up excursions.

6. **`nihilo fab --draft` / `test plan` and `redteam` performance on boards with `world/adapter` and long thermal scenarios (tracked in `answers.md` as `02-3` / `02-4`)**
   - On `5aad5d6b`, `fab --draft` spent > 9 min silent in `test plan: contacts and good boards` (cured in 8th merge `44905421a` by skipping the slow test plan in draft; full `fab` test-plan speed pending 10th merge `02-4`).
   - `nihilo redteam --list` and `redteam first` run every scenario (including 95 s thermal regulation) before listing or starting attacks (pending 10th merge `02-3`).
   - Synchronous buck (`Lmr33630`) still simulated at ~0.02x real time in our 3-scenario smoke test (even before 9th merge averaging), making a 95 s thermal scenario impractical; switching to ultra-low-Iq linear `Ht7550` (`2.5 uA`) with a zero-quiescent Zener clamp on `V3V3` cut board heat from 1146 mW to ~430 mW while keeping ~1x real-time simulation speed.
