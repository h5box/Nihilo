P-channel MOSFET: per forms.md rule 9, all voltages, currents, and conditions are written without minus signs (VDS -60V->60V, IDM -80A->80A, VGS(th) -1.2..-2.4V->1.2..2.4V, IS -30A->30A).
AOI409 (TO-251A/IPAK, tube 3500) shares this datasheet but is excluded from source.csv because it uses a different case than AOD409 (TO-252/DPAK, reel 2500).
source.csv ambient is - because the datasheet gives only TJ, TSTG = -55 to 175 °C (no ambient operating temperature range).
limits.csv amps is - because ID is only given at TC=25°C (-26 A, entered in case_amps) and TC=100°C (-18 A), with no TA=25°C rating; watts uses PDSM=2.5W at TA=25°C.
Footnote A (p.2) states PDSM is based on RθJA t≤10s and TJ(max)=150°C, though (150-25)/50 = 2.5 W matches steady-state RθJA max (50 °C/W), not t≤10s max (25 °C/W).
limits.csv theta-ja uses steady-state typical 40C/W (p.1; max 50C/W; t≤10s typ 16.7, max 25C/W). No gate protection diode is shown or named (gate_diode=no).
AOD409.pdf omits the package outline; TO-252 dimensions come from AOS PO-00009 Version X (second document _b, page B1; no date inside PDF, product page lists 2024-04-09).
pins.csv lists 4 terminals (1=G, 2=D short stub, 3=S, EP=D tab 4) matching PO-00009 and AOD409.pdf p.1; the recommended land pattern omits a pad for stub 2.
On PO-00009, pitch is e=2.286 mm (BSC), while land_pitch is 4.572 mm (BSC, between soldered pads 1 and 3; 2.286 centerline offset also shown); single drain pad (6.80×6.25 MIN.) placed in land_below_*.
Extra ratings: IAS 26 A, EAS 34 mJ (L=0.1 mH), ID(ON) 80 A min, tD(on)/tr/tD(off)/tf 12/14.5/38/15 ns, trr 40/50 ns, Qrr 59 nC (p.1-2).
