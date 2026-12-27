Title says "27 V Dual Line CAN Bus Protector", while p2 table lists VRWM = 24 V in the Min column (entered as standoff=24V high and vr=24V for reverse).
pins.csv uses ANODE (verbatim from p12 CASE 318 Style 28) for pins 1 and 2, and GND (ground) for pin 3 (p1 schematic ties pin 3 to ground; p2 says "Line 1 to GND and Line 2 to GND").
watts and theta-ja are not printed (only 350 W PPK 8/20 us on p1 and a % derating curve in Fig. 5 p3). Ambient range is not printed (TJ, Tstg = -55 to +150 C).
clamp includes all 4 TLP rows (Typ only) and 2 8/20 us rows (Typ and Max) from p2; IEC 61000-4-2 +/-8 kV screenshots (Figs. 8-9, p4) are omitted. dynamic_ohms=1 is for TLP Pulse (p2).
capacitance_curve is - because p2 prints 0 V table values; Fig. 3 (p3) only plots up to 10 V (below VRWM=24V). Diode capacitance matching delta-C is 0.3% typ (p2).
Other p1/p6/p7 ratings: MM +/-0.4 kV, IEC 61000-4-2 Air +/-30 kV, ISO 10605 +/-30 kV, EFT 40 A (5/50 ns), ISO 7637-2 Pulse 1 (1.75 A) / 2a (9.5 A), ISO 7637-3 Pulse 3a/b (50 A).
source.csv includes all 6 SOT-23 order numbers printed on p9 (-NC variants are marked "Under Development"); SZ marks AEC-Q101 automotive qualification.
case.csv pitch=0.95 follows the forms.md SOT-23 rule and p11 footprint ("0.95 PITCH"); drawing e between pins 1 and 2 is 1.78/1.90/2.04 mm.
