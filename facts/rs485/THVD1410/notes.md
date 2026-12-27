absolute for R is -: §7.1 (p8) lists -0.3..5.7 V for logic inputs (D, DE, nRE) only; receiver output current abs max is ±24 mA (recommended IO/IOR on p9: ±60 mA driver, ±8 mA receiver).
junction_most is -: §7.1 Abs Max (p8) omits TJ (only Tstg -65..150 C); §7.4 Recommended Operating Conditions (p9) gives TJ -40..150 C (recorded in limits.csv junction).
watts is -: no 25 C ambient PD rating; §7.6 (p9) gives typical operating PD at TA=125 C, VCC=5.5 V, 500 kbps (360/370/410 mW for 300/100/54 ohm loads).
driver_common typical is - because p10 prints the formula VCC/2 (1 V min, 3 V max).
bus_current covers all four VI rows (12 V, -7 V, 15 V, -15 V) on p10; each row holds for both VCC=0 V and VCC=5.5 V.
Wake-from-shutdown enable times on p11 (nRE=VCC: 4 us typ / 11 us max for driver; DE=0 V: 6 us typ / 14 us max for receiver) exceed active enable times (driver_enable uses nRE=0 V: 100 ns typ / 600 ns max).
p5 gives internal 2 Mohm pull-down on DE and 2 Mohm pull-up on nRE; p19 states D has an internal pull-up to VCC without an ohm value.
p8 §7.2/§7.3: bus pins ±18 kV IEC 61000-4-2 contact (esd-bus), ±25 kV air-gap, ±4 kV IEC 61000-4-4 EFT, ±30 kV HBM; other pins ±8 kV HBM (esd-hbm), all pins ±1.5 kV CDM, ±200 V MM.
p10 footnote (1) notes |VOD| >= 1.4 V (vs 1.5 V) when TA > 85 C, Vtest < -7 V and VCC < 3.135 V. p32-p33 include THVD1450D(R) (50 Mbps half-duplex) and THVD1451D(R) (50 Mbps full-duplex, different pinout on p6) in SOIC-8; .A/.B/G4 suffixes omitted.
