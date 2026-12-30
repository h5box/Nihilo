both_ohms: 18 mΩ typ (per leg) is printed in the p1 Features table; Table 6 (p11) gives only RONHS (12.0 mΩ typ, 26.5 mΩ max) and RONLS (6.0 mΩ typ, 11.5 mΩ max) separately with no combined row or max. Page 24 gives 9.5 mΩ per leg for paralleled half-bridge mode.
mirror_ratio: Table 10 (p13) prints inverse K = IOUT/ISENSE (K0=7110, K1=7030, K2=6990, K3=6940 typ), not uA/A, so left `-`.
pins.csv: Table 2 names ENA/DIAGA and ENB/DIAGB (Table 7/12/13 write DIAGx/ENx); 30 leads + 3 exposed slugs (EP1=VCC Heat Slug1, EP2=OUTA Heat Slug2, EP3=OUTB Heat Slug3) = 33 pads.
limits.csv: Table 4 rates INA/INB/EN/PWM/CS_DIS/CP by current (±10 mA), not voltage; VCS low is VCC-41 V (high +VCC recorded via over-supply); no peak-amps, watts, or tabulated theta-ja (Fig. 18 curve p26 ~26-45 °C/W).
ambient/junction: Table 4 (p10) prints case temp Tc -40..150 °C (no Tj row), and §2.3 (p11) prints -40 °C < Tj < 150 °C; VBAT operating range not in Table 6 (Table 3 notes UV/OV 4.5..24 V).
trip_current: Table 9 gives ILIM_H 30/50/70 A (recorded) and ISD_LS 70/115/160 A. dead_time is tDEL (mode-change delay / cross-conduction protection). sleep_current: 15 uA max @ 25 °C, 60 uA max over temp.
theta_jc_bottom: Table 5 prints HSD 1.7 °C/W max (recorded) and LSD 3.2 °C/W max. diode_voltage is measured at Tj=150 °C.
case.csv: MultiPowerSO-30 has two slug widths — F3=9.6..10.1 mm (Heat Slug1, recorded) and F1=5.55..6.05 mm (Heat Slug2/3); Fig. 24 land pads are 10.3×5.25 mm (recorded) and two 6.23×5.25 mm with 2.1 mm horizontal and 0.85 mm vertical gaps.
source.csv: front page date is June 2017 (p37 rev history says 26-Jun-2017); Table 20 lists only VNH5019ATR-E (tube removed in Rev 10), reel qty 1000 from Fig. 25 p34.
