Source PDF is TI SN74AUP1G08 SCES502Q (rev Q, revised March 2024; 54 pages incl. Package Option Addendum dated 13-Apr-2026, tape/reel info dated 3-Sep-2026, and DBV0005A drawing 4214839/K dated 08/2024).
source.csv lists only DBV (SOT-23-5) orderables (DBVR, DBVT), omitting TI plating variants (.B, G4.B) and other packages (DCK, DPW, DRL, DRY, DSF, YFP, YZP).
limits.csv absolute for Y is -0.5V..4.6V (high-Z/power-off) alongside over-supply high=0.5V (counts_from=VCC for high/low state, VCC + 0.5 V); clamp currents IIK/IOK -50 mA, continuous IO ±20 mA, VCC/GND ±50 mA.
limits.csv max for Y is 4mA (Recommended IOH/IOL at VCC=3V, p. 5-6), not the 20mA absolute maximum rating.
limits.csv watts is - (not printed); esd-hbm is 2000V (CDM is 1000V, JESD22-C101, p. 5); RthetaJC(top) is 240.2 C/W (p. 6; theta_jc_bottom is -, no exposed pad).
values.csv output_low at VCC=1.1V isink=1.1mA is - because p. 7 prints formula 0.3xVCC (and output_low unit is V only); output_high at VCC=1.1V isource=1.1mA uses 0.7 xVCC (-40..85C; 0.75 xVCC at 25C).
values.csv delay uses the first switching table (CL=5pF, p. 7); tables for 10/15/30 pF are on p. 8. Cpd (10 MHz, 25C) is 4.0-4.3 pF (p. 8).
p. 1 mentions Schmitt-trigger input action (Vhys = 250 mV typ at 3.3 V), but p. 5-7 specify only VIH/VIL levels (no VT+/VT- threshold table), so input_rise/input_fall are -.
case.csv DBV0005A (p. 24-25): A1 standoff 0.00..0.15 mm, lead thickness 0.08..0.22 mm, corner radius R0.05 and NSMD solder mask 0.07 MAX (p. 25).
