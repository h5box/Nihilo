# TPD1E10B06
- Genuine TI datasheet `SLLSEB1G` (Feb 2012, rev Aug 2024); p. 22 addendum (11-Nov-2026) lists `DPYR` (Active, 10000) and `DPYT` (Last Time Buy, 250) in `X1SON (DPY) | 2` (`.B`/`G4` and `DYA` SOT-5X3 omitted).
- Bidirectional single-channel ESD diode (`±5.5 V` operating, p. 4); p. 3 prints pins `1` and `2` as "ESD Protected I/O. Connect other pin ground."
- `TA = -40..125 C`, `Tstg = -65..155 C` (no `Tj` printed, p. 4). ESD (p. 4): IEC 61000-4-2 `±30 kV` contact and air-gap; JEDEC HBM `±2500 V`, CDM `±1000 V`.
- Thermal (`DPY`, p. 4): `RθJA` 615.5, `RθJC(top)` 404.8, `RθJB` 493.3, `ψJT` 127.7, `ψJB` 493.3, `RθJC(bot)` 162 C/W.
- `VClamp2,1` at `IPP = 1 A` (`8/20 us`, pin 2 to 1) is 8.5 V max (vs 10 V pin 1 to 2 entered in `values.csv`); both are 14 V max at `IPP = 5 A` (p. 5).
- `ILEAK` (100 nA max) is measured at `VR = 5 V` (not `VRWM = 5.5 V`). `RDYN` (p. 5, TLP 10–20 A): 0.32 ohm typ (pin 1 to 2), 0.38 ohm typ (pin 2 to 1); p. 1 headline says 0.4 ohm typ.
- `DPY0002A` (pp. 30–31): pad centre pitch is 0.65 mm on outline vs `(0.7)` mm on land pattern example. Standoff 0.00..0.05 mm.
- Typo on p. 8 Sec 6.1 writes `TPD1E108B06` instead of `TPD1E10B06`.
