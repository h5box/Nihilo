# TPD4E05U06
- Genuine TI datasheet `SLVSBO7O` (Dec 2012, rev Aug 2024) covers `TPD1E05U06`, `TPD4E05U06`, `TPD6E05U06`; p. 37 addendum (19-Nov-2026) lists only `TPD4E05U06DQAR` in `USON (DQA) | 10` (`.B`/`G4` omitted; 1-ch and 6-ch devices are different parts/packages).
- Operating `VIO = 0..5.5 V`, `TA = -40..125 C`, `Tstg = -65..155 C` (no `Tj` printed, p. 6). EFT IEC 61000-4-4 (`5/50 ns`): 80 A max (p. 6).
- ESD (p. 6): IEC 61000-4-2 `±12 kV` contact, `±15 kV` air-gap; JEDEC (`DQA`) HBM `±4000 V`, CDM `±1500 V`.
- Thermal (`DQA`, p. 7): `RθJA` 327, `RθJC(top)` 189.5, `RθJB` 257.7, `ψJT` 60.9, `ψJB` 257 C/W.
- `VClamp` (p. 7, TLP 100 ns width / 200 ps rise): `I/O to GND` 10 V (1 A), 14 V (5 A) typ; `GND to I/O` 3 V (1 A), 7 V (5 A) typ.
- `ILEAK` (0.01 typ, 10 max nA) is measured at `VIO = 2.5 V` (not `VRWM = 5.5 V`, p. 7). Extra capacitances (`f=1 MHz`, `VBIAS=2.5 V`, pp. 7–8): `ΔCIO-TO-GND` 0.05 typ / 0.07 max pF; `CCROSS` 0.01 typ / 0.06 max pF.
- Two drawings exist for `DQA`: `DQA0010A` (pp. 28–29, 12/2015, separate wider GND pads 3 & 8 = 0.35..0.45 mm outline / 0.4 mm land) is used in `case.csv` and `lands.csv`; `DQA0010B` (pp. 31–32, 12/2023) bridges pads 3 and 8 via a 0.3 mm center bar.
- Standoff on `DQA0010A`: 0.00..0.05 mm (p. 28).
