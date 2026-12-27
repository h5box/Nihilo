Rev D (May 2026) changed recommended TJ min from -40°C to -15°C (p8, p48), while 6.5 EC header (p8-p10) still states -40°C..125°C and Addendum (p49-p50) lists Op temp -40..125°C for non-.A orderables (-15..125°C for .A variants, omitted per TI suffix rule).
Dual exposed thermal pads (p5, p55-p56): pad 25 (IN, 2.7±0.1 × 1.45±0.1 mm, y=+0.625) and pad 26 (GND, 2.7±0.1 × 0.85±0.1 mm, y=-0.925); lands.csv added (optional vias omitted), so case.csv land_* are - and below_* record pad 25.
pins.csv uses pad numbers 25 and 26 (per RGE0024M p55) instead of EP because there are two distinct exposed pads (IN and GND).
limits.csv max for PG (open-drain) is 5 mA from VIN=3.3V, IPG≤5mA (p9, TYP VPGD 320 mV only); only the unpowered VIN<VUVP, VEN<VSD, IPG=26µA row has a MAX VPGD (786 mV).
limits.csv operating omits 6.3 capacitor voltage ratings (LDSTRT/ITIMER/NRETRY/RETRY_DLY 4 V min, dVdt VIN+4 V min); OUT operating is - (printed as VIN+0.3 V).
shutdown_current uses first-printed ISD row VSD<VEN<VUVLO (204/300 µA, p8; labeled "Shut-Down Current" in Fig 6-10 p13); deep shutdown VEN<VSD is 3.67/20 µA (VSD 0.59 V min / 0.8 V typ, p9; Fig 6-11).
limit_constant is -: formula is RILIM = 1460 / (ILIM - 0.11) (p23 Eq. 4, not I = K/R). Single-point failure ICB (RILIM short to GND) is 20 A max (p9).
slope_gain is - (not explicitly printed; CdVdt(pF) = 4600 / SR(V/ms) on p22 implies 1x with IdVdt = 4.6 µA typ). slope_open is at VIN=12V (6.26 V/ms at 2.7 V, 7.4 V/ms at 24 V, p10).
retry_time is - (capacitor-configured per Eq. 14 p31, Table 7-5: 3 ms..915 ms; p42 notes 200 µs min when RETRY_DLY open). Reverse-current blocking is not specified (reverse is -; p20 draws a single N-FET with diode IN→OUT, p7 VOUT≤VIN+0.3V).
fault_low reports PG VPGD at VIN≥5V, IPG≤5mA (100 mV typ, p9; no separate FLT pin). Other VPGD rows: 320 mV typ (3.3 V, ≤5 mA) and 651/786 mV (<VUVP, 26 µA).
