Official TI datasheet SCAS375I (revised Jan 2015, addendum 24-Aug-2018) from LCSC.
Power-up sequence (section 11.1, p.13): connect GND first, then power VCCA (5 V control side) before VCCB (3.3 V), tying nOE to VCCA with a pullup; supply_order is "-" because VCCA is not below VCCB and arbitrary ordering is not allowed.
Pin 22 (nOE) is active low and referenced to VCCA along with DIR (p.1, p.3).
Absolute max A* is VCCA+0.5 V limited to 6 V max; B* is VCCB+0.5 V limited to 4.6 V max (p.4 footnote 2).
B-port VOH at IOH=-100 uA (VCCB=2.7..3.6 V) is printed as VCC-0.2 V (formula, omitted from output_high rows).
Propagation delay A to B (p.7, CL=50 pF, VCCA=5±0.5 V, VCCB=2.7..3.6 V): tPHL 1..6.3 ns (recorded first printed per §1.6d), tPLH 1..6.7 ns.
Control-input capacitance Ci is 5 pF typ; I/O port capacitance Cio is 11 pF typ on both A and B ports (p.6).
No theta_jb, theta_jc, junction temp, or data_rate is printed in Rev I.
PW package (p.21, 4040064-6/G 02/11) and land pattern (p.22, 4211284-4/G 08/15) use comma decimals converted to points; PW orderables omit E4/G4 plating variants (SN74LVC4245APW lists Package Qty 60 without naming container type, so packing is "-").
