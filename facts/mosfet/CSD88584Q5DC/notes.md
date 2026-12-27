Half-bridge NexFET power block with two N-channel MOSFETs (channel=n, transistors=2); pin map: GH=G1 (1), SH=S1 (2), VSW=S1/D2 (3-11), PGND=S2 (12-20), NC (21), GL=G2 (22), VIN=D1 (EP=27).
CSD88584Q5DCT (250/reel) added to source.csv; .B plating variants omitted. Top exposed heat slug (PGND, p1 Top View, p24 3.329x2.284 mm) is not a PCB pad and is omitted from pins.csv/lands.csv.
Corner tabs 23-26 (p24 Note 4: tie bars, size/position may vary) are typed D1 passive because Fig 6-2 (p16) floods VM (VIN) over them and p1 leaves them unnamed (unlike pin 21, NC).
amps is - because no continuous ID at 25 C ambient/case is printed; p3 Rec Op gives IOUT = 50 A RMS motor winding current (p3 EAS tests ID = 103 A).
watts is - because p3 PD = 12 W sits under a TJ = 25 C header with no TA/TC condition (RthetaJA = 50 C/W max Cu implies ~2.5 W at TA = 25 C; 12 W requires heatsink cooling).
peak-amps = 400 A (p3, single FET, RthetaJC = 1.1 C/W, <=100 us single pulse). gate = 20 V Abs Max (GH-SH/GL-PGND ±20 V); Rec Op VGS is 4.5..16 V and VIN max is 36 V (p3).
junction = -..125 C follows p3 Rec Op (TJ Operating temperature max 125 C); p3 Abs Max and p20 addendum list -55..150 C.
theta-ja = 50 C/W (max Cu: 1 in2 2oz Cu, p4); min Cu is 125 C/W. theta_jc = 1.1 C/W (VIN bottom pad, p4); top-of-package RthetaJC = 2.1 C/W max.
p4 Electrical Characteristics gives one set of specs for both FETs; Qg(th) = 16 nC (no plateau voltage), Qoss = 42 nC, Qrr = 34 nC, trr = 24 ns.
lands.csv uses p25 top-view coordinates centered on SYMM/PKG CL (x=±2.35); pads 3-11 and 12-20 sit on solder-mask-defined copper bars (0.7x0.25 per lead); p26 stencil mislabels pad 27 as EXPOSED PAD 23.
