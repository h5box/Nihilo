SM12T1G appears in Electrical Characteristics (p2) and Fig. 5 (p3) with full specs, but is omitted from Ordering Information (p5) and p1 marking list (xx = 05, 15, 24, 36).
T3 (10,000-unit reel) numbers are omitted because p1 gives only a substitution key; Rev. 12 adds -NC OPNs on p5 without defining -NC.
Dual common-anode array (K1, K2, A; direction=one, lines=2 per p1/p2); p1 notes pins 1-2 can also be wired as one bidirectional clamp.
p1 headline states "Low Leakage - 1.0 uA", which holds for SM12-SM36; SM05T1G is 10 uA max in the p2 table.
VC @ IPP = 1 A header and symbol table (p2) omit "Max", so clamp is entered in typical per forms.md §1.4 (Note 4 8/20 us is printed on Max IPP). IEC 61000-4-2 lists Contact +/-26 kV above Air +/-15 kV; EFT 40 A and Lightning 12 A are also on p2.
watts=225mW and theta-ja=556C/W are for FR-5 board (first printed, standard PCB); Alumina substrate is 300 mW / 417 C/W (p2). pulse_power=300W is Ppk @ 8/20 us (p2 Note 1, p3 Fig. 3).
capacitance_curve is - because p2 prints 0 V table values; p3 Figs. 4-5 also plot C vs bias (SM05 ~103 pF at 5 V, SM12 ~30 pF at 12 V).
case.csv pitch=0.95 follows the forms.md SOT-23 rule and p7 footprint ("0.95 PITCH"); drawing e between pins 1 and 2 is 1.78/1.90/2.04 mm.
p4 text says "quad junction common anode ... protects four separate lines" though each SOT-23 device is dual common anode (schematics show two packages).
