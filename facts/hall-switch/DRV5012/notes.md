TI datasheet SLVSDD5 (August 2017, initial release), 25 PDF pages including Package Option Addendum (p. 18, 10-Nov-2025), Tape/Reel (p. 19, 4-Apr-2026), and DMR0004A drawing 4222825/B (05/2022, pp. 22-24).
DRV5012AEDMRR.A (p. 18) is omitted per TI plating-suffix rule; DRV5012AEDMRT (Obsolete, X2SON-4, packing -) is included in source.csv.
Thermal pad (EP, pad 5 on DMR0004A) is marked no-connect (p. 3): leave floating or tie to ground, solder to PCB for mechanical support.
period (27..75 ms, typ 50 ms) and rate (13.3..37 Hz, typ 20 Hz) record the first printed line SEL=Low (p. 5); SEL=High is 0.21..0.6 ms (typ 0.4 ms) and 1665..4700 Hz (typ 2500 Hz).
supply_current enters vcc=5V; SEL=Low (2 uA typ, highest supply printed, first line). All ICC(AVG) rows (p. 5): 1.8V 1.3/142 uA typ; 3V 1.6 typ (3.3 max) / 153 typ (370 max) uA; 5V 2/160 uA typ (Low/High); only 3V gives MAX.
OUT is push-pull CMOS, active-low with south pole near top face (p. 8 Fig. 9); VOH at IOUT=-1 mA is VCC-0.35 min / VCC-0.1 typ; tACTIVE is 40 us typ (p. 5).
SEL thresholds (p. 5): VIH 0.8*VCC min (1.65..2.5V) / 2 V min (2.5..5.5V); VIL 0.15*VCC max; leakage 1 nA typ.
Thermal data (p. 4): RthetaJC(top)=77 C/W, psiJT=0.9 C/W, psiJB=100 C/W; theta_jc_bottom is - (no bottom JC printed). watts is - (not printed).
ESD (p. 3): HBM +/-6000 V, CDM +/-750 V. Hall element is centered +/-60 um laterally and 250 +/-50 um above package bottom (p. 10 Fig. 12).
Recommended decoupling capacitor on VCC: ceramic >=0.1 uF (pp. 3, 16). DMR0004A land pattern includes a 0.2 mm optional via at the center of the thermal pad (p. 23).
