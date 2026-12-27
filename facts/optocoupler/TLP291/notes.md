height is `-`: on p.14, `2.1±0.1` stops at the body bottom (not the foot/seating plane) and `(0.1)` is standoff below it; total seated height is not printed (sum would be 2.2 typ, 2.3 max; Toshiba's page says "2.3mm low-profile").
Package is SO4 (p.1), Toshiba drawing 11-3C1 (p.14); lead thickness `(0.15)` mm and weight `0.05 g` typ (p.14).
dark_current: p.2 lists `0.001 uA` typ / `0.08 uA` max at 25 C and `1 uA` typ / `50 uA` max at Ta=85 C (VCE=48V); 25 C line used per rule 1.6d (neither is a temperature range), note 625x rise at 85 C.
saturation: p.3 lists `IF=8mA, IC=2.4mA` (0.3 V max) and `IF=1mA, IC=0.2mA` (0.12 V typ, and 0.3 V max for GR/GB/BL/GRL/GRH/BLL ranks); first printed line used per rule 1.6d.
transfer: p.3 also lists saturated CTR `IC/IF(sat)` at `IF=1mA, VCE=0.4V` (`60%` typ general, `30%` min for GR/GB/etc. ranks). Table 8.1 lists 9 ranks: Blank, Y, GR, GB, BL, YH, GRL, GRH, BLL.
working_voltage is `-` for the non-V4 parts listed; `VIORM = 707 Vpeak` (p.10, with `Vpr` 1131/1330 Vpeak, `VTR` 6000 Vpeak, CTI 500 on p.11) applies only to EN IEC 60747-5-5 Option (V4).
source.csv: `TLP291(GR-TP,SE` is not printed in full in this PDF (composed from Table 8.1 rank GR + p.13 ordering key). `packing` is `reel 2500` from p.13 "Tape type: TP (L direction)" and "Quantity (must be a multiple of 2500): 5000 pcs" (word "reel" not printed).
source.csv also includes full printed examples `TLP291(GB,SE` (p.3, omits tape code) and `TLP291(V4GBTL,SE` (p.10, Option V4, tape TL, no qty printed).
limits.csv: PT=200mW (PD=100mW, PC=150mW); derating -2.0 mW/C (PT) and -1.5 mW/C (PC) for Ta>=25C, -1.5 mA/C (IF) and -3.0 mW/C (PD) for Ta>=90C; pulsed IFP=1A (PW<=0.1ms, f=100Hz); VECO=7V; clearance 5.0mm min, internal insulation 0.4mm min (p.2).
Switching (p.4) also gives `ton=3us`, `toff=3us` typ (VCC=10V, IC=2mA, RL=100ohm) and `ton=0.5us`, `ts=25us`, `toff=40us` typ (RL=1.9kohm, VCC=5V, IF=16mA). Altitude <= 2000 m (p.1).
