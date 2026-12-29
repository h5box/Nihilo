monolithicpower.com served a JS Client Challenge to curl; PDF fetched from Adafruit mirror (same sha256 as static.chipdip.ru/lib/081/DOC001081422.pdf).
source.csv lists MP2307DN-LF-Z, MP2307DN, and MP2307DN-Z (printed in full on p.2); MP2307DN-LF is omitted because it is only implied by suffix key. Tape-and-reel quantity is unstated, so packing is -.
p.1 claims shutdown current "below 1uA" and 4A peak output current, whereas p.2 EC gives shutdown current 0.3 uA typ / 3.0 uA max and upper switch current limit 4.0 A min / 5.8 A typ.
p.2 labels the 2W rating at TA=25C as "POUT" (derating 20 mW/C above 25C); it is the power dissipation limit PD.
BS absolute min is VSW - 0.3V (p.2), which depends on SW and cannot be represented in ground-referenced absolute low or over-supply low.
EN has two thresholds: Shutdown 1.1/1.5/2.0 V (220 mV hyst, p.2) wakes internal bias; Lockout 2.2/2.5/2.7 V (210 mV hyst, p.3) enables switching (used for enable_rise). p.5 recommends a 100k pull-up to IN; floating behavior is unstated.
low_limit is -: p.2 "Lower Switch Current Limit" (0.9 A typ) is "From Drain to Source" (SW to GND, i.e., reverse/sinking limit, not sourcing valley limit).
softstart_time is - because soft-start requires an external cap (15 ms typ at CSS = 0.1 uF, p.3). overload is limit with frequency foldback to 110 kHz typ at VFB = 0 V (p.2, p.4).
lockout_rise uses p.3 table (4.05 V typ, 3.80-4.40 V); p.6 Fig. 1 draws IN < 4.10V. boot_capacitor is 10 nF (p.1/p.5); p.10 Fig. 3 recommends 0.1-1 uF when adding an optional IN4148 bootstrap diode.
case.csv uses bracketed mm values (control dimension is inches, p.12 Note 1).
