Genuine Nexperia rebranded datasheet from biakom.com: PDF p.1 is Nexperia's transition notice (7 Feb 2017, replacing NXP/Philips references and copyright with Nexperia B.V.); PDF p.2-11 are Rev. 02 (27 March 2007, PMEG6010CEH_PMEG6010CEJ_2). All page numbers follow PDF viewer counting (1..11, offset +1 from printed 1..10).
source.csv lists only PMEG6010CEH,115 (Table 9 p.7 gives -115 = 3000 reel, -135 = 10000 reel as suffix key only, not printed in full); PMEG6010CEJ (SOD323F) is excluded.
limits.csv uses PMEG6010CEH rows only (not CEJ: IFSM 10 A, Ptot 350 mW, Rth(j-a) 350 K/W, Rth(j-sp) 55 K/W). watts=375mW and theta-ja=330K/W are standard footprint (first printed); 1 cm2 cathode pad ratings are 830 mW and 150 K/W (p.4).
junction has only Max 150 C (no min printed); -65C..150C in Table 6 applies to Tamb and Tstg, so Tamb is used in source.csv ambient.
amps_temperature=55 C (most, Tsp<=55 C) uses where=lead for Tsp (soldering point of cathode tab, Table 6/7 footnote [4]); theta_jl=60 K/W (Max) is Rth(j-sp) (p.4).
surge_time=8 ms is for a square wave pulse (not half-sine, p.4). Table 8 (p.5) specifies Tamb=25 C (entered as tj=25C with Tamb noted); VF pulse test tp<=300 us, delta<=0.02.
Curves (p.6) are plotted by Tamb, not Tj. Fig 2 has no 100 C curve, so reverse_curve uses Tamb=85 C (closest to 100 C; 125 C is further).
Fig 1 at IF=1 A (p.6) shows curves (3), (4), (5) tightly clustered around 0.57 V; curve (4) 25 C reads 0.571 V (matches Table 8 typ 570 mV).
case.csv (SOD123F, Fig 5 p.7, Fig 7 p.8): Fig 7 gives copper solder lands outer=4 mm, inner=1.6 mm, width=1.2 mm; land_length is - because 1.1 (2x) and 1.1 measure inner solder paste (cross-hatched), and 4.4/2.9/2.1/1.6(vert) measure occupied area (dashed). Lead thickness is 0.10..0.25 mm (p.7).
