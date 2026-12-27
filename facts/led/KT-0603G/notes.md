LCSC (`C12624`, `lcsc.com/datasheet/C12624.pdf`) serves this Hubei KENTO approval sheet titled `KT-CITAPG(0603-0.6 翠绿)` (Rev A.0, 2022-06-06); no separate document number is printed (`document` is `-`) and it does not print `KT-0603G` literally (Oneyac timed out).
Pin numbering on p2 is `1` = `A` (`+`, anode) and `2` = `K` (green corner mark, cathode), opposite to KiCad's usual `1=K` convention.
Section 4 (p3) has no `VR` max rating and leaves `ESD` blank; Section 5 says `Not designed for reverse operation` (`VR=5V` test condition, `IR` max 5 uA, vs p10 `Normal IR<10uA`), while p10 s11.6.4 forbids >5 V reverse voltage (used for `volts`).
Section 5 (p3) mislabels `VF` (2.5-3.0 V) as `Color Temperature` in English (Chinese: 正向电压).
`pulse_duty` is `10%` (`1/10` duty, `0.1 ms` pulse width, p3); peak wavelength `λp` is 520 nm typ (dominant `λd` 519-534 nm used for `wavelength`).
`forward_curve` read from p5 I-V curve (`2.38 V` at 1 mA, `2.64 V` at 5 mA, `Ta=25 C`; curve ends at 40 mA).
`case.csv` applies p2 Note 2 general tolerance (`±0.10 mm`) to part dimensions; suggested land pattern (`land_length` 0.70 mm, `land_inner` 0.70 mm) is `typical` only (width/centres/outer unprinted).
`lead_length` uses bottom pad length `0.41 mm` (p2 center view); top-view end terminal length is `0.30 mm`, body thickness `0.28 mm`.
Moisture sensitive: use within 7 days after opening (`≤30 C / ≤60% RH`), max 2 reflows (`260 C`, 10 s); do not mix bins on one product (p8-9).
Corrupted degree symbols appear in the p2 reflow diagram (`260¡€` etc.), while p3 text states `260°C, 10s` and `300°C, 3s`.
