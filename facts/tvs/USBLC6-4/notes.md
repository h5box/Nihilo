Genuine STMicroelectronics DocID11068 Rev 7 (November 2015, rev table date 03-Nov-2015) fetched from LCSC (st.com skipped per README).
Cover page p.1 lists IEC 61000-4-2 level 4 compliance as 8 kV contact / 15 kV air, whereas Table 1 p.2 rates 15 kV contact / 15 kV air; used Table 1 (15kV).
esd-hbm 25kV is from Table 1 p.2 MIL STD883C-Method 3015-6.
standoff 5.25V is taken from Table 2 p.2 test condition VRM = 5.25 V for IRM; no separate VRM/VRWM row is printed.
lines is 4 data lines (also protects VBUS rail). Unidirectional rail-to-rail steering diode array with central TVS between VBUS and GND.
dynamic_ohms 0.5 ohm is from the Sec. 2.1 p.4 calculation example ("typically: Rd = 0.5 ohm"); not listed in Table 2.
Table 2 also prints I/O-to-I/O capacitance 1.85 pF typ / 2.7 pF max at VR = 1.65 V (Ci/o-GND 3/4 pF used in values.csv).
No steady power dissipation (watts), theta-ja, or operating ambient range is printed; limits junction is Tj -40 to +125 C (Tstg -55 to +150 C).
