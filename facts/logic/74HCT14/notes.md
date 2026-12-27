Official Nexperia Rev. 10 (29 February 2024) PDF downloaded from LCSC (C5967, 16 pages); nexperia.com is on the skip list.
Table 1 lists base numbers 74HCT14D (SOT108-1/SO14) and 74HCT14PW (SOT402-1/TSSOP14) without packing suffixes ,653/,118 or packing quantities, so packing is -.
Table 1 also lists 74HC14D/74HC14PW (2.0-6.0 V CMOS family) and 74HC14BQ/74HCT14BQ (DHVQFN14, different case); not entered in source.csv.
Table 4 gives -0.5 V to VCC + 0.5 V only in the Conditions column of IIK/IOK/IO (footnote [1]: exceedable if clamp currents are observed), not as separate VI/VO rows.
max output current is 4.0mA from Table 6 VOL test current (Table 5 omits IOH/IOL; Table 4 AMR IO is ±25 mA).
No RθJA, Tj, or Ioff is printed; Table 4 derates Ptot (500 mW) by 10.1 mW/K above 100 C (SO14) and 7.3 mW/K above 81 C (TSSOP14); ESD CDM exceeds 1000 V (p. 1).
above_supply is no: inputs have clamp diodes to VCC (Table 5 VI max is VCC), though p. 1 notes current-limiting resistors allow interfacing above VCC.
Table 7 delay has VCC=4.5V at CL=50pF (header) and VCC=5.0V at CL=15pF; both are entered. Hysteresis VH (Table 10): 0.4 V min / 0.56 V typ (4.5 V); 0.4 V min / 0.6 V typ (5.5 V).
output is push-pull per Table 3/Table 6 (term not printed verbatim); SO14/TSSOP14 drawings omit land patterns, so land_* are -, and lead_length uses Lp.
