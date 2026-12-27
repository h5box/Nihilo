Omitted from source.csv: TI .A/.B plating variants (TS5A3157DBVR.A/.B, TS5A3157DCKR.A/.B) and TS5A3157YZPR(.B) (DSBGA); addendum (p21) is dated 20-Oct-2026.
(YZP Only) rows on p4 (V+ abs max 6.5 V), p6 (rON, ron(flat)), p8 (section 5.7 switching), and p9 (crosstalk/feedthrough/THD) are skipped for DBV and DCK.
Pin 3 is NC = Normally Closed switch port (analog, not no-connect); DBV and DCK share the same 6-pin pinout (p3).
Abs max NO/NC/COM is -0.5 V to V+ + 0.5 V, Note (5) caps at 5.5 V max, so both absolute (5.5V) and over-supply (0.5V, counts_from=V+) are entered.
ESD (p4): HBM ±2000 V (used), CDM ±1000 V. No watts, junction, or junction_most ratings (Tstg -65 to 150 C, p4). RθJC(bot) is n/a; RθJC(top) is 182.8/224.6 C/W (DBV/DCK, p5).
on_ohms uses 25 C typ and Full max (2.3 V: 45 at 25 C vs 50 Full; 4.5 V: 12 vs 15 ohm); p1 headline states 10 ohm. ron(flat) at 4.5 V: 4 typ / 6 Full max.
on_time/off_time at 5 V ± 0.5 V (p7) use Full min/max and 25 C nom. break_time (p8) takes first row 1.8 V ± 0.15 V per 1.6(d); others: 2.5 V (2/5/7.5), 3.3 V (1/3/6), 5 V (1/2/5 ns).
charge (p9) takes first row 1.65 V (1 pC) per 1.6(d); others: 2.3 V (2 pC), 3.3 V (3 pC), 5 V (7 pC). CCOM(ON) and CNO/CNC(ON) are both 17.5 pF typ (p7).
signal_low/signal_high are 0 V vs GND/V+ (VI/O = 0..V+, p5). VIH/VIL (p7) drop 5.5 V max / 0 V min per inputs rule.
p15 shows an external pull-down on IN (no internal pull). Drawings: DCK0006A (4214835/D 11/2024, p25-26, MO-203 AB), DBV0006A (4214840/G 08/2024, p28-29, MO-178; leads 1-3 may be wider).
