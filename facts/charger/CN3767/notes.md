Official Chinese edition (Rev 1.0, no printed document number or date; PDF metadata title DSC-CN3767.doc, CreationDate 2016-08-15) from LCSC C81968 because consonance-elec.com dropped curl connections.
12V lead-acid battery charger controller with external P-channel MOSFET and solar MPPT (page 1); datasheet never prints cell count "6", so cells is -. Float charge voltage V_FLOAT is 13.35/13.55/13.75 V (91.57% of V_OC, p.4).
BAT and CSP are marked analog (current-sense inputs, I_BAT 10uA typ); DRV is passive (gate drive output to external PMOS per forms.md s.3); VG is power-out (internal regulator supply for gate driver).
Page 3 abs max for DRV, VG to VCC prints "-8V to VCC+0.3V" (likely a misprint for -8V to +0.3V relative to VCC); COM, MPPT list only 6.5V with no lower limit.
limits.csv max for nCHRG/nDONE uses 7mA (MIN pull-down current at V=1V, 7/12/18 mA, p.4); no VOL voltage spec is printed, so status_low is -.
current_constant uses V_CS constant-current mode (113/120/127 mV, p.4), matching formula I_CH=0.12V/R_CS (p.6); slow_current is 17.5% (p.5/6, corresponding to trickle V_CS 11/21/31 mV, p.4).
supply_current (I_VCC, 0.7/1.0/1.3 mA, p.4) is tested at V_BAT>V_OC; battery_drain is 8uA typ in sleep mode with D1 (VBAT=12V, p.9; ~52uA total without D1, vs p.4 I_BAT 5/10/15uA under VCC=15V header).
lockout_fall uses UVLO 4/5.2/6.5 V (p.4), described on p.6 as turn-off threshold when input falls below 5.2V typ; no rising threshold or hysteresis printed.
input_capacitor recommends 1uF..10uF ceramic in parallel with electrolytic (value unspecified) and 47nF..100nF HF ceramic (p.7); output_capacitor recommends 10uF electrolytic in parallel with 1uF..10uF ceramic (p.8).
Page 10 SSOP-10 table prints angle theta as 0..8 deg under Millimeters and 1..8 deg under Inches (typo; mm column used). No land pattern, junction temperature, thermal resistance, ESD, or packing info printed.
