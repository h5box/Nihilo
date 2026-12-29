PDF fetched from RS-Online mirror (414483 bytes, same size as Farnell 3161503.pdf); monolithicpower.com serves a JS Client Challenge.
source.csv lists only SOIC8E numbers printed in full on p.2 (MP4560DN-LF-Z, MP4560DN, MP4560DN-Z); MP4560DQ* (QFN10) and unprinted MP4560DN-LF are omitted. Tape-and-reel quantity is unstated, so packing is -.
p.2 recommends TJ = -40C to +125C (no ambient line); p.3 EC over-temperature rows specify -40C to +85C, used for ambient and for least/most of VFB, RDS(ON), Current Limit, UVLO, fSW, and EN Up Threshold.
BST to SW abs rating is -0.3V to +5V (p.2); the lower bound depends on SW so absolute low/high are -.
p.3 EC lists power_gm (GCS) = 5.7 A/V while p.12 text says 5.6 A/V (table wins). p.3 also lists EN hysteresis 320 mV and VIN UVLO hysteresis 0.35 V, while p.8 text states 1.2 V falling / 1.5 V rising (300 mV) and 2.6 V falling / 3.0 V rising (0.4 V).
EN has an internal 1 uA pull-up current source to ~3.0 V (p.8), so leaving EN floating enables the part (enable_open = on, enable_ohms = -).
Note p.1 typical application shows QFN10 pin numbers (1-10) for VOUT=3.3V (L1=10 uH, C1=4.7 uF, C2=22 uF, C4=100 nF); p.13 Table 3 gives L=6.8-10 uH, C2=22 uF at VOUT=3.3V.
p.14 recommends maintaining VIN - VOUT > 3 V at light/no load (pulse skipping) to keep BST charged. p.9 describes foldback current limit (50% at VFB=0 V) and frequency foldback in short circuit.
p.2 note 4: theta-ja 50 C/W and theta-jc 10 C/W measured on JESD51-7 4-layer PCB.
case.csv uses bracketed mm values (control dimension is inches, p.19 Note 1).
