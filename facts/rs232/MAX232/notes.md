source.csv: SLLS047N (rev Feb 2024) includes Package Option Addendum (10-Mar-2026) and Package Materials (10-Aug-2026); MAX232D and MAX232ID are Obsolete with no packing quantity; .A/.B/G4 suffixes and DW/N/NS packages are omitted.
limits.csv: Table 5.1 (p.4) prints VS- as MIN -0.3 V, MAX -15 V (inverted algebraic order, recorded as -15V to -0.3V); VS+ min (VCC - 0.3 V) and T1OUT/T2OUT min (VS- - 0.3 V) cannot be encoded in over-supply (which covers high-side only) and are left as -.
limits.csv: watts is not printed; esd-bus (IEC 61000-4-2) is not specified. Section 5.2 (p.4) lists HBM 2000 V (JS-001) and CDM 1000 V (JESD22-C101), while p.1 features cite HBM 2000 V (JESD 22 A114-A).
limits.csv: max for R1OUT/R2OUT uses the VOL test current (IOL = 3.2 mA, p.5) per forms.md; VOH is specified at IOH = -1 mA. Table 5.3 VIH/VIL for T1IN/T2IN are logic levels (recorded in values.csv), not operating ranges.
values.csv: data_rate is printed in the TYP column (120 kbit/s) in Table 5.8 (p.5), although p.1 and p.10 describe 120 kbit/s as maximum.
values.csv: supply_current (Table 5.5, p.5) specifies TYP 8 mA at VCC = 5 V and MAX 10 mA at VCC = 5.5 V (TA = 25 C).
values.csv: p.1 and p.9 prose state a typical receiver threshold of 1.3 V, whereas Table 5.7 (p.5) gives VIT+ typ 1.7 V and VIT- typ 1.2 V (both yield 0.5 V typical hysteresis).
values.csv: input_current for T1IN/T2IN is IIS short-circuit input current (MAX 200 uA at VI = 0, Table 5.6, p.5); input_pull is up from section 7.3.2 (p.9), with no resistance value given.
values.csv: pump_capacitor (1 uF at VCC = 5 V +/- 0.5 V) is taken from Table 5.5-5.8 footnotes (p.5) because no capacitor table exists; Fig. 8-1 (p.10) also shows CBYPASS = 1 uF.
case.csv: D (R-PDSO-G16) drawing 4040047-6/M 06/11 (p.21) is vector/image-only with no extractable text; this PDF has no recommended land pattern for D (only NS on p.19 and DW on p.24), so land_* are -.
