Downloaded XLSEMI XL4015-EN.pdf (Rev 2.0, no document number or date printed) directly from xlsemi.com.
EP is the cooling tab (Metal Tab SW on Fig. 2, p.2), omitted from Table 1 and Absolute Maximum Ratings (EP absolute entered as -,-; electrically tied to SW).
SW absolute max is -0.3 to Vin (over-supply 0V with counts_from=VIN); VC is omitted from Absolute Maximum Ratings (-,-).
Power Dissipation is "Internally limited" (watts=-); ESD (HBM) is >2000 V (entered as 2000V).
No ambient operating range is printed (ambient=-; only TJ=-40 to 125 C on p.4); no UVLO thresholds or thermal shutdown temperature value are printed.
No enable pin exists (enable_* all -); p.8 shows TTL shutdown using external R3/D2 into FB (input current <5 mA when TTL high 3.3..7 V).
p.5 lists Vin=8V to 40V for VFB test condition, exceeding the 36V max operating Vin; control is - (p.1 says only PWM); overload is limit (short reduces Fosc from 180 kHz to 48 kHz).
Fig. 4 (p.3, VOUT=5V/5A, first circuit): L1=47uH/5A, input_capacitor=CIN 220uF + C1 1uF (105)=221uF (CC 105 connects VIN to VC), output_capacitor=COUT 330uF + C2 1uF (105)=331uF.
Page 9 TO263-5L has no recommended land pattern (land_* all -); below_across uses M1=6.12 mm (cutout step M2=3.35 mm), tab_width uses E3=5.00..8.00 mm, lead_length uses L=1.98 mm (L4=0.76 mm).
