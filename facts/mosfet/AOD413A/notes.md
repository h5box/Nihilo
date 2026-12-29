P-channel part: all voltages and currents are written without minus signs; temperature keeps -55C.
amps is - because the Absolute Maximum Ratings table lists ID only at TC=25C and TC=100C (both 12 A, bond-wire limited per Note H), not at TA=25C; Note A mentions IDSM but no IDSM row is printed.
Note A contradiction: it says PDSM uses t<=10s RthetaJA with TJ(MAX)=150C, yet PDSM=2.5W at TA=25C matches steady-state max RthetaJA=50 C/W ((150-25)/50=2.5W), not t<=10s max 25 C/W; Fig. 14 also settles near 2.5W at 1000s.
theta-ja uses steady-state typ 40 C/W per rules (steady-state max is 50 C/W, also used in Fig. 15; t<=10s is 16.7 typ / 25 max C/W).
In the Switching Parameters table, Qg (-4.5V) shares a merged condition cell reading VGS=-10V, VDS=-20V, ID=-12A; the symbol and Fig. 7 confirm vgs=4.5V.
The datasheet has no package outline, order-number table, or packing quantity; TO252.pdf (PO-00009 Version X, no date printed) is used as document B.
In TO-252, pin 2 is a short truncated drain stub connected to the cooling tab (no pad on the recommended land pattern); listed as pad 2 (D) with tab 4 as EP (D).
In case.csv, tab_length uses L3 (tab protrusion beyond body); the single thermal land pad (6.25 x 6.80 min) is entered under land_tab_width/land_tab_length; land_pitch uses boxed basic 2.286 (the two lead pads are 4.572 BSC apart).
diode_current (IS=12A) appears in the Max column of the Electrical Characteristics table with no typ value.
