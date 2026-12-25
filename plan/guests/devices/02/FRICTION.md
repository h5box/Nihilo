# Nihilo Friction Log — Guest 02 (`coop-door`)

Everything encountered while taking the hen-house door controller from the plain-text wish in `plan/guests/02.md` through `check`, `sim`, `redteam`, and `fab` on commit `39692895` (7th merge). Each item includes the shortest command that demonstrates it.

## Weight A — Silent hardware defect / missing protection

### 02-1: Registry ambient-light sensors have no enclosure `opening`
- **What happened**: All four registry ambient-light sensors (`sensor/bh1750`, `sensor/ltr303`, `sensor/ltr329`, `sensor/veml7700`) declare a `body` but no `opening` (`window` or `light`). Adding `enclosure { ... }` generates a solid opaque lid directly over the photodiode with zero warnings from `check` or `fab --draft`.
- **Shortest command**: `nihilo -C plan/guests/repro/02-1 fab --draft`
- **Workaround initially used in `coop-door`**: Created a local package `packages/coop/light` (`Ltr303Window`) adding `opening window`; removed once `sensor/ltr303` gained `opening window` in `16390006`.
- **Status**: Confirmed by owners (`plan/guests/answers.md`, 2026-12-25 04:55 UTC) and fixed in the ninth merge (`16390006`: all four light sensors now declare `opening window`; verified on `repro/02-1`).

### 02-7: `world/heated-body` calls `nh_tell(NH_TEMPERATURE)` without declaring `tells temperature`, breaking `safety` (`H007`) and blinding `H013`/`R025`
- **What happened**: `registry/world/heated-body/body.c` line 45 calls `nh_tell(p, NH_TEMPERATURE, b->body);` (and `registry/battery/bq79616/bq79616.c` line 1066 calls `nh_tell(p, NH_TEMPERATURE, hot);`), yet neither `package.nhl` declares `tells temperature`. On `world/heated-body`, writing `safety { temperature body ..140C }` fails with `error[H007]: nobody knows the temperature of body`, and omitting `safety` produces neither `note[H013]` in `check` nor `warning[R025]` in `redteam` for a firmware-driven heater.
- **Shortest command**: `nihilo -C plan/guests/repro/02-7 check`
- **Status**: Reported in `plan/guests/results/02.md` with minimal repro `plan/guests/repro/02-7/`.

## Weight B — Hangs, severe slowdowns, or broken workflows

### 02-3: `nihilo redteam first` (and `--list`) runs all long scenarios uncached before starting attacks
- **What happened**: `nihilo redteam first` is documented as the quick initial pass (`docs/DIAGNOSTICS.md` R001: *"What is cheap, common and often deadly is made before everything else... `nihilo redteam first` makes only these"*). Instead, both `redteam first` and `redteam --list` simulate every scenario in the project uncached (`what takes power` and `bringing the device to the moments`), and `redteam first` includes attacks scheduled at the end of the longest scenario (`miswire ... 205s later`). On `coop-door` (three 205 s light-debounce scenarios), `redteam first` ran >600 s without reaching its first spark. On the 2-scenario minimal repro (1 s `boot` + 205 s `night-wait`), `redteam first` takes 36.5 s (15.4 s before attacks begin, including a 210 s `miswire ... 205s later`).
- **Shortest command**: `nihilo -C plan/guests/repro/02-3 redteam first` (also visible with `nihilo -C plan/guests/repro/02-3 redteam --list`)
- **Status**: Confirmed by owners (`plan/guests/answers.md`, 2026-12-25 04:55 UTC).

### 02-4: `nihilo fab --draft` hangs indefinitely in `test plan: contacts and good boards` whenever `harness` uses `world/adapter`
- **What happened**: `registry/world/bench-supply/package.nhl` lines 5–6 tell designers to power real devices from `Adapter` of `world/adapter` rather than `BenchSupply`. With `Adapter(12V, 2A)`, `nihilo sim` passes at 14x real time, but `nihilo fab --draft` hung (>60 s on a 4-part board / >270 s on `coop-door`) inside `test plan: contacts and good boards` at 99% CPU (and skipped test plan on 8fb8ad17/16390006 predicting 13–45 min).
- **Shortest command**: `nihilo -C plan/guests/repro/02-4 fab --draft`
- **Status**: Confirmed by owners (`plan/guests/answers.md`, 2026-12-25 05:34 UTC) and **fixed in the tenth train (`7db70a37`)**: `repro/02-4 fab --draft` now completes in **24 s** including all 63 assembly-mistake boards (`68%` found, `100%` of the 43 instrument-visible).

### 02-5: `world/adapter` omits `passing` on `stimulus mains`, so `redteam`/`fab` refuses every mains-only `Adapter` device with `R005`
- **What happened**: `registry/world/adapter/package.nhl` line 32 declares `stimulus mains 1 0..1 "adapter in the socket"` without `passing` (unlike `world/aa-cells`, `world/aaa-cells`, and `world/battery-pack`, which all mark `charge`/`turned` as `passing`). During `nihilo redteam`, `stimulus a.mains at 0` unplugs the wall adapter from mains power while demanding that `boot`'s `expect volts V12`/`V3V3` hold continuously (`error[R005]: the device has to work all the time here`), failing even when the device recovers cleanly (`recovered`) and even when a scenario exercises `set a.mains 0`.
- **Shortest command**: `nihilo -C plan/guests/repro/02-5 redteam 'stimulus a.mains at 0'`
- **Status**: Confirmed by owners (`plan/guests/answers.md`, 2026-12-25 06:36 UTC) and fixed in the ninth merge (`163900064`); verified cured with `plan/guests/repro/02-5` (`1 recovered`).

