Official latest datasheet from onsemi (`BC817-16LT1/D`, `September, 2026 - Rev. 19`, 14 pages); Revision History p. 11 dates Rev 19 `9/2/2026`, and Case 318 Issue AV p. 12 is dated `01 DEC 2026`.
Also inspected RS Online mirror (`Rev. 16`, Sep 2018, Case 318-08 Issue AS): Rev 19 adds `-NC` OPNs (24 total in `source.csv`), adds p. 2 Switching Characteristics, and changes footprint pad size from `0.90 x 0.80 mm` (Rev 16) to `0.95 x 0.56 mm` (Rev 19).
`source.csv` lists both target numbers first plus all 22 other full SOT-23 ordering numbers on p. 10 (including `BC817-16L*`, `NSV`/`S` automotive prefixes, `-NC`, and `LT3G` 10k reels; `ambient` is `-` because only `TJ, Tstg` is printed).
`watts` (`225 mW`) and `theta-ja` (`556 C/W`) use FR-5 board (`1.0 x 0.75 x 0.062 in.`, Note 1, first printed and most conservative); Alumina substrate (`0.4 x 0.3 x 0.024 in.`, Note 2) is smaller in area but gives `300 mW` / `417 C/W`.
`pitch` is `0.95 mm` (from footprint `0.95 PITCH`, matching `forms.md` SOT-23 rule); package table `e` (`1.78/1.90/2.04 mm`) is pin 1-to-2 spacing.
`lead_length` uses `L` (`0.30/0.43/0.55 mm`, foot length); `L1` (`0.35/0.54/0.69 mm`) is full horizontal lead projection from body.
`collector_base` (`50 V`, `VCBO`) is placed in `typical` from the single-column Maximum Ratings table on p. 1.
`land_centres` and `land_inner` are `-` (only `land_outer=2.90`, `land_length=0.95`, `land_width=0.56`, `land_pitch=0.95` are printed on p. 12).
`peak-amps`, `base_saturation`, `input_capacitance`, `theta_jc`, and `theta_jl` are not tabulated in the datasheet (`-`).
