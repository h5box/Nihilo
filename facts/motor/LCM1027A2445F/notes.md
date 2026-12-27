Source is LEADER Spec No. Leader-2445 (LCM1027A2445F), 12 PDF pages (cover, TOC, printed 1/10-10/10), downloaded from LCSC (C2759984).
Revision contradiction: headers on viewer pp. 3-12 print 2025.08.18 (REV,0), while Revision Records (p. 12) lists REV,0 (2021.03.06, release) and REV,1 (2025.08.18, template update); source.csv records 1.
peak-amps and stall_current use Starting Current 120mA Max (item 4-3, p. 3); no separate stall current is printed. Its merged condition cell spans item 4-4 (Minimum voltage for starting, ON/OFF Test), though 3.0V / 25.5ohm is ~118mA at rated voltage.
resistance (item 4-6, p. 3, at 25C) prints three lines: 30ohm +/-15% (phase-contact, entered), 60ohm +/-15% (series), and 15ohm +/-15% (parallel).
start_voltage (2.3V, most) is printed as Minimum Starting Voltage: DC 2.3V Max (item 4-4, p. 3), meaning starting is guaranteed at or below 2.3V.
Wires (p. 11, left to right): Blue(-) and Red(+), AWG32# UL3302, length 27+/-2mm, tinned end 1.5+/-0.5mm, center-to-tab-end 6.8+/-0.2mm; pins.csv maps M1/M2 as passive with no printed pin numbers.
Body height 2.7+/-0.1mm excludes bottom 0.15mm double-sided tape (3M9448HK, 9mm dia) and top 0.3mm SRP Foam (8mm dia); UV adhesive extends max 2.5mm thick, 3.5mm wide, 3.0mm past the can (p. 11).
mass is - (not printed; 100g on pp. 4-5 is the test jig/drop block, not motor mass). Motor is shaftless (shaft_diameter and shaft_length are -).
Storage environment (item 2-5, p. 3) is -30..+70C (operating is -20..+60C, 0..95%RH). Vibration is 1.3G Min (PEAK) on 100g jig; noise <=50dB(A) at 10cm; life 86400 cycles (ON 1s / OFF 1s at 3.0V).
Packaging (p. 10) is 100PCS(1 tray), 1000/2000PCS(1 bundle), 10000PCS/CARTON (430x270x220mm); Sec. 10 graph (p. 8) omits load condition so curve points are not entered.
