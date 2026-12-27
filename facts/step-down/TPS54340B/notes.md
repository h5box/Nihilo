Thermal pad (pin 9) must be electrically connected to GND on the PCB (p3); no output/open-drain/bidir pins so max row is omitted from limits.csv.
p1 says 2 uA shutdown current while p5 EC prints 2.25 uA typ / 4.5 uA max (25 C); p5 IQ 146 uA typ / 175 uA max is measured at 25 C (FB=0.9 V).
Error amplifier gm is 350 uS (uA/V) in normal operation and drops to 77 uS (p5 EC) or 78 uA/V (p13 prose) during soft-start; soft-start is 2.1 ms nom at fSW=500 kHz, 10% to 90% (0.42 ms at 2.5 MHz, p6 Timing Requirements; 1024 cycles, p14).
Abs max table (p4) omits MIN for BOOT and BOOT-SW; SW allows -2 to 45 V transients for 10 ns. Section 6.3 lists VIN min as VO + VDO while p5 EC lists 4.5 to 42 V.
p4 ESD table mislabels CDM row as "(HBM) ESD stress voltage (3)" though footnote (3) states CDM (±500 V).
CLK sync range is 160-2300 kHz (RT range 100-2500 kHz, p5); current limit row used is "All VIN and temperatures, Open Loop" (4.5/5.5/6.8 A).
p22 Figure 32 3.3 V example uses 2x2.2 uF input cap (3 uF effective min, p26), 100 uF output cap (70 uF derated, 44.9 uF example min, p25), and 5.6 uH inductor.
