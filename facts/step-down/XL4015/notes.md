No publication date or document number printed in Rev 2.0 (HTTP Last-Modified: 2026-12-17).
Figure 2 (p2) labels the TO263-5L metal tab as Metal Tab SW; recorded as EP (power-out) carrying SW's absolute max (-0.3V to VIN) and over-supply/counts_from (VIN).
VC (pin 4) is the internal 3.3 V regulator bypass pin tied to VIN via 1 uF (CC 105), typed power-out as an internal supply; absent from Absolute Maximum Ratings.
No operating ambient range or recommended operating conditions table; p5 only notes test condition Ta=25C. ESD (HBM) is printed >2000 V (placed in high).
VFB test condition on p5 prints Vin=8V to 40V even though operating Vin is 8V to 36V (and Fig 5 p6 prints VIN=8V~36V).
Page 1 specifies fixed 180 kHz PWM (duty 0-100%) reducing to 48 kHz on output short (Fosp), so light_load is fixed and overload is foldback; no PFM/skip or control mode name is printed (Fig 3 shows voltage-mode topology and a 28 mohm sense resistor distinct from Rdson 60/80 mohm).
Fig 4 (p3, VOUT=5V/5A) shows CIN 220uF/50V with parallel C1 105 (1 uF), and COUT 330uF/25V with parallel C2 105 (1 uF); input_capacitor records CIN (220 uF) while output_capacitor sums COUT+C2 (331 uF) per forms.md.
No enable/shutdown pin (enable_* and shutdown_current are -); p8 Fig 9 shows an external TTL shutdown circuit driving FB >3.3V via D2+R3 (<5 mA input current).
No UVLO threshold, thermal shutdown temperature, theta-jc, or recommended land pattern printed. On p9 (TO263-5L), M1 (6.12 mm) and N (7.30 mm) are recorded as below_across/below_along; E3 (5.00/6.50/8.00), H2 (0.90/1.27/1.42), M2 (3.35), A1 (1.22/1.27/1.32), A3 (0.00/0.15), c (0.38/0.76), and L4 (0.76) are omitted from case.csv.
