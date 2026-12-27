Shared datasheet SLVSE13J covers single/dual/quad and L/S variants; source.csv lists all six SOT-23-5 (DBV) single orderables (omitting .A/.B/G4 plating variants).
TLV7031LDBVR/TLV7041LDBVR (L pinout, reversed supplies) and TLV7031SDBVR/TLV7041SDBVR (S pinout) also allow 1.2 V min supply (Table 5.3 p. 6; Table 4-1 & Figs. 4-2/4-3 p. 3); `differs` records `operating=1.2V..6.5V` as forms.md has no pinout field.
Table 4-1 (p. 3) names supply pins V+/V-, while Figs. 4-1..4-3 and Tables 5.1/5.3/5.7 refer to them as VCC/VEE.
Absolute max low on IN+, IN-, and OUT is VEE - 0.3 V (left `-` in limits.csv because `over-supply` covers upper bounds only); inputs below VEE - 0.3 V must be current-limited to 10 mA or less.
No continuous output current max rating or power dissipation rating is given; output short-circuit duration is 10 s (one comparator per package; ISC 29 mA source / 33 mA sink typ at 5 V). Per forms.md comparator/op-amp rules, push-pull TLV7031DBVR OUT is `analog` (no `max` row), while open-drain TLV7041DBVR OUT keeps `max` = 3 mA (VOL test current, p. 8).
Common-mode input low conflicts between Table 5.3 (VEE - 0.1 V, p. 6) and Table 5.7 (VEE, p. 8); `common_low` uses 0 V from Table 5.7.
Pages 1 and 17 headline 315 nA supply current (dual/quad per-channel spec, pp. 9-10); Table 5.7 for single (p. 8) specifies 335 nA typ and 900 nA max.
Section 6.4.1 (p. 18) states input bias current is typically 1 pA, contradicting 2 pA in Table 5.7 (p. 8); Table 5.7 is used.
VIO prints +/-0.1 mV typ (25 C) and +/-8 mV max (-40 C to +125 C); +/- stripped per forms.md 1.4. VHYS is specified at TA = 25 C only.
For TLV7031, `output_high` is VS - VOH at VS = 5 V, VEE = 0 V, IO = 3 mA (0.2 V typ, 0.35 V max, p. 8). RthetaJC(bot) is N/A for DBV.
