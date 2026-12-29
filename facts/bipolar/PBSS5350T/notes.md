PNP device: all voltage and current magnitudes in limits.csv and values.csv are written without minus signs per forms.md rule 9; temperatures keep their signs.
Title headline says 50 V, 3 A, which refers to repetitive peak collector current `ICRM` (-3 A, tp <= 100 ms, duty <= 0.25); continuous `IC` is 2 A (`amps`) and single-pulse `ICM` (tp <= 1 ms) is 5 A (`peak-amps`).
Table 5 prints `watts` (`Ptot`) for several boards: 300 mW on FR4 single-sided standard footprint [1] (smallest board, chosen), 480 mW on 1 cm2 pad [2], 540 mW on 6 cm2 pad [3], 500 mW on 4-layer standard footprint [4], and 1.2 W pulsed [1][5].
`theta-ja` (`Rth(j-a)`) on the same [1] board is 417 K/W max (written 417C/W); Table 6 also lists 260/230/250 K/W and 104 K/W pulsed. `Rth(j-sp)` = 75 K/W typ is placed in `theta_jl`.
Table 5 `IB` max is 0.5 A; `ICBO` max is 100 nA at 25 C (50 uA at Tj=150 C); `IEBO` max is 100 nA; `RCEsat` is 90 typ / 135 max mohm at IC=-2 A, IB=-200 mA.
Table 7 first `VCEsat` row prints `delta = 0.02` (other rows print `delta <= 0.02`). Table 7 also lists `V(BR)CBO` 50 V min, `V(BR)CEO` 50 V min, `V(BR)EBO` 6 V min.
`source.csv` `ambient` `-65C..150C` is `Tamb` from Table 5 (Limiting values); v.3 datasheet omits packing/reel codes (`packing` = `-`), and Table 3 prints `PBSS5350T` without `,215`.
`case.csv` `pitch` is `0.95 mm` per forms.md rule for SOT-23, though Fig 10 prints only `1.9 mm` between pins 1 and 2; `land_pitch` uses printed `1.9 mm`.
In Fig 11 (`sot023_fr`), copper solder lands are `0.6 x 0.7 mm` (`0.5 x 0.6 mm` is solder paste opening, `2.9`/`3.3` x `1.7`/`3` are occupied area).
