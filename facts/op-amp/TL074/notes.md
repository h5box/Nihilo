TI's dual-die note (p. 10, Table 9-1 p. 34) says non-H/non-M parts (TL074C) may ship on old or new die; values are taken from Sections 5.8/5.9 (for TL07xC) and "All other devices" rows in Sections 5.1/5.3/5.8/5.9, not Section 5.7 (for TL07xH).
Table 5.6 (p. 12) omits RthetaJA, RthetaJB, and RthetaJC(bot) for PW (TSSOP-14) (`-`), and misprints `(TSSOP)` under FK, J, N, NS, and W package columns.
Contradictions: Features (p. 1) lists 1.5 kV HBM ESD whereas Section 5.2 (p. 10, used) gives +-2000 V and Section 7.1 (p. 29) says 2 kV; Section 8.3 caution (p. 32) warns against >36 V while Section 5.1 gives 42 V max for non-NS/PS/M parts.
Section 5.1 input abs max low is (VCC-) - 0.5 V (depends on VCC-, so `absolute` low is `-`); input differential max is VS + 0.2 V and input current limit is +-10 mA.
`common_low`/`common_high` come from Section 5.8 VCM (+-11 V min, -12 to 15 V typ at +-15 V); Section 5.3 recommends VI from (VCC-) + 4 V to (VCC+) + 0.1 V (both supply-referenced, so `operating` is `-`).
Section 5.8 AOL prints no RL (`rl=-`); `least` (15000 V/V) is from TA = Full range (25 C min is 25000 V/V) and `typical` (200000 V/V) from 25 C.
Section 5.8 VOM has three RL rows (RL = 10 kohm at 25 C; RL >= 10 kohm and RL >= 2 kohm at full range), all recorded under `swing_low`/`swing_high` subtracted from +-15 V.
`short_source`, `short_sink`, and `load_capacitance` appear only in Section 5.7 (for TL07xH), not in Sections 5.8/5.9 for TL07xC, so left `-`.
