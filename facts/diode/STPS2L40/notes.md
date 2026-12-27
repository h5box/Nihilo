Source: genuine STMicroelectronics DS2146 Rev 6 (September 2019, 17 pp.) mirrored at docs.rs-online.com (st.com skipped per README).
Omitted order codes on p.15: STPS2L40UF (SMB Flat), STPS2L40AF (SMA Flat), STPS2L40AFN (SMA Flat Notch) — different packages from SMB STPS2L40U (2500/reel).
SMB vs SMB Flat: IF(AV)=2 A holds up to TL=130C (SMB, Table 1 p.2) vs 140C (SMB Flat); Rth(j-l) max is 20 C/W (SMB, Table 2 p.2) vs 10 C/W (SMB Flat).
Table 1 lists PARM=158 W (repetitive peak avalanche, tp=10 us, Tj=125C), not 25C ambient dissipation, so watts is -. Only max Tj=+150C is given (-65C..150C is Tstg).
Page 1 summary VF(typ)=0.31 V corresponds to IF=2 A at Tj=125C (Table 3 p.2); forward records the 25C max values (0.39/0.43/0.50 V at 1/2/4 A).
forward_curve is -: Figs. 11 and 12 (p.6) plot Tj=125C typ, Tj=125C max, and Tj=25C max, with no Tj=25C typical curve.
reverse_curve (Fig.9 p.5, VR=8 V = 1/5 of 40 V): 25C gives 0.0083 mA; 100C is not plotted, so the nearest curve Tj=125C is used (12.4 mA).
capacitance and theta-ja are -: junction capacitance appears only in Fig.10 curve (p.5) and Rth(j-a) only in Fig.13 vs copper area (p.6), neither marked curve in forms.md.
case.csv (SMB, pp.7-8): height is - because Table 4 prints body thickness A1=1.90..2.45 mm and standoff A2=0.05..0.20 mm separately (lead thickness c=0.15..0.40 mm); land_centres is not printed in Fig.17.
