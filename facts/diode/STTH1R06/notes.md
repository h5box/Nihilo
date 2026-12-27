Page 1 footer prints `October 2009`; Revision 5 in Table 10 (p. 8) is dated `30-Sep-2009`. Genuine ST Doc ID 10203 Rev 5 fetched from RS Online mirror (`st.com` skipped).
Table 9 also lists `STTH1R06`, `STTH1R06RL` (DO-41), and `STTH1R06U` (SMB) in other cases; only `STTH1R06A` (SMA, marking `HR6`, 0.068 g) is in the list's case.
Table 2 prints `Tstg = -65..175 °C` and only max `Tj = 175 °C` (no min `Tj` and no ambient operating range, so `source.csv` `ambient` and `junction` low are `-`).
Table 2 gives `IF(AV) = 1 A` at `Tc = 125 °C` (`δ = 0.5`) for SMA and `IFSM = 20 A` for SMA/SMB (DO-41 is 25 A). No `watts` rating is printed (only conduction-loss formula on p. 2).
Table 3 has no `Rth(j-a)` for SMA (`70 °C/W` is DO-41 only, footnote typo `S = Scm2`); Fig. 15 curve (FR4, 35 µm Cu) shows ~120 °C/W at 0 cm² to ~67 °C/W at 5 cm². `Rth(j-l)` is 30 °C/W max for SMA.
Table 4 gives `VF = 1.7 V` max at `Tj = 25 °C`, `IF = 1 A`; Table 1's headline `VF (typ) = 1.0 V` is the `Tj = 150 °C` typical value.
Fig. 2 plots `Tj = 25 °C` max, `Tj = 125 °C` max, and `Tj = 125 °C` typ — no `Tj = 25 °C` typical curve, so `forward_curve` is `-`. Ultrafast PN rectifier (not Schottky), no reverse curve.
No capacitance table; Fig. 13 curve (1 MHz, 30 mV, 25 °C) reads ~20 pF at 1 V, ~9 pF at 10 V, ~4 pF at 100 V (stops at 200 V).
Table 5 has two `trr` lines at `Tj = 25 °C`; first line (`IF=0.5A, Irr=0.25A, IR=1A`: max 25 ns) taken per rule 1.6d. Second line (`IF=1A, dIF/dt=-50 A/µs, VR=30V`) is 30 ns typ / 45 ns max.
Table 6 swaps `D` and `E1` vs JEDEC/Vishay (`E1` = body length across, `D` = body width along); `A1` (`1.90–2.45 mm`, `0.075–0.094 in`) is drawn body-bottom to body-top excluding standoff `A2` (`0.05–0.20 mm`), with no board-to-top total printed, so `height` is `-` (sum would be `1.95–2.65 mm`; `2.45 mm` vs `0.094 in` ~2.39 mm). Fig. 16 gives outer `5.43`, inner `2.63`, pad `1.4 × 1.64` mm (`centres` not printed).
