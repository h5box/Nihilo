cathode_least is -: SLVS013N prints no minimum cathode current (Imin/IZ(min)) row in Ratings or Electrical Characteristics; 400 uA appears only in the delta-VZ test condition IZ = 400 uA to 10 mA (p4), which is placed in load_regulation condition.
accuracy is - because p4 prints VZ in volts (2.49..2.51 V for D/PW at 25 C); p1 headline says "Initial Tolerance: 0.2% Max" (the LP package's ±5 mV, not D/PW's ±10 mV / ±0.4%).
p1 headline says "Dynamic Impedance: 0.6 ohm Max", contradicting p4 table ZZ (TYP 0.3, MAX 1 ohm at 25 C; MAX 1.4 ohm full range); dynamic_ohms uses p4 (typical=0.3, most=1.4).
load_regulation (delta-VZ, p4) uses typical at 25 C (2.6 mV) and most at full range (12 mV for LT1009C, 10 mV for LT1009I; 25 C max is 10 mV / 6 mV).
drift (alpha-VZ, p4) for LT1009I uses -40 to 85 C (15/25 is also printed for 0 to 70 C).
adjust_range is - in V because p4 prints relative adjustment deltas in mV (125 mV min for VADJ=GND to VZ; 45 mV min for 0.6 V to VZ-0.6 V); p1 states ±5% trim.
Absolute Maximum Ratings (p3) give IR = 20 mA (used for amps) and IF = 10 mA, with no pin voltage limits and only a PD = (TJ(max)-TA)/thetaJA formula (so watts is -).
source.csv lists SOIC-8 (D) orderable numbers only (LT1009CD, LT1009ID besides the list's CDR/IDR), omitting .A lead-finish variants, LP (TO-92), and PW (TSSOP) per forms.md.
Package Option Addendum (p9) is dated 22-Dec-2026; D0008A drawing (p14-p15, 4214825/C 02/2019) controls in inches, with millimetres taken from brackets (body_along 4.81-5.00 mm, lead_length 0.41-1.27 mm).
pins.csv marks pads 1/2/3/7 no-connect (NC) and pads 4/5/6/8 analog (ANODE, ADJ, CATHODE, CATHODE) as a shunt reference.
