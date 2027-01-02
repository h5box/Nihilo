Rev F (Jan 2026) deleted the Dissipation Ratings table and ESD/Output Characteristics sections, so thermal, dissipation, junction temperature, ESD, short-circuit current, and output resistance items are `-`.
limits.csv: `1OUT`/`2OUT` have no voltage rating in Table 4.1 (footnote 4 allows shorting to either supply); total current limits are 45 mA into `VDD` and out of `GND`.
limits.csv: `operating` for input pins takes the first `VIC` line (`VDD=5V`: `-0.2V..3.5V`; `VDD=10V` is `-0.2V..8.5V`). Table 4.2 still lists `-0.2V` while Table 4.3 `VICR` was revised to `-0.1V` in Rev F.
values.csv: Table 4.3 (`VDD=5V`) is first printed over Table 4.4 (`VDD=10V`). For `AVD`, `VOH`, and `IDD`, Table 4.3 gives single temperatures (`25C`, `0C`, `70C`) with no full-range row, so rule 6d selects `25C`; at `0C`/`70C` limits are `AVD` min `4V/mV`, `VOH` min `3V` (`swing_high` `2V`), and `IDD` max `3.6mA` at `0C` (`2.6mA` at `70C`).
values.csv: `slew` takes the first printed line (`VIPP=100mV`: `0.5V/us`; second line `VIPP=1V` is `21V/us`). `swing_low` (`VOL`) is tested at `IOL=0` with no `RL` printed.
source.csv: `TLC272CDR1G4` (omitted per `G4` rule) lists Op Temp `-40 to 85C` on p.21 despite C-suffix (`272C` marking).
Section 4.8 Typical Characteristics (pp.10-12) prints `VS = ±20V` in its header, exceeding the 18 V absolute maximum `VDD` rating (apparent misprint in Rev F).
