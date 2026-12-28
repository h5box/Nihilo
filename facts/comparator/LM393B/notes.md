Values are for LM393B (B-version, SOIC-8 D package); .A/.B/G3/G4 plating variants and Obsolete D-package rows excluded from source.csv.
Abs max: VID=+/-38 V, IIK=-50 mA, output short to GND unlimited, Tstg=-65 to 150 C. CDM ESD=+/-1000 V.
Recommended operating input upper limit is formula (V+)-2.0 V; common_high is -1.5 V at 25 C and -2.0 V over -40 to 85 C.
Output max current: VOL test condition ISINK<=4 mA recorded in limits.csv; IOL min=6 mA typ=21 mA at VOL=1.5 V, VS=5 V (abs max 25 mA).
bias_current is -3.5 nA typ / -25 nA max at 25 C (-50 nA max over -40 to 85 C); signs omitted per rule.
supply_current: VS=5 V 25 C is 400 typ / 600 max uA; VS=36 V -40..85 C is 550 typ / 800 max uA. output_low max is 400 mV at 25 C, 550 mV over -40..85 C.
Open-collector output leakage IOH-LKG: 0.1 typ / 20 max nA at 5 V, 0.3 typ / 50 max nA at 36 V.
Switching table (p.7) lists one t_response per condition ("high-to-low and low-to-high refers to the transition at the input"): used for both falling and rising.
RthetaJC(top)=90.2 C/W (RthetaJC(bot) is - for SOIC-8 D; no exposed pad). DGK-only offset rows skipped.
D0008A drawing controls in inches with [mm] reference; mm values recorded. Land pattern p.44 has no outer/inner span printed.
