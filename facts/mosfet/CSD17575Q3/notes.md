SLPS489A (June 2014, revised August 2014); embedded Package Option Addendum (p11) is dated 10-Nov-2025 and calls the package VSON-CLIP (DQG) 8-pin (SON 3.3 x 3.3 mm on p1).
CSD17575Q3.B and CSD17575Q3T.B (p11) are omitted per forms.md §2 (TI .B suffix). p11 shows "-" under Op temp for CSD17575Q3 and "-55 to 150" for CSD17575Q3T; ambient uses TJ -55C..150C (p1).
theta-ja uses Section 5.2 Thermal Information table value 55 C/W max (1-inch^2 2-oz Cu, p3); p1 footnote (1) also gives typical 45 C/W (1-inch^2 2-oz Cu, 0.060-inch FR4), and p4 gives 160 C/W max on minimum pad area.
amps=27A and watts=2.8W are TA=25C ratings with footnote (1) (p1); TC=25C ratings are 182 A silicon (case_amps), 60 A package (case_amps_package), and 108 W.
peak-amps=240A is pulse duration <=100 us, duty cycle <=1% (p1 footnote 2); theta_jc=1.5 C/W max (p3).
gate_diode is no: p1 schematic shows no gate diode, and p7 only contains generic ESD handling caution text.
p8 mechanical table lists b (x8) = 0.280/0.340/0.400 mm (used for lead_width) and b1 (x6) = 0.310 NOM; L and H are both 0.35/0.450/0.550 mm.
p9 Recommended PCB Pattern merges drain pins 5-8 and EP into one notched copper plane (1.900 x 2.450 main block plus four 0.410 x 0.500 fingers separated by 0.150 slots, 3.500 outer height, 0.560 gap to 0.500 x 0.630 pins 1-4 at 0.650 pitch); lands.csv decomposes this into 8 pin pads + EP and sets all land_* in case.csv to -.
