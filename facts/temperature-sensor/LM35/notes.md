Target order numbers are both `LM35D` grade (`0..100C` per Section 6.3, p4): `LM35DZ/NOPB` in `TO-92` (`LP`) and `LM35DMX/NOPB` in `SOIC-8` (`D`). Addendum (p22-23, dated 3-Dec-2026) omits `.B` duplicates and non-target `TO (NDV)` / `TO-220 (NEB)` packages; `LM35DMX` (non-RoHS) is NRND.
Addendum inconsistency: tape/ammo TO-92 variants `LM35CAZ/LFT4`, `LM35CZ/LFT1`, `LM35DZ/LFT1`, `LM35DZ/LFT4` list Op temp `-55 to 150`, contradicting Section 6.3 (`LM35C`/`LM35CA`: `-40..110C`, `LM35D`: `0..100C`).
`packing` is `-` for `1800 | BULK` (`LM35*Z/NOPB`) and `2000 | AMMO` (`LM35DZ/LFT4`) because `forms.md` has no `bulk` or `ammo` packing keywords.
`amps` uses `1mA` from Section 6.7/6.8 Load Regulation test condition (`0 <= IL <= 1 mA`, p8); Section 6.1 abs max `Output current` is `10mA` (p4). Output is a class A stage sinking max 1 uA (p13).
`error_room` and `error` list guaranteed max limits (`+-1.5C` at 25C, `+-2C` at TMIN/TMAX, p8); typ errors are `+-0.6C` and `+-0.9C`. `Nonlinearity` is `+-0.2C` typ / `+-0.5C` max (p8).
`ground_shift` is `yes`: basic circuit (no pull-down) covers `2..150C` (p1/p15); full-range requires `R1 = -VS / 50uA` to `-VS`. `table` is `-` (no V-vs-T table; p1 lists `-55C=-550mV`, `25C=250mV`, `150C=1500mV`).
`supply_current` uses `VS=5V` (first row: 56 uA typ at 25C, 138 uA max over temp, p8); `VS=30V` gives 56.2 uA typ / 141 uA max (p8).
`output_ohms` uses `0.5 ohm` typ from Section 7.1 (p13); p1 Features claims `0.1 ohm` for 1-mA load. `startup_time` (Fig 11, p12) and `time_constant` (Fig 2, p11) are curves only (`-`).
`TO-92` (`LP0003A`, p31-32, rev `4215214/C 04/2025`): `LM35DZ/NOPB` bulk uses straight leads (`1.27+-0.13` mm pitch, lead thickness `0.35..0.43` mm, hole `3X 0.85 mm`, seating plane `(1.5) mm` below body). Formed-lead options (`LFT1`/`LFT4`) use `2.4..2.9` mm pitch and `3X 0.9 mm` holes (`1.4` mm pads, `2.6` mm pitch).
`SOIC-8` (`D0008A`, p28-29): controlling dimensions are inches; mm values in brackets entered.
