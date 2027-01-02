PNP device: all voltages and currents in limits.csv and values.csv are written positive without minus signs per forms.md rule 9 (datasheet prints negative values).
watts (225 mW) and theta-ja (556 C/W) are from the FR-5 board (1.0 x 0.75 x 0.062 in, p. 1); the table also lists an Alumina ceramic substrate (0.4 x 0.3 x 0.024 in, 300 mW / 417 C/W).
theta_jc is `-`: Thermal Characteristics (p. 1) lists only RthetaJA; Fig. 13 (p. 5) shows RthetaJC = 83.3 C/W MAX alongside RthetaJA = 200 C/W MAX, which conflicts with p. 1 SOT-23 RthetaJA (556 C/W) and appears carried over from TO-92 BC556-BC559 (as labeled in Fig. 14).
Case 318-08 outline table (p. 7) prints only pin 1-to-2 spacing e = 1.78/1.90/2.04 mm (2x pitch); pitch = 0.95 mm follows forms.md ("0.95 for every SOT-23") and matches 0.95 PITCH in the p. 7 footprint.
V_BE(on) has a second line on p. 2 (-0.82 V max at I_C = -10 mA, V_CE = -5.0 V); only the first line is entered per forms.md. C_ib appears only as a curve (Fig. 5, p. 3), not in the table.
Ordering table (p. 6) lists BC858BLT3G under marking 3L (likely a misprint for 3K, as BC858BLT1G is 3K and 3L is BC858C); BC859 variants differ from BC858 by lower max noise figure (4.0 dB vs 10 dB, p. 2); S/NSV prefixes are AEC-Q101 automotive.
Official onsemi BC856ALT1/D (Rev. 15, Oct 2016) fetched from LCSC because onsemi.com returned 403 and arrow timed out.
