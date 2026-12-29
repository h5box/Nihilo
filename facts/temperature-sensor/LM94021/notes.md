Document header reads SNIS138E –FEBRUARY 2005–REVISED JUNE 2013, while Revision History (p16) only logs C to D; Package Option Addendum (p17–18) is dated 14-May-2026 and outline DCK0005A (4214834/G) is dated 11/2024.
LM94021QBIMGX/NOPB is the AEC-Q100 Grade 0 automotive-qualified version (21Q marking) with identical electrical specs/limits here; .A lead-finish variants are omitted per §2. Table 3 (p13) names LM94021BIMG, which is absent from p17.
Sensor Gain (p5) has a misprint in row 2: "GS1 = 0, GS1 = 1" instead of "GS1 = 0, GS0 = 1". All four selectable slopes (p5) are -5.5 (GS=00), -8.2 (01), -10.9 (10), -13.6 mV/°C (11); values.csv uses lowest gain GS=00 per §10.
Minimum VDD depends on gain and temperature (p4): GS=00 needs 1.5V (>=0°C) / 1.6V (-50°C..0°C); GS=01: 1.8V/1.9V/2.3V; GS=10: 2.2V/2.4V/3.0V; GS=11: 2.7V/3.0V/3.6V.
error uses widest p4 table row 0°C..150°C (±2.7°C); p4 splits -50°C..0°C as ±1.8°C, while p1 Table 1 summarizes -50°C..150°C as ±2.7°C.
amps is - (no operating/characteristic rating): Abs Max (p3) lists Output Current ±7 mA and Input Current at any pin 5 mA (when VI exceeds supplies); p5 load-regulation test conditions are Source <= 2.0 uA and Sink <= 100 uA.
load_regulation is - because p5 prints voltage shifts (Source <= 2.0 uA: -1 mV max, Sink <= 100 uA: 1.6 mV max, Sink = 50 uA: 0.4 mV typ), not V/A, C/A, or ohm.
load_capacitance is 1100 pF in typical: p5 puts 1100 in the TYPICAL column with unit "pF (max)" (p13 text says <= 1100 pF; series resistor needed above 1100 pF).
startup_time uses CL=0 pF (0.7 ms typ, 1.6 ms max); CL=1100 pF is 0.8 ms typ, 2.4 ms max (p5). line_regulation excludes the VDD-VOUT ≈ 1.0 V output voltage shift (p5 n5, p14).
junction_most uses most=150 C (p3 prints "Maximum Junction Temperature (TJMAX): +150°C" in one column). Die backside attaches to GND (pin 2, p13); output_ohms, time_constant, theta_jb, theta_jc_bottom, and watts are not stated.
