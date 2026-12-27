DSD (WSON-8) differs markedly from D/DGN across tables (p5-p8): input/enable abs max is -0.3 to 20 V (not -5 V, despite p1 title), operating INx is 0 to 18 V (ENx -2 to 18 V), and ESD HBM is 4000 V (not 2000 V).
Used DSD-specific rows throughout (p6-p8); p1 headlines (17 ns delay, 6 ns rise / 10 ns fall, 126.4 C/W) match D/DGN rather than DSD (13 ns, 7/18 ns rise, 6/10 ns fall, 46.7 C/W).
p6 DSD bias table omits normal static IDD and lists only start-up current IDD(off) at VDD=3.4 V (55/110/175 uA with INA=INB=VDD, 25/75/145 uA with INA=INB=GND).
p5 abs max lists IOUT_DC 0.3 A and IOUT_pulsed (0.5 us) 5 A; OUTA/OUTB allow -2 V pulses under 200 ns; INx/ENx voltage is not restricted by VDD.
p27 recommends externally connecting exposed pads to GND for EMI immunity; p36 numbers the DSD thermal pad 9 (not listed in Table 5-1 p4).
p15 block diagram caption gives typical ENx pull-up 200 kohm and INx pull-down 120 kohm (no DSD resistor row in EC table); p7 footnote (2) notes ROH measures PMOS only.
EC/SC header (p6-8) gives TA = TJ = -40 to 150 C (used for limits.csv ambient per forms.md), whereas p5 recommended TJ and p30 Op Temp give -40 to 140 C.
