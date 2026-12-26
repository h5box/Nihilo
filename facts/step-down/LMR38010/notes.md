Pinout differs from LMR33640/LMR36520 (1 GND, 2 EN, 3 VIN, 4 RT/SYNC, 5 FB, 6 PG, 7 BOOT, 8 SW); thermal pad EP connects to system ground (p3).
LMR38010FDDAR is FPWM with no spread spectrum (SDDAR adds PFM + spread spectrum, FSDDAR adds spread spectrum; p3); IQ(Non-SW) 40 uA typ (p5) applies only to the PFM variant, so left blank for FDDAR.
Minimum switch on-time contradicts: p5 EC table prints 80 ns typ / 131 ns max (used), while p14 prose states 75 ns typ; SW allows -5.0 to 85.3 V transients under 10 ns (p4).
VREF has a 25 C FPWM row (0.99/1/1.01 V) and full-temp row (0.985/1/1.015 V, used); p5 VIN_OPERATE gives 4.2 V max to start up and 3.8 V max once operating (no shutdown UVLO threshold printed).
PG EC table (p6) gives VPG-LOW-DN 90/92/94% and VPG-HYS 2.2% without printing VPG-LOW-UP; p12 sets PG DC limit under 5 mA (internal ~35 mA on / ~65 mA off) and mentions pulling up to "VCC" though this part has no VCC pin.
Table 9-1 (p19) starts at VOUT=5 V (no 3.3 V row); input cap requires 4.7 uF min plus 100-220 nF HF bypass (p21), output cap max is 10x design value or 1000 uF.
p4 lists RT/SYNC as 200-2200 kHz resistor range (sync 300-2100 kHz); used p5 EC row (RT=49.9 kohm -> 430/525/650 kHz) over Table 8-1 typicals (p12).
