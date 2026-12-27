Source is Toshiba TLP291(SE Rev.2.0 (2019-07-08) via X-On Electronics; pages 1-15 are Toshiba's datasheet and page 16 is an X-On catalog footer. No document number is printed.
TLP291(GR-TP,SE is not printed verbatim; it combines rank GR (Table 8.1, p.3) with tape TP and suffix ,SE (Sec. 15.1, p.13). Packing reel 2500 comes from "Quantity (must be a multiple of 2500): 5000 pcs" on p.13.
source.csv also includes the two full example strings printed in the sheet: TLP291(GB,SE (p.3) and TLP291(V4GBTL,SE (p.10).
Package is SO4 (Toshiba package name 11-3C1, p.1 & p.14); body 2.6 (+0.25/-0.15) x 4.55 (+0.25/-0.15) mm, lead standoff (0.1) mm, lead thickness (0.15) mm.
limits.csv also notes p.2 pulsed I_FP 1 A (PW<=0.1 ms, f=100 Hz), V_R 5 V, V_ECO 7 V, P_D 100 mW, P_C 150 mW, T_stg -55..125 C; no ESD-HBM rating is given.
transfer uses I_C/I_F at I_F=5 mA, V_CE=5 V (Table 8.1, p.3). Saturated CTR I_C/I_F(sat) at I_F=1 mA, V_CE=0.4 V (typ 60% standard, min 30% Rank GB, p.3) is left out.
saturation uses the first printed row per rule 6(d): I_F=8 mA, I_C=2.4 mA, max 0.3 V (p.3); I_F=1 mA, I_C=0.2 mA also gives typ 0.12 V (standard) and max 0.3 V (Rank GB).
dark_current uses Ta=25 C (typ 0.001 uA, max 0.08 uA at V_CE=48 V, p.2); Ta=85 C gives typ 2 uA, max 50 uA (p.2), and I_C(off) is max 10 uA at V_F=0.7 V, V_CE=48 V (p.3).
Switching times on p.4 also list t_on 3 us, t_off 3 us (RL=100 ohm, VCC=10 V, IC=2 mA) and t_on 0.5 us, t_s 25 us, t_off 40 us (RL=1.9 kohm, VCC=5 V, IF=16 mA).
working_voltage is - for standard GB-TP,SE and GR-TP,SE because EN 60747-5-5 V_IORM=707 Vpeak (p.10) applies only to Option (V4) (p.1 Note 1).
