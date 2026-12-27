Orderable part LMR14050SQDDARQ1 uses the 8-pin DDA (HSOIC / SO PowerPAD) package; DPR (WSON-10) numbers are excluded (different case) and .A plating suffixes are excluded.
LMR14050SSQDDAQ1 and LMR14050SSQDDARQ1 are spread-spectrum variants (±6% frequency dithering, p. 6); differs is - since spread spectrum is not a step-down item.
PGOOD exists only on the WSON-10 (DPR) package (N/A on SO-8/DDA, p. 3), so PGOOD, good_rise, and good_fall are omitted.
Rev. B (Dec 2024; orig. Nov 2015; addendum 8-Nov-2025, T&R info 10-Aug-2026) lowered DDA abs max BOOT-to-SW and FB-to-GND to 5.5 V (DPR stays 6.5 V and 7 V).
EN has a single voltage threshold (VEN_TH 1.05/1.20/1.38 V) entered in enable_rise with current hysteresis (3.6 uA sourced above 1.2 V); enable_current is 4.6 uA (above threshold, unsigned; -1.0 uA below).
RT/SYNC frequency range is 200-2500 kHz in RT mode (250-2300 kHz in SYNC mode); RT/SYNC cannot float or short to GND.
Overload combines cycle-by-cycle peak current limit with frequency foldback (/2, /4, /8 at 75%, 50%, 25% of VREF); no hiccup or latch.
Design example (VOUT=5 V, IOUT=5 A, fSW=300 kHz, pp. 17-20): L=8.2 uH, COUT=4x47 uF=188 uF (min calc 180 uF), CIN=2x2.2 uF=4.4 uF (+ 0.1 uF HF bypass; general text recommends 4.7-10 uF).
Typical Characteristics (p. 7) test bench uses L=6.5 uH and COUT=4x47 uF rather than the Section 7.2 design example L=8.2 uH.
Land pattern (p. 34, 4208951-6/D): thermal pad is solder-mask-defined with copper 4.90x2.95 mm (mask opening 3.10x2.40 mm); signal pad copper is 2.2x0.5 mm (0.07 mm NSMD clearance).
