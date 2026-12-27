Addendum dated 10-Nov-2025 (p23); main datasheet SCDS200F (June 2005, revised January 2018).
TS5A3159ADBVR.B omitted (.B plating suffix); TS5A3159ADBVT is obsolete (omitted); DCK and YZP are different packages (omitted).
Abs max (p4): NO/NC/COM are -0.5 V to V+ + 0.5 V with footnote (5) limiting to 5.5 V max; peak switch current is ±400 mA (1 ms, <10% duty); I+ max 100 mA, IGND ±100 mA.
Table 6.1 prints TA abs max 150 C (DBV/DCK), not TJ, so junction and junction_most are -; watts and theta_jb are not printed.
ESD CDM (p4) is ±1000 V (HBM ±2000 V).
on_ohms uses r_peak (0 <= VNO/VNC <= V+); single-point r_on is lower (e.g. 0.7 typ / 1.1 max ohm at V+=4.5 V, 2.5 V).
on_ohms_flat uses the first 0 <= VNO/VNC <= V+ line (0.15 ohm typ, no max); the 1/1.5/2.5 V line gives 0.1 typ / 0.25 max ohm.
signal_high is 0 V counted from V+ (analog signal 0 to V+); power-off leakage (V+=0 V) is ±20 uA max at 5.5 V table, full temp.
Datasheet misprints: IIH/IIL Full MIN lacks '-' on p5 (100 nA), p8 (20 nA), p9 (20 nA); OISO/XTALK on p10 lack '-' (64 dB vs -64 dB on p6/p8); ICOM(PWROFF) 25 C MAX is 10 uA (p8) and 7 uA (p9).
Package DBV0006A (4214840/G 08/2024, p30-31); lead_width is 0.25-0.50 mm; IN has no internal pull resistor and must be driven (p20).
