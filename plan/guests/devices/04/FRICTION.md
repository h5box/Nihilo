# Nihilo Friction Log (Guest 04 — SoleSense)

Everything in Nihilo that cost time, was wrong, misleading, or missing while designing SoleSense from the wish to factory files, each with the shortest command that shows it.

## 1. Confirmed Bugs & Findings (also tracked in `plan/guests/results/04.md`)

### `04-1` (Weight A — open on `8fb8ad17`, assigned to `parts-signal` for 10th merge)
- **What happens:** `Ads1256` connected via its hardware `spi` port silently accepts `RDATA` followed back-to-back by 3 read bytes at 1 MHz (~0.5 us gap) and returns exact conversion data without checking the mandatory `t6` delay (`50 * t_CLKIN` = 6.51 us at 7.68 MHz) or SCLK clock period, letting broken firmware pass `sim`. Bit-banged `clock()` in `ads1256.c` checks `t6`, whereas `spi()` does not (TI SBAS288K Table 1 p. 6, Fig. 30 p. 34).
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/repro/04-1 sim check_spi
  ```
- **Workaround in SoleSense:** Drove `Ads1256` via dedicated GPIO pins (`adc_cs`, `adc_sclk`, `adc_din`, `adc_dout`, `adc_drdy`) in SPI Mode 1 so every `t6`, `t10`, `t11`, and SCLK half-period is explicitly enforced by both firmware and `clock()` in the ADS1256 model.

### `04-2` (Weight B — seen on `5aad5d6b`, cured on `8fb8ad17`)
- **What happens:** Connecting an analog input to `Stm32g431cb` `PA4` or `PA5` (which carry unused `dac1-on` / `dac2-on` functions) triggered `S023` (1e6 events in 5.43 us at 0 V). Cured in `8fb8ad17` (`boot` passes cleanly), though simulation speed on that repro remains modest (~0.015x real time).
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/repro/04-2 sim boot
  ```

### `04-3` (Weight C — seen on `5aad5d6b`, cured on `8fb8ad17`)
- **What happens:** `nihilo parts "regulator volts>=35V"` returned zero matches because 56 registry regulators lacked a `volts` attribute. Cured in `8fb8ad17` (now returns 27 matching regulators >= 35 V).
- **Shortest command:**
  ```sh
  nihilo parts "regulator volts>=35V"
  ```

### `04-4` (Weight B — seen on `5aad5d6b`, cured on `8fb8ad17` / `58c09b9ba`)
- **What happens:** `Tps26600.OVP` raised false `warning[S006]` ("output in doubt") on a clean monotonic 24 V -> 40 V ramp (and on `registry/power/tps26600/test` `too-much`). Cured in `58c09b9ba`.
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/repro/04-4 sim ramp_100us
  ```

## 2. Workflow, Costing & Usability Friction

### `F-1`: Light-load pulse-skipping buck (`Lmr16030`) makes `sim --exact` and full `fab` slow
- **What happened:** At SoleSense's ~100 mA light load on `V5`, `Lmr16030` runs in pulse-skipping mode, so a 45–65 ms `sim --exact` run takes ~2.5–3 min and a full `fab` run (all scenarios + production test plan) estimates ~47+ min (`fab --draft` skips the production test plan in ~2.4 min). Known upstream and targeted by the 9th merge (`163900064`: averages pulse-skipping converters).
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/devices/04 sim --exact weigh_and_cop
  ```

### `F-2`: Auto-decoupling (`I001`) and `Cap(22uF, 25V)` silently pull extended-library feeders (`$0.31/board` at qty 10)
- **What happened:**
  1. `Stm32g431cb.VDDA` and `Tmp112.VDD` request `10nF` decoupling via `I001`, which resolves to an extended-library capacitor (`basic=0`) in `passive/capacitors.csv`, adding `$0.31/board` at qty 10 unless overridden with an explicit basic `100nF 50V` capacitor within 5 mm.
  2. `Cap(22uF, 25V)` selects extended `active` part `C602037` (`basic=0`) over basic `not-recommended` part `C45783`, adding another extended feeder fee without any hint in `check` or `fab --draft` that `2x Cap(10uF, 25V)` (`basic=1`) avoids the fee.
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/devices/04 fab --draft
  ```
  (Cost optimization required reading `build/draft/bom.csv` and `registry/passive/capacitors.csv` to spot why `10nF` and `22uF` were billed as extended feeders.)

### `F-3`: `note[Q003]` emitted on CAN-only boards without a UART terminal
- **What happened:** `nihilo fab --draft` reports `note[Q003]` noting there is no UART terminal in the test harness, even though the device communicates exclusively over CAN (`world/can-node`) and has no UART pins or transceiver.
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/devices/04 fab --draft
  ```

### `F-4`: `redteam` `judge` selection (`note[R012]`) and `passing` harness stimuli are easy to hit on first custom harness
- **What happened:**
  1. When scenario #1 injects a permanent fault (breaking a wire mid-scenario) or sets `leg.volts` explicitly, `redteam` uses scenario #1 as the default judge unless another steady-state scenario carries `judge`, causing `note[R012]` to skip post-attack output checking across all attacks. Even with `judge` on `steady_weigh_and_cop`, `reversed_polarity` still prints `note[R012]` because `redteam` selects it as a secondary high-power scenario (`efuse takes 500mW`) and tries running it without its supply stimuli.
  2. Fault-injection stimuli on custom harness parts (`plugged`, `intact_*`, `short_exc`, `surge`) are swept permanently by `redteam stimulus` unless explicitly marked `passing` in `package.nhl`, producing false failures on intentionally broken wires.
- **Shortest command:**
  ```sh
  nihilo -C plan/guests/devices/04 redteam first
  ```

### `F-5`: No off-the-shelf miniature 20 kg button load cell in registry
- **What happened:** The registry had no button load cell (`Dymh103` or equivalent 350 ohm 20 kg 4-wire load cell), so a custom `packages/sensor/dymh103/` package with C behavior model (`dymh103.c`: sensitivity error, zero balance, non-linearity, creep, bridge resistance tempco, thermal zero/span drift, 150% safe overload and 10 V excitation checks) was authored from the DAYSENSOR DYMH-103 datasheet.
- **Shortest command:**
  ```sh
  nihilo parts "load cell"
  ```
