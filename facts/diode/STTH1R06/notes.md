Source: RS-Online mirror of ST Doc ID 10203 Rev 5 (October 2009); newer than LCSC's Rev 3 (Feb 2005). st.com skipped as closed in README.
Only STTH1R06A (SMA) is listed in source.csv; STTH1R06/STTH1R06RL (DO-41) and STTH1R06U (SMB) use other cases.
No operating ambient temp range is printed; storage range Tstg is -65C..175C (Table 2, p. 2). IF(AV)=1A is rated at Tc=125C, delta=0.5 (where=case).
Table 3 (p. 2) gives Rth(j-a) only for DO-41 (70C/W), not SMA; Fig. 15 (p. 5) curves SMA Rth(j-a) vs Cu area (~120 to ~67C/W on FR4 35um Cu), left - per §1.3.
Fig. 2 (p. 3) has no Tj=25C typical curve (only Tj=25C max and Tj=125C typ/max), so forward_curve is -.
Junction capacitance is not tabulated; Fig. 13 (p. 5) curves typical C vs VR at 1MHz, 30mV, 25C (~19pF at 1V, ~9pF at 10V, ~4pF at 100V), left - per §1.3.
Table 5 (p. 3) has two trr lines at 25C; first line (25ns max at IF=0.5A, Irr=0.25A, IR=1A) taken per §1.6(d). Second line (IF=1A, dIF/dt=-50A/us, VR=30V) is 30ns typ / 45ns max.
Table 6 (p. 6) gives SMA A1 max=2.45mm (the Rev 3 note on p. 8 mentioning 2.03mm was superseded by Rev 4 package update).
Fig. 16 (p. 6) omits land_centres (left -); outer=5.43mm, inner=2.63mm, pad length=1.4mm, pad width=1.64mm.
