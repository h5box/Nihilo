Retrieved genuine Semtech datasheet (rev 03/11/2009, copyright 2008) from LCSC China CDN; semtech.my.salesforce.com robots.txt disallows `/`, and farnell/mouser/chipdip timed out or blocked.
p1 features state IEC 61000-4-2 +/-15 kV air / +/-8 kV contact, whereas p3 Absolute Maximum Rating table states +/-17 kV air / +/-12 kV contact; table value 12kV is recorded.
clamp=15V max is at IPP=1A (8/20us, p3), not at IPP=5A (p4 curve shows ~29 V line-to-GND, ~33.5 V line-to-line at 5 A).
capacitance=0.8pF max is I/O-to-GND at VR=0V, f=1MHz (p3); I/O-to-I/O is 0.30pF typ / 0.4pF max.
Pins 6, 7, 9, 10 are labeled "Output Lines (No Internal Connection)" on p2 so listed as NC/no-connect; PCB traces pass through pairs 1-10, 2-9, 4-7, 5-6 (p6).
SLP2510P8 has 10 package pads (GND pads 3 and 8 have width b1=0.35/0.40/0.45 mm; pad 3 has R0.125 protrusion); land pattern p12 merges pads 3 and 8 into one 0.40x1.55 mm pad (listed as pad 3 in lands.csv).
RClamp0522P.TCT (p2) uses 6-pin SLP1610P4, a different case, so omitted from source.csv.
