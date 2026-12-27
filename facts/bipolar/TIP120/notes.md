All 12 orderable numbers from p.7 are listed with TIP120G/TIP122G first; 50 Units / Rail is recorded as tube 50.
TIP120/121/122 (NPN) and TIP125/126/127 (PNP, Cob<=300 pF) share this sheet; differs notes volts (VCEO/VCB) and polarity=pnp.
Pin 4 (Collector) is the TO-220 metal tab; since p.1 and p.8 (Style 1) explicitly number it 4, it is recorded as pad 4 (passive) per forms.md section 3.
watts=2.0W is PD at TA=25C (p.2); PD at TC=25C is 65W (derate 0.52 W/C). Also IB max=120mA, E=50mJ.
EC table is at TC=25C (ON characteristics pulse <=300us, duty <=2%); p.1 headline hFE=2500 typ @ IC=4.0A is not in the table.
Fig. 1 (p.3) shows ~8.0 kohm (Q1 B-E) and ~120 ohm (Q2 B-E) shunt resistors (no series R1) and a C-E diode; shunt_ohms records 8.0 kohm.
Fig. 1 misprint: the right-hand (PNP) schematic draws NPN emitter arrows while the C-E diode points for PNP.
No fT is printed in Hz; EC gives |hfe|>=4.0 at IC=3.0A, VCE=4.0V, f=1.0MHz (not multiplied). VBE(sat) and Cib appear only as curves (p.5-6).
TO-220 (Case 221A Issue AL, 98ASB42148B, 05 Feb 2025) is embedded on p.8; no PCB footprint given. lead_width uses b1 (shoulder b=1.15..1.52mm).