### 02-6: `Drv8876` runs 17x–70x slower (`0.2x` real time) even when braked idle (`0 A`) if any capacitor sits on `VREF`
- **What happened**: With `Drv8876` awake (`nSLEEP=1`) and braked idle (`EN=0, OUT1=OUT2=LOW, 0 A` load), adding a standard `100 nF` filter capacitor on `drv.VREF` drops simulation speed from `3.5x` real time (and `14x` asleep) to **`0.2x` real time** (`3.4 s` CPU per simulated second — 74 s for a 10 s idle scenario). Root cause: `registry/motor-driver/h-bridge/drv8876.c` lines 140–141 call `nh_tune(p, ELEM_MIRROR_AMPS, ...)` and `nh_tune(p, ELEM_TOP_VOLTS, fmax(nh_volts(p, PIN_VREF), 0))` unconditionally on every `10 us` wake (`KIND.look`) with zero change threshold (unlike `drv831x.c:284-285`: *"a source that never rests keeps the simulation from taking long steps"*), so ULP drift across the `VREF` capacitor forces 100,000 full-circuit Newton-Raphson re-solves/s even while `OUT1 == OUT2` (`h_bridge.h` line 195 never pauses `10 us` polling when braked idle or cycle-by-cycle tripped). Combined with `R025` (`safety` + `redteam mad`, which holds `nSLEEP=1` in 30/51 pin patterns across every scenario), this stretches `redteam mad` on `coop-door` to ~6–8 hours.
- **Shortest command**: `nihilo -C plan/guests/repro/02-6 sim awake-idle`
- **Status**: Still open on `7db70a37`; reported in `plan/guests/results/02.md` with minimal repro `plan/guests/repro/02-6/`.

## Weight C — Documentation mismatches and ergonomic friction

### 02-2: `nihilo explain world` does not list `world/*` packages
- **What happened**: `docs/LANGUAGE.md` line 366 promises `` `nihilo explain world` lists what else there is. `` Running it substring-searches `docs/LANGUAGE.md` for `"world"` and dumps unrelated snippets instead of listing `registry/world/*`.
- **Shortest command**: `nihilo explain world`
- **Status**: Confirmed by owners (`plan/guests/answers.md`, 2026-12-25 04:55 UTC); still open on `7db70a37`.

### Minor friction notes (cost time during design)
1. **BNF brackets in `docs/LANGUAGE.md` line 319 (`ears`)**: `ears 4.5mm [left right top bottom]` uses BNF optional brackets right below `evolve`'s literal list syntax `[4.7uF, 10uF]`, causing an `L010` error on `ears 4.2mm [left right]` before realizing the real syntax is `ears 4.2mm left right`.
   - Shortest check: `rg -n "ears 4.5mm" docs/LANGUAGE.md`
2. **Stale enclosure sentence in `docs/LIMITS.md` line 22 (formerly `docs/STATUS.md` line 213)**: `docs/LIMITS.md` still says an enclosure *"has no clear pane over a display or a lamp, no text, no feet, no hooks and no place for a magnet"*, even though `enclosure` now supports `text`, `magnet`, `door`, and `ears` (`docs/LANGUAGE.md` lines 319–331).
   - Shortest check: `sed -n '22,24p' docs/LIMITS.md`
3. **`Drv8876` simulation speed when awake**: `registry/motor-driver/h-bridge/drv8876.c` uses `KIND.look = 10 * NH_US` (100,000 callbacks/s) and calls `nh_tune()` on every tick whenever `nSLEEP=1` (without `nh_pwm` averaging). Driving 20 kHz PWM ran at ~0.005x real time; switching firmware to a 200 ms 2 kHz soft-start ramp into 100% DC steady drive improved speed ~100x (~0.4–0.6x real time during motion).
4. **Missing `esd-contact` rating on `diode/smbj` (`Smbj24ca`)**: Unlike `diode/tvs` and `diode/tvs-both` (`esd-contact 30kV`), `registry/diode/smbj/package.nhl` omits `esd-contact` from `Smbj24ca` and `Smbj14a`. Switched `coop-door` to `diode/tvs-both` (`TvsBoth33`), which is both cheaper and specifies `esd-contact 30kV`.
5. **Silent `Lm74700` light-load gate chatter slows idle simulation 10x**: Trying `power/lm74700` + `Tpn19008qm` as an ideal-diode reverse-polarity protector caused `boot` (at 5 mA idle) to drop from `3.8x` real time to `0.4x` real time (`1.7 s CPU/s`) because `lm74700/diode.c` switches its gate on/off at 100 ns (`GLANCE`) when light-load drop is below 50 mV (`lm74700/package.nhl` lines 8–11). Switched to `SS510` + `SS54` on 4 layers / 70 um copper instead.
