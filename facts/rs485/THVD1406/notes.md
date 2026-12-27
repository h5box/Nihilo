TI SLLSF87A (May 2021, rev Nov 2021; p22 addendum 31-Oct-2025) covers THVD1406 (500 kbps) and THVD1426 (12 Mbps); only THVD1406DR (SOIC-8 D0008A) is listed (THVD1406DR.A omitted as .A plating variant; THVD1406DRLR is SOT-5X3).
ESD discrepancy: §6.3 (p4), p1, and §8.3 (p12) state ±12 kV IEC 61000-4-2 contact discharge, while §9.2.1.5 prose (p16) states ±8 kV; table value 12000V is used.
esd-hbm records 4000V (lowest rating, all other pins, §6.2 p4); bus pins A/B are ±16000V HBM.
R has no voltage rating in §6.1/§6.4 (abs max IO is ±24 mA, p4). operating on nRE/nSHDN/D uses 0V..5.5V spanning VIL..VIH (§6.4 p4).
§6.6 (p5) lists self-consumption PD (150-220 mW at 125C), not package max dissipation, so watts is -.
driver_difference uses RL=54ohm CL=50pF (1.5V min, 2V typ, full 3V-5.5V supply); at 4.5V-5.5V it is 2.1V min / 3V typ. driver_common typ is printed as VCC/2 (left -).
bus_current at vbus=-7V prints MIN -97, TYP -70 uA; signs dropped so magnitude 97uA is in most and 70uA in typical.
current_both and current_off use the first printed supply block (VCC=3.6V); at VCC=5.5V they are 1700/3000 uA and 3/6.9 uA (p6). No receiver-only (driver-disabled) ICC row is printed (current_receiver is -).
input_ohms is 2Mohm pull-up on nRE/nSHDN (p3); D also has an internal pull-up (p12) with no ohms printed. driver_enable uses receiver-enabled row (200/650 ns); receiver-disabled is 5/10 us (p7).
p29 note 1 states inches control, mm taken per forms.md; D&E exclude mold/interlead flash. p20 co-layout footprint is not used (p30 is D0008A).
