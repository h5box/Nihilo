Vishay Document 81010, Rev. 2.4, 13-Mar-14 (p1-4), plus legal disclaimer doc 91000 (Rev. 01-Jan-2026, p5).
`source.csv`: p1 prints PACKAGING=Bulk, 4000 pcs/bulk (written as `bag 4000`).
`pins.csv`: p4 labels cathode C (flat rim, shorter lead) and anode A; mapped C to K at pad 1 (mark/flat side).
`limits.csv`: `peak-amps` is IFM=200mA (tp/T=0.5, tp=100us); p1 also lists IFSM=1.5A (tp=100us). `junction` max only (100C).
`values.csv`: `forward` (1.35/1.6V) and `intensity` (40/72/200 mW/sr) use the first row (IF=100mA, tp=20ms); p2 also gives IF=1A, tp=100us: VF=2.2/3V, Ie=340/600 mW/sr.
`values.csv`: `forward_curve` read from p3 Fig. 4 (tp=100us, tp/T=0.001) at 1mA (1.11V), 5mA (1.15V), 100mA (1.34V). `angle=34deg` doubles printed half-angle ±17deg (2θ½); `pulse_duty=50%` from tp/T=0.5.
`case.csv` (T-1.75): p4 `body_across`/`body_along` use flange Ø5.8±0.15 (5.65..5.95mm; flat on C side; lens cylinder Ø5±0.15 = 4.85..5.15mm). `lead_width` uses 0.5 +0.15/-0.05 (stopper 0.6 +0.2/-0.1, standoff <0.7). `leads_down=-` (only overall 34.3±0.55 printed, 1 min. lead diff). No PCB land pattern.
