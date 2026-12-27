Source PDF downloaded from LCSC (C151825) because diodes.com robots.txt disallows /assets/Datasheets/.
Page 1 Top View pin-out omits pad numbers (C left, E top-right, B bottom-right); pads 1=B, 2=E, 3=C follow §3 SOT-23 counter-clockwise order.
Ordering table gives no ambient Op Temp range (ambient=- in source.csv); page 2 gives TJ, TSTG = -55 to +150 C.
Page 2 Maximum Ratings: Peak Pulse Current ICM=12 A references Note 5 (steady-state FR4 note, likely typo); IB max = 500 mA; ESD HBM = 4000 V (Class 3A), MM >= 400 V (Class C).
Page 2 Thermal Characteristics gives RthetaJA=200 C/W (PD=625 mW) steady state and 155 C/W (PD=806 mW) at t<=5 s on 25x25 mm FR4 1 oz Cu; RthetaJL=194 C/W (collector lead solder-point), no RthetaJC.
Page 4 Electrical Characteristics misprints the row label for VBE(on) (IC=3A, VCE=2V) as "Base-Emitter Saturation Voltage (Note 9)"; Note 9 is pulsed (<=300 us, <=2% duty).
Page 4 gives BVCBO = 15 V min / 70 V typ at IC=100 uA (VCBO max rating = 15 V on p2), t(on)=120 ns, t(off)=160 ns (typ, VCC=10V, IC=3A, IB1=-IB2=50mA); no Cib/Cibo is specified.
Page 6 SOT23 outline columns are Min | Max | Typ; pitch D prints 0.89/0.915/1.03 mm (not 0.95 mm); K arrow stops at body bottom though 0.903/1.00/1.10 mm matches J (0.013/0.05/0.10 mm) plus body height.
Page 6 lead length L (0.45/0.55/0.61 mm) spans from lead tip to body edge ((C-B)/2=0.55 mm typ), not only the flat foot; suggested pad E=1.35 mm is package centerline to right pad outer edge, so land_pitch and land_inner are -.
