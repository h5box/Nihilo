TI datasheet SLPS540C (March 2015 - Revised May 2025), 16 pages; addendum p.9 dated 7-Nov-2025; KTT0002A drawing 4222117/D dated 08/2025 (p.13-14).
source.csv: both CSD19536KTT (500, LARGE T&R) and CSD19536KTTT (50, SMALL T&R) are 13-inch Tape & Reel (p.1, p.9, p.11); .B variants omitted.
pins.csv: p.1 labels Drain as Pin 2 and p.13 shows trimmed stub Pin 2 connected to pad 4 (exposed thermal pad); p.9 lists 2 pins and p.14 land pattern has 3 pads (1, 3, 4), so pins.csv uses 1=G, 3=S, EP=D (pads=3).
amps and watts are `-`: ID is TC=25C (272A silicon, 200A package, recorded in case_amps / case_amps_package). PD=375W sits under a TA=25C table header without TC=25C on its row, but (175-25)/RthetaJC = 150/0.4 = 375W proves it is TC=25C, not TA=25C.
peak-amps (400A): Note 1 specifies max RthetaJC=0.4 C/W, pulse <= 100us, duty cycle <= 1%.
gate_diode is `no` (p.1 schematic shows no gate protection diode; IGSS=100nA max p.3).
case.csv: p.13 prints `2X [5.08]` between pins 1 and 3 (likely legacy text from 3-lead TO-263). lead_width=0.77..0.90 mm (foot; upper shoulder is 1.23..1.36 mm).
land_centres is `-` because p.14 prints two separate distances to PKG CL (6.9 mm and 3.4 mm) rather than the sum (10.3 mm).
