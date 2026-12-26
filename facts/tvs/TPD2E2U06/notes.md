# TPD2E2U06
- Genuine TI datasheet `SLLSEG9C` (Jun 2013, rev Dec 2019); p. 13 addendum (10-Nov-2025) lists `TPD2E2U06DRLR` in `SOT-5X3 (DRL) | 5` (`.B`/`G4` and `DCK` SC70-3 omitted).
- Operating `VIO = 0..5.5 V`, `TA = -40..125 C`, `Tstg = -65..155 C` (no `Tj` printed, pp. 3–4). `PPP` (`8/20 us`, 25 C) is 85 W for `DRL` (75 W for `DCK`, p. 3).
- ESD (p. 4): IEC 61000-4-2 `±25 kV` contact (printed with typo "EC 61000-4-2"), `±30 kV` air-gap; JEDEC HBM `±4000 V`, CDM `±1500 V`.
- Thermal (`DRL`, p. 4): `RθJA` 286.8, `RθJC(top)` 130.7, `RθJB` 104.8, `ψJT` 25.6, `ψJB` 104.3 C/W.
- `VCLAMP` (p. 4, TLP 10 ns rise / 100 ns width): `IO to GND` 9.7 V (1 A), 12.4 V (5 A) typ; `GND to IO` 1.9 V (1 A), 4 V (5 A) typ.
- `RDYN` (`DRL`, TLP 20–30 A, p. 4): 0.5 ohm typ (`IO to GND`), 0.25 ohm typ (`GND to IO`). `ILEAK` (1 typ, 10 max nA) is measured at `VIO = 2.5 V` (not `VRWM = 5.5 V`, p. 5).
- Extra capacitances (pp. 4–5, `f=1 MHz`, `VBIAS=2.5 V`, 25 C): `CCROSS` 0.02 typ / 0.03 max pF; `ΔCIO-TO-GND` 0.03 typ / 0.1 max pF.
- `DRL0005A` (pp. 17–18): standoff 0.00..0.05 mm, lead thickness 0.08..0.18 mm; `land_outer`/`land_inner` not drawn (p. 18).
